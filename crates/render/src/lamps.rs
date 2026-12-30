//! Shadows of lamps: which of them get maps, and what has to be drawn into these.
//!
//! A lamp has six maps, one for each side of a cube around it. What stands still is drawn once and stays until
//! something about it changes. Where something moves, that map is copied and what moves is drawn over it. The maps
//! hold `near / distance` along the direction of the map, which `lamps.wgsl` reads.

use crate::{
    Affine, Error, Frame, LampShadows, Light, LightKind, Result,
    bounds::{Bounds, Planes},
    gpu::{
        Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format, Pipeline, PipelineDesc,
        Resource, Texture, TextureDesc,
    },
    picture::{Groups, whole_screen},
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use openwarband_visuals::MOST_LAMPS;

const SIDES: usize = 6;
pub(crate) const LAYERS: usize = MOST_LAMPS * SIDES;
/// Metres before which nothing is in the way of a lamp, such as the wick itself.
const NEAR: f32 = 0.08;
/// Texels by which each map reaches over its sides, for whoever reads it around a point.
const MARGIN: f32 = 3.0;
/// Seconds in which the shadows of a lamp come and go.
const FADE: f32 = 0.3;
/// How much more than a lamp with maps another one has to matter, to take them away.
const RATHER: f32 = 1.3;
/// Lamps whose still maps are drawn again in one picture. The others keep theirs a little longer.
const AT_ONCE: usize = 2;
/// Light below this share of white is not worth a shadow.
const FAINT: f32 = 0.004;
/// What moves has a shadow if it is at least this large, seen from the lamp and from the eye.
const SMALL: f32 = 0.02;
const SMALL_TO_THE_EYE: f32 = 0.01;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LampConstants {
    place: [f32; 3],
    reach: f32,
    light: [f32; 3],
    shadow: f32,
}

/// `Lamps` of `lamps.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Constants {
    list: [LampConstants; MOST_LAMPS],
    moving: [[u32; 4]; MOST_LAMPS.div_ceil(4)],
    count: u32,
    edge: f32,
    near: f32,
    spread: f32,
    brightest: f32,
    rest: [f32; 3],
}

/// `Face` of `lamp_copy.wgsl`, which begins like the cascade of `shadow.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FaceConstants {
    view_projection: [[f32; 4]; 4],
    layer: [u32; 4],
}

/// A lamp that has maps, or waits for them.
struct Holder {
    light: Light,
    reach: f32,
    shadow: f32,
    planes: [Planes; SIDES],
    /// What its still maps show, as a sum over all draws.
    drawn: Option<u64>,
    /// The same for what is around it now.
    around: u64,
    /// In which maps something moves.
    moving: u8,
    /// Its still maps are drawn in this picture.
    fresh: bool,
}

pub(crate) struct Lamps {
    holders: [Option<Holder>; MOST_LAMPS],
    /// What stands still, and that with what moves. Made for a number of lamps and texels along an edge.
    maps: Option<([Texture; 2], [u32; 2])>,
    moved: bool,
    views: Vec<Buffer>,
    constants: Buffer,
    /// For each light its place among the holders.
    numbers: (Buffer, usize),
    copy: Pipeline,
    groups: Groups,
    /// Seconds of the picture before.
    time: f32,
    eye: Vec3,
    count: u32,
    edge: u32,
}

/// Metres at which nothing is left to see of a lamp.
fn reach(light: &Light) -> f32 {
    let bright = light.color.into_iter().fold(0.0, f32::max) / std::f32::consts::PI;
    light.range.min((bright / FAINT).max(0.0).sqrt())
}

/// Where a map looks, and what is right and up on it. The same as in `lamp_face`.
fn axes(side: usize) -> [Vec3; 3] {
    let turn = if side.is_multiple_of(2) { 1.0 } else { -1.0 };
    let forward = [Vec3::X, Vec3::Y, Vec3::Z][side / 2] * turn;
    let up = if side / 2 == 2 { Vec3::Y } else { Vec3::Z };
    [forward, forward.cross(up), up]
}

/// World to clip space of a map. Depth is `NEAR` through the distance.
fn view(place: Vec3, side: usize, spread: f32) -> Mat4 {
    let [forward, right, up] = axes(side);
    let row = |axis: Vec3, scale: f32| (axis * scale).extend(-axis.dot(place) * scale);
    let rows = [row(right, 1.0 / spread), row(up, 1.0 / spread), Vec4::W * NEAR, row(forward, 1.0)];
    Mat4::from_cols_array_2d(&rows.map(|row| row.to_array())).transpose()
}

fn spread(edge: u32) -> f32 {
    edge as f32 / (edge as f32 - 2.0 * MARGIN)
}

/// A number for a draw, which changes with everything that a map shows of it.
fn mark(mesh: u32, material: u32, place: &Affine) -> u64 {
    let words = bytemuck::cast_slice::<_, u32>(place.0.as_flattened());
    let all = words.iter().chain([&mesh, &material]);
    all.fold(0xcbf2_9ce4_8422_2325, |sum: u64, word| {
        (sum.rotate_left(5) ^ u64::from(*word)).wrapping_mul(0x517c_c1b7_2722_0a95)
    })
}

impl Lamps {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let source = [include_str!("shaders/screen.wgsl"), include_str!("shaders/lamp_copy.wgsl")];
        let shader = Shader::parse("lamp copy", &source)?;
        let copy = device.create_pipeline(&PipelineDesc {
            shader: &shader,
            vertex: "vertex",
            fragment: Some("copy"),
            streams: &[],
            colors: &[],
            depth: Depth::Write,
            blend: Blend::Replace,
            two_sided: true,
        })?;
        let mut buffer = |kind, size: usize| device.create_buffer(kind, size as u64, &[], true);
        let constants = buffer(BufferKind::Uniform, size_of::<Constants>())?;
        let numbers = (buffer(BufferKind::Storage, 64 * 4)?, 64);
        Ok(Self {
            holders: [const { None }; MOST_LAMPS],
            maps: None,
            moved: false,
            views: vec![],
            constants,
            numbers,
            copy,
            groups: Groups::default(),
            time: 0.0,
            eye: Vec3::ZERO,
            count: 0,
            edge: 1024,
        })
    }

    /// Decides which lamps have maps in this picture. Without settings, none has.
    pub fn choose(&mut self, frame: &Frame, wanted: bool, camera: &Planes) {
        let settings = frame.visuals.and_then(|visuals| visuals.lamps).filter(|_| wanted);
        let none = LampShadows { count: 0, resolution: self.edge };
        let LampShadows { count, resolution } = settings.unwrap_or(none);
        let count = count.min(MOST_LAMPS as u32);
        if [self.count, self.edge] != [count, resolution] {
            [self.count, self.edge] = [count, resolution];
            self.holders = [const { None }; MOST_LAMPS];
        }
        let cut = frame.previous.is_none() || count == 0;
        let passed = (frame.time - self.time).clamp(0.0, 1.0);
        self.time = frame.time;
        let step = if cut { 1.0 } else { passed / FADE };

        let eye = Vec3::from(frame.camera.position);
        self.eye = eye;
        let mut matters: Vec<(f32, usize)> = vec![];
        for (index, light) in frame.lights.iter().enumerate() {
            let reach = reach(light);
            let around = Bounds { center: light.place.into(), extent: Vec3::splat(reach) };
            let asks = light.kind == LightKind::Point && light.casts_shadow;
            if !(asks && reach > NEAR && camera.see(&around)) {
                continue;
            }
            // How much of the picture its light covers.
            let far = eye.distance_squared(light.place.into());
            let known = self.holders.iter().flatten().any(|holder| holder.is(light));
            let rather = if known { RATHER } else { 1.0 };
            matters.push((rather * reach * reach / (far + 4.0), index));
        }
        matters.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        matters.truncate(count as usize);

        let spread = spread(resolution);
        for place in &mut self.holders {
            let Some(holder) = place else { continue };
            let far = |(_, index): &(f32, usize)| {
                let light = &frame.lights[*index];
                holder.is(light).then(|| holder.far_from(light))
            };
            let near = matters.iter().map(far).enumerate().filter_map(|(n, far)| Some((n, far?)));
            let chosen = near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(n, _)| n);
            match chosen {
                Some(n) => {
                    let light = &frame.lights[matters.swap_remove(n).1];
                    if holder.light.place != light.place {
                        let shadow = holder.shadow;
                        *holder = Holder { shadow, ..Holder::new(light, spread) };
                    }
                    // One that only flickers keeps its maps.
                    (holder.light, holder.reach) = (*light, reach(light));
                    if holder.drawn.is_some() {
                        holder.shadow = (holder.shadow + step).min(1.0);
                    }
                }
                None => {
                    holder.shadow -= step;
                    if holder.shadow <= 0.0 {
                        *place = None;
                    }
                }
            }
        }
        for (_, index) in matters {
            let mut free = self.holders[..count as usize].iter_mut();
            let Some(place) = free.find(|place| place.is_none()) else { break };
            let shadow = if cut { 1.0 } else { 0.0 };
            *place = Some(Holder { shadow, ..Holder::new(&frame.lights[index], spread) });
        }
        for holder in self.holders.iter_mut().flatten() {
            (holder.around, holder.moving, holder.fresh) = (0, 0, false);
        }
    }

    /// The maps that show something, one bit for each. `mark` makes the number of something that stands still.
    pub fn see(&mut self, bounds: &Bounds, still: Option<impl Fn() -> u64>) -> u64 {
        let mut seen = 0;
        let mut own = None;
        let size = bounds.extent.length_squared();
        let far = (bounds.center - self.eye).length_squared();
        if still.is_none() && size < SMALL_TO_THE_EYE * SMALL_TO_THE_EYE * far {
            return 0;
        }
        for (n, holder) in self.holders.iter_mut().enumerate() {
            let Some(holder) = holder else { continue };
            let way = bounds.center - Vec3::from(holder.light.place);
            let near = (way.abs() - bounds.extent).max(Vec3::ZERO).length_squared();
            // A box with a NaN is seen.
            if near >= holder.reach * holder.reach {
                continue;
            }
            if still.is_none() && size < SMALL * SMALL * near {
                continue;
            }
            let sides = holder.planes.iter().enumerate();
            let sides =
                sides.fold(0u8, |sides, (n, planes)| sides | u8::from(planes.see(bounds)) << n);
            match &still {
                Some(mark) => {
                    let mark = *own.get_or_insert_with(mark);
                    holder.around = holder.around.wrapping_add(mark);
                }
                None => holder.moving |= sides,
            }
            seen |= u64::from(sides) << (n * SIDES);
        }
        seen
    }

    /// Decides which still maps are drawn in this picture, once everything has been seen.
    pub fn settle(&mut self, cut: bool) {
        let most = if cut { MOST_LAMPS } else { AT_ONCE };
        // Those without any map first.
        let mut waiting: Vec<_> = self.holders.iter_mut().flatten().collect();
        waiting.retain(|holder| holder.drawn != Some(holder.around));
        waiting.sort_by_key(|holder| holder.drawn.is_some());
        for holder in waiting.into_iter().take(most) {
            (holder.fresh, holder.drawn) = (true, Some(holder.around));
        }
    }

    /// Maps that are drawn in this picture, with whether they are for what stands still.
    pub fn passes(&self) -> impl Iterator<Item = (usize, bool)> + use<> {
        let mut out = vec![];
        for (n, holder) in self.holders.iter().enumerate() {
            let Some(holder) = holder.as_ref().filter(|holder| holder.drawn.is_some()) else {
                continue;
            };
            let layers = n * SIDES..(n + 1) * SIDES;
            if holder.fresh {
                out.extend(layers.clone().map(|layer| (layer, true)));
            }
            let moving = layers.filter(|layer| holder.moving >> (layer % SIDES) & 1 != 0);
            out.extend(moving.map(|layer| (layer, false)));
        }
        out.into_iter()
    }

    /// The images that hold the maps.
    pub fn images(&self) -> Option<[Texture; 2]> {
        self.maps.map(|(maps, _)| maps)
    }

    /// Makes the images that hold the maps if there are lamps and none of this size.
    pub fn make_room(&mut self, device: &mut dyn Device) -> Result<()> {
        if self.count == 0 {
            // They are large.
            self.drop_maps(device);
        }
        let shape = [self.count, self.edge];
        let fits = self.maps.is_some_and(|(_, known)| known == shape);
        if fits || self.holders.iter().all(Option::is_none) {
            return Ok(());
        }
        self.drop_maps(device);
        let desc = TextureDesc::target([self.edge; 2], Format::Depth32Float);
        let desc = TextureDesc { layers: Some(self.count * SIDES as u32), ..desc };
        let maps = [device.create_texture(&desc)?, device.create_texture(&desc)?];
        self.maps = Some((maps, shape));
        if self.views.is_empty() {
            for _ in 0..LAYERS {
                let size = size_of::<FaceConstants>() as u64;
                self.views.push(device.create_buffer(BufferKind::Uniform, size, &[], true)?);
            }
        }
        Ok(())
    }

    pub fn drop_maps(&mut self, device: &mut dyn Device) {
        self.groups.clear(device);
        self.moved = false;
        for map in self.maps.take().into_iter().flat_map(|(maps, _)| maps) {
            device.destroy_texture(map);
        }
        for holder in self.holders.iter_mut().flatten() {
            holder.drawn = None;
        }
    }

    /// The buffer with where a map looks.
    pub fn view(&mut self, device: &mut dyn Device, layer: usize) -> Result<Buffer> {
        let holder = self.holders[layer / SIDES].as_ref();
        let holder = holder.ok_or_else(|| Error::Invalid(format!("map {layer} of no lamp")))?;
        let view = view(holder.light.place.into(), layer % SIDES, spread(self.edge));
        let constants = FaceConstants {
            view_projection: view.to_cols_array_2d(),
            layer: [layer as u32, 0, 0, 0],
        };
        device.write_buffer(self.views[layer], bytemuck::bytes_of(&constants))?;
        Ok(self.views[layer])
    }

    /// What copies a still map to where something moves.
    pub fn copied(
        &mut self,
        device: &mut dyn Device,
        view: Buffer,
        still: Texture,
    ) -> Result<DrawCall> {
        self.moved = true;
        let resources = [Resource::Buffer(view), Resource::Texture(still)];
        let bindings = self.groups.get(device, self.copy, &resources)?;
        Ok(whole_screen(self.copy, Some(bindings)))
    }

    /// Writes what shaders want to know, and gives the buffers for it and the maps that can be read.
    pub fn write(
        &mut self,
        device: &mut dyn Device,
        frame: &Frame,
    ) -> Result<([Buffer; 2], [Option<Texture>; 2])> {
        let mut constants = Constants {
            edge: self.edge as f32,
            near: NEAR,
            spread: spread(self.edge),
            brightest: frame.visuals.map_or(0.0, |visuals| visuals.brightest.max(0.0)),
            ..Zeroable::zeroed()
        };
        let mut any = false;
        for (n, holder) in self.holders.iter().enumerate() {
            // One that waits for its maps has a place already, and no shadow yet.
            let Some(holder) = holder else { continue };
            let shown = holder.drawn.is_some();
            any |= shown;
            constants.count = n as u32 + 1;
            constants.list[n] = LampConstants {
                place: holder.light.place,
                reach: holder.reach,
                light: holder.light.color.map(|c| c / std::f32::consts::PI),
                shadow: if shown { holder.shadow } else { 0.0 },
            };
            constants.moving[n / 4][n % 4] = u32::from(holder.moving);
        }
        if !any {
            constants.count = 0;
        }
        device.write_buffer(self.constants, bytemuck::bytes_of(&constants))?;
        let place = |light: &Light| {
            let same = |holder: &Holder| holder.light.place == light.place;
            let own = |holder: &Option<Holder>| holder.as_ref().is_some_and(same);
            let found =
                self.holders.iter().position(own).filter(|_| light.kind == LightKind::Point);
            found.map_or(u32::MAX, |n| n as u32)
        };
        let numbers: Vec<u32> = frame.lights.iter().map(place).collect();
        if numbers.len() > self.numbers.1 {
            let room = numbers.len().next_power_of_two();
            let buffer = device.create_buffer(BufferKind::Storage, room as u64 * 4, &[], true)?;
            device.destroy_buffer(self.numbers.0);
            self.numbers = (buffer, room);
        }
        if !numbers.is_empty() {
            device.write_buffer(self.numbers.0, bytemuck::cast_slice(&numbers))?;
        }
        let maps = self.maps.filter(|_| any).map(|(maps, _)| maps);
        let maps = [maps.map(|maps| maps[0]), maps.filter(|_| self.moved).map(|maps| maps[1])];
        Ok(([self.constants, self.numbers.0], maps))
    }
}

impl Holder {
    fn new(light: &Light, spread: f32) -> Self {
        let planes =
            std::array::from_fn(|side| Planes::new(&view(light.place.into(), side, spread)));
        Self {
            light: *light,
            reach: reach(light),
            shadow: 0.0,
            planes,
            drawn: None,
            around: 0,
            moving: 0,
            fresh: false,
        }
    }

    /// The same lamp, which may flicker, and which somebody may have carried on a little.
    fn is(&self, light: &Light) -> bool {
        self.light.kind == light.kind && self.far_from(light) < 0.5
    }

    fn far_from(&self, light: &Light) -> f32 {
        Vec3::from(self.light.place).distance(light.place.into())
    }
}

/// The number of a draw for [`Lamps::see`].
pub(crate) fn marked(mesh: u32, material: u32, place: &Affine) -> impl Fn() -> u64 {
    move || mark(mesh, material, place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;

    #[test]
    fn a_map_shows_what_lies_before_it() {
        let place = Vec3::new(3.0, -2.0, 1.5);
        for side in 0..SIDES {
            let [forward, right, up] = axes(side);
            assert!(
                (forward.dot(right).abs() + forward.dot(up).abs() + right.dot(up).abs()) < 1e-6
            );
            let view = view(place, side, 1.01);
            let seen = |way: Vec3| view.project_point3(place + way);
            let middle = seen(forward * 4.0);
            assert!((middle - Vec3::new(0.0, 0.0, NEAR / 4.0)).length() < 1e-5, "{side}: {middle}");
            let corner = seen(forward * 4.0 + right * 2.0 + up);
            assert!((corner.x * 1.01 - 0.5).abs() < 1e-5 && (corner.y * 1.01 - 0.25).abs() < 1e-5);
        }
    }

    fn lamp(x: f32) -> Light {
        Light {
            kind: LightKind::Point,
            place: [x, 5.0, 1.0],
            color: [3.0; 3],
            range: 20.0,
            casts_shadow: true,
        }
    }

    #[test]
    fn a_number_changes_with_the_place_of_a_draw() {
        let at = |x: f32| Affine::from(glam::Affine3A::from_translation(Vec3::X * x));
        assert_eq!(mark(1, 2, &at(3.0)), mark(1, 2, &at(3.0)));
        assert_ne!(mark(1, 2, &at(3.0)), mark(1, 2, &at(3.0001)));
        assert_ne!(mark(1, 2, &at(3.0)), mark(2, 1, &at(3.0)));
    }

    #[test]
    fn a_lamp_that_was_carried_is_the_same() {
        let holder = Holder::new(&lamp(0.0), 1.01);
        assert!(holder.is(&lamp(0.3)) && !holder.is(&lamp(2.0)));
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.1, 100.0);
        assert!(
            Planes::new(&camera.view_projection().unwrap())
                .see(&Bounds { center: Vec3::Y * 5.0, extent: Vec3::ONE })
        );
    }
}
