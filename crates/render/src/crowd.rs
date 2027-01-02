//! Draws many people whom others move, with as little work for the processor as there can be.
//!
//! The graphics card keeps what everybody wears and holds, and his last poses. For each frame it only gets where he is
//! and how far he has come from one pose to the next. `crowd_bend.wgsl` blends his bones, `crowd_place.wgsl` puts each
//! part where it belongs and chooses how finely it is drawn, and `crowd_look.wgsl` lists for each view what is seen in it.

use crate::{
    Affine, MaterialId, MeshId, Result,
    bounds::MeshBounds,
    cull::{NUMBERS, Round, Tiles},
    gpu::{Buffer, BufferKind, Device, Dispatch, Pipeline, Resource},
    picture::{Groups, Steps},
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Mat4, Quat, Vec3, Vec4};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

/// Joints that a member can have. Whoever has more is drawn in the usual way.
pub const CROWD_JOINTS: usize = 32;
/// Poses of each member that are kept: the one that he comes from, and the one that he goes to.
const POSES: usize = 2;
/// A bit for each piece of a member says whether it is hidden.
pub const CROWD_PIECES: usize = 64;
/// Parts of all members together. Each group of a compute shader takes 32, and there can be 65,535 groups.
const MOST_PARTS: usize = 65_535 * 32;
/// Groups for poses take 8 members each.
const MOST_MEMBERS: usize = 65_535;
const NONE: u32 = u32::MAX;
/// Words of `crowd_look.wgsl` whose sums one group of workers finds.
const BLOCK: u32 = 128;

/// Something that a member wears or holds, at one level of detail.
#[derive(Clone, Debug, PartialEq)]
pub struct CrowdPart {
    pub mesh: MeshId,
    pub material: MaterialId,
    /// The joint that it hangs from, and where it is then as seen from the skeleton at rest. Without one, it stands where
    /// the member does.
    pub hangs: Option<(u32, Affine)>,
    /// Its vertices follow the joints.
    pub bends: bool,
    /// Linear, multiplied with the material and the vertex colour.
    pub color: [f32; 4],
    pub uv_offset: [f32; 2],
    /// A sphere around all vertices of the mesh at rest: its middle, and its radius.
    pub sphere: [f32; 4],
    /// It is drawn if the piece looks at least as large as the first of these and smaller than the second.
    pub sizes: [f32; 2],
    /// It is drawn if somebody has asked for a level of detail from the first of these on and below the second. They count
    /// from 0.
    pub levels: [u8; 2],
    /// The level at which it is always drawn, counted from 1, or 0.
    pub level: u8,
    /// Its number among the pieces of the member. Parts of the same piece are the levels of one thing.
    pub piece: u8,
    /// The parts of the finest level of the same piece, among those of the member. They decide how large it looks.
    pub finest: [usize; 2],
}

/// A member for as long as he is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberId(pub(crate) u32);

/// How a member stands in a frame.
#[derive(Clone, Copy, Debug)]
pub struct Stance {
    pub member: MemberId,
    pub place: Affine,
    /// In the frame before.
    pub place_before: Affine,
    /// Names of the poses between which he is. The same pose has the same name in the next frame, and no other pose of his
    /// ever has it.
    pub poses: [u64; 2],
    /// How far he has come from the one to the other.
    pub share: f32,
    /// A bit for each of his pieces that is not to be seen.
    pub hidden: u64,
    /// The level of detail of everything on him, counted from 1, or 0.
    pub level: u8,
}

/// Where a bone is as seen from the member, and how it is turned. Bones do not stretch.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Bone {
    place: [f32; 3],
    /// The four numbers of a quaternion, in 32,767ths.
    turn: [i16; 4],
}

impl Bone {
    pub fn new(turn: Quat, place: Vec3) -> Self {
        let turn = turn.to_array().map(|part| (part * f32::from(i16::MAX)).round() as i16);
        Self { place: place.into(), turn }
    }
}

/// Knows the bones of a crowd. Many cores ask at once.
pub trait CrowdBones: Sync {
    /// The bones in the one or the other of the poses of a stance, which is named by its place in
    /// [`CrowdFrame::stances`]. Only asked for poses that the graphics card does not have.
    fn write(&self, stance: usize, pose: usize, to: &mut [Bone]);
}

impl std::fmt::Debug for dyn CrowdBones + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("bones")
    }
}

/// The crowd of a frame.
#[derive(Clone, Copy, Debug)]
pub struct CrowdFrame<'a> {
    /// Everybody who is seen, each of them once. The others are not drawn.
    pub stances: &'a [Stance],
    pub bones: &'a dyn CrowdBones,
    /// Size on the picture, in halves of its height, of something a metre large and a metre away.
    pub scale: f32,
    /// How much smaller than usual things look before coarser levels take over.
    pub detail: f32,
    /// What looks smaller than this is not drawn.
    pub tiny: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    eye: [f32; 4],
    detail: [f32; 4],
    counts: [u32; 4],
    sizes: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Member {
    place: Affine,
    place_before: Affine,
    first_joint: u32,
    joints: u32,
    hidden: [u32; 2],
    poses: [u32; 2],
    share: f32,
    level: u32,
    rest: u32,
    is_new: u32,
    pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Part {
    offset: Affine,
    color: [f32; 4],
    sphere: [f32; 4],
    uv_offset: [f32; 2],
    sizes: [f32; 2],
    member: u32,
    joint: u32,
    levels: u32,
    piece: u32,
    finest: u32,
    finest_count: u32,
    reach: u32,
    reach_count: u32,
}

impl Part {
    const NOBODY: Self = Self {
        offset: Affine::IDENTITY,
        color: [0.0; 4],
        sphere: [0.0; 4],
        uv_offset: [0.0; 2],
        sizes: [0.0; 2],
        member: NONE,
        joint: NONE,
        levels: 0,
        piece: 0,
        finest: 0,
        finest_count: 0,
        reach: 0,
        reach_count: 0,
    };
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PartNews {
    part: Part,
    slot: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PoseNews {
    slot: u32,
    first: u32,
    count: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Reach {
    center: [f32; 3],
    radius: f32,
    joint: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BatchNumbers {
    first: u32,
    count: u32,
    indices: u32,
    pad: u32,
}

/// Sizes of tiles, see `cull.rs`.
const LEVELS: usize = 6;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LookSettings {
    view_projection: [[f32; 4]; 4],
    picture: [f32; 4],
    counts: [u32; 4],
    levels: [[u32; 4]; LEVELS],
    planes: [[f32; 4]; 6],
}

/// Parts of one mesh and one material, which one call draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Batch {
    pub mesh: MeshId,
    pub material: MaterialId,
}

/// The order of batches: the state of the pipeline, the material and the mesh.
type BatchKey = (u32, u32, u32);

/// Someone who has a place.
struct Known {
    parts: Range<u32>,
    joints: u32,
    rest: u32,
    /// The names of his poses that the graphics card has.
    poses: [Option<u64>; POSES],
    /// For each of these how far from his place a bone is at most.
    reach: [f32; POSES],
    /// The last frame that he was in.
    seen: Option<u64>,
}

impl Known {
    /// The places of two poses among those that are kept, and whether each of them has to be told first.
    fn find(&mut self, wanted: [u64; POSES]) -> [(usize, bool); POSES] {
        let places = wanted.map(|name| self.poses.iter().position(|own| *own == Some(name)));
        let found = match places {
            [Some(from), Some(to)] => [(from, false), (to, false)],
            [Some(from), None] => [(from, false), (1 - from, true)],
            [None, Some(to)] => [(1 - to, true), (to, false)],
            [None, None] if wanted[0] == wanted[1] => [(0, true), (0, false)],
            [None, None] => [(0, true), (1, true)],
        };
        for (name, (place, _)) in wanted.into_iter().zip(found) {
            self.poses[place] = Some(name);
        }
        found
    }
}

/// How far something reaches that hangs from a bone, or from the whole skeleton.
#[derive(Clone, Copy, Default)]
struct Hold {
    /// From there to the middle of its sphere.
    arm: f32,
    /// The most that it is stretched.
    wide: f32,
}

/// The most that a transform stretches one of the axes.
fn longest(m: &Affine3A) -> f32 {
    let axes = [m.matrix3.x_axis, m.matrix3.y_axis, m.matrix3.z_axis];
    axes.map(|axis| axis.length()).into_iter().fold(0.0, f32::max)
}

/// A pose that the graphics card does not have.
struct Missing {
    /// Places among the stances, and which of the two poses.
    stance: u32,
    pose: u32,
    /// Where it goes to, for whom and to which of his places.
    to: (u32, usize),
    first: u32,
    count: u32,
}

/// Free places in a list, as ranges that do not touch.
#[derive(Default)]
struct Places {
    free: BTreeMap<u32, u32>,
    end: u32,
}

impl Places {
    fn take(&mut self, count: u32) -> u32 {
        let fits = self.free.iter().find(|(_, length)| **length >= count).map(|(a, b)| (*a, *b));
        let Some((first, length)) = fits else {
            let first = self.end;
            self.end += count;
            return first;
        };
        self.free.remove(&first);
        if length > count {
            self.free.insert(first + count, length - count);
        }
        first
    }

    fn give_back(&mut self, range: Range<u32>) {
        if range.is_empty() {
            return;
        }
        let (mut first, mut length) = (range.start, range.end - range.start);
        if let Some(after) = self.free.remove(&range.end) {
            length += after;
        }
        if let Some((&before, &own)) = self.free.range(..first).next_back()
            && before + own == first
        {
            (first, length) = (before, own + length);
        }
        self.free.insert(first, length);
    }
}

/// A list on the graphics card that grows with what is in it.
struct Growing {
    buffer: Buffer,
    capacity: usize,
    kind: BufferKind,
    stride: usize,
    /// What the graphics card has is not what there is now.
    is_old: bool,
}

impl Growing {
    fn new(device: &mut dyn Device, kind: BufferKind, stride: usize, first: usize) -> Result<Self> {
        let buffer = device.create_buffer(kind, (stride * first) as u64, &[], false)?;
        Ok(Self { buffer, capacity: first, kind, stride, is_old: true })
    }

    /// Makes room for so many. True if what was there is gone.
    fn fit(&mut self, device: &mut dyn Device, count: usize) -> Result<bool> {
        if count <= self.capacity {
            return Ok(false);
        }
        let capacity = count.next_power_of_two();
        let size = (self.stride * capacity) as u64;
        let new = device.create_buffer(self.kind, size, &[], false)?;
        device.destroy_buffer(std::mem::replace(&mut self.buffer, new));
        (self.capacity, self.is_old) = (capacity, true);
        Ok(true)
    }

    /// Sends a list that stays the same for many frames, if it is not there yet.
    fn keep<T: Pod>(&mut self, device: &mut dyn Device, list: &[T]) -> Result<()> {
        if std::mem::take(&mut self.is_old) { self.send(device, list) } else { Ok(()) }
    }

    fn send<T: Pod>(&self, device: &mut dyn Device, list: &[T]) -> Result<()> {
        if list.is_empty() {
            return Ok(());
        }
        device.send_buffer(self.buffer, bytemuck::cast_slice(list))
    }
}

/// A view that looks at the crowd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    Eye,
    Cascade0,
    Cascade1,
    Cascade2,
    Cascade3,
    Mirror,
}

impl Lane {
    pub const CASCADES: [Self; 4] =
        [Self::Cascade0, Self::Cascade1, Self::Cascade2, Self::Cascade3];
}

/// What one view sees.
struct Seen {
    groups: Groups,
    settings: [Buffer; 2],
    words: Growing,
    blocks: Growing,
    order: Growing,
    numbers: Growing,
}

impl Seen {
    fn new(device: &mut dyn Device) -> Result<Self> {
        let size = size_of::<LookSettings>() as u64;
        let mut settings = || device.create_buffer(BufferKind::Uniform, size, &[], true);
        Ok(Self {
            groups: Groups::default(),
            settings: [settings()?, settings()?],
            words: Growing::new(device, BufferKind::Work, 16, 64)?,
            blocks: Growing::new(device, BufferKind::Work, 4, 64)?,
            order: Growing::new(device, BufferKind::Work, 8, 1024)?,
            numbers: Growing::new(device, BufferKind::Arguments, 2 * NUMBERS as usize, 64)?,
        })
    }
}

struct Pipelines {
    take_parts: Pipeline,
    take_poses: Pipeline,
    bend: Pipeline,
    place: Pipeline,
    gather: Pipeline,
    look: Pipeline,
    sum: Pipeline,
    sum_blocks: Pipeline,
    write_order: Pipeline,
    write_numbers: Pipeline,
}

struct Buffers {
    settings: Buffer,
    /// How many parts are in the list.
    listed: Buffer,
    members: Growing,
    part_news: Growing,
    pose_news: Growing,
    bones: Growing,
    rests: Growing,
    reaches: Growing,
    list: Growing,
    batches: Growing,
    parts: Growing,
    poses: Growing,
    joints: [Growing; 2],
    instances: Growing,
    places_before: Growing,
    rooms: Growing,
    /// A bit for each part of the list that is drawn in this frame.
    there: Growing,
}

/// Where a pass finds the instances of the crowd and their joints, now and in the frame before.
#[derive(Clone, Copy)]
pub(crate) struct Instances {
    pub instances: Buffer,
    pub joints: Buffer,
    pub places_before: Buffer,
    pub joints_before: Buffer,
}

pub(crate) struct Crowd {
    pipelines: Pipelines,
    buffers: Buffers,
    lanes: Vec<Seen>,
    groups: Groups,
    known: Vec<Option<Known>>,
    free: Vec<u32>,
    places: Places,
    parts: Vec<Part>,
    holds: Vec<Hold>,
    /// For each part its batch and its place in that.
    of_batch: Vec<(BatchKey, u32)>,
    batches: BTreeMap<BatchKey, (Batch, u32, Vec<u32>)>,
    /// The batches with something in them, as they stand in the list, and whether anything of them may be seen.
    pub drawn: Vec<(Batch, bool)>,
    /// Parts that the graphics card does not know yet.
    changed: Vec<u32>,
    lists_changed: bool,
    /// The parts of each batch, one batch after the other, and where each begins.
    list: Vec<u32>,
    numbers: Vec<BatchNumbers>,
    rests: Vec<Affine>,
    rests_of: HashMap<Vec<u32>, u32>,
    reaches: Vec<Reach>,
    reaches_of: HashMap<MeshId, [u32; 2]>,
    members: Vec<Member>,
    /// Which of the two lists of joints is that of this frame.
    turn: usize,
    /// What the members are missing: a stance, which of its poses, and where that goes.
    missing: Vec<Missing>,
    bones: Vec<Bone>,
    /// Frames with a crowd up to now.
    frame: u64,
    count: u32,
    /// Somebody of it is in the frame that is being drawn.
    pub is_drawn: bool,
    /// What [`Self::instances`] gives is not what it was.
    pub has_moved: bool,
}

const FIRST_MEMBERS: usize = 64;
const FIRST_PARTS: usize = 2048;
/// A batch of no more parts than this is looked over before it is drawn.
const FEW: u32 = 8;

impl Crowd {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let head = include_str!("shaders/crowd.wgsl");
        let part = |name, source| Shader::parse(name, &[head, source]);
        let take = part("crowd take", include_str!("shaders/crowd_take.wgsl"))?;
        let bend = part("crowd bend", include_str!("shaders/crowd_bend.wgsl"))?;
        let place = part("crowd place", include_str!("shaders/crowd_place.wgsl"))?;
        let gather = include_str!("shaders/crowd_gather.wgsl");
        let gather = Shader::parse("crowd gather", &[gather])?;
        let sources =
            [include_str!("shaders/crowd_look.wgsl"), include_str!("shaders/hidden.wgsl")];
        let look = Shader::parse("crowd look", &sources)?;
        let pipelines = Pipelines {
            take_parts: device.create_compute(&take, "take_parts")?,
            take_poses: device.create_compute(&take, "take_poses")?,
            bend: device.create_compute(&bend, "bend")?,
            place: device.create_compute(&place, "place")?,
            gather: device.create_compute(&gather, "gather")?,
            look: device.create_compute(&look, "look")?,
            sum: device.create_compute(&look, "sum")?,
            sum_blocks: device.create_compute(&look, "sum_blocks")?,
            write_order: device.create_compute(&look, "write_order")?,
            write_numbers: device.create_compute(&look, "write_numbers")?,
        };
        let (affine, settings) = (size_of::<Affine>(), size_of::<Settings>() as u64);
        let settings = device.create_buffer(BufferKind::Uniform, settings, &[], true)?;
        let listed = device.create_buffer(BufferKind::Uniform, 16, &[], true)?;
        let mut work = |stride, first| Growing::new(device, BufferKind::Work, stride, first);
        let members = work(size_of::<Member>(), FIRST_MEMBERS)?;
        let part_news = work(size_of::<PartNews>(), FIRST_PARTS)?;
        let pose_news = work(size_of::<PoseNews>(), FIRST_MEMBERS)?;
        let bones = work(size_of::<Bone>(), FIRST_MEMBERS * CROWD_JOINTS)?;
        let rests = work(affine, 2 * CROWD_JOINTS)?;
        let reaches = work(size_of::<Reach>(), 1024)?;
        let list = work(4, FIRST_PARTS)?;
        let batches = work(size_of::<BatchNumbers>(), 64)?;
        let joints = affine * CROWD_JOINTS;
        let buffers = Buffers {
            settings,
            listed,
            members,
            part_news,
            pose_news,
            bones,
            rests,
            reaches,
            list,
            batches,
            parts: work(size_of::<Part>(), FIRST_PARTS)?,
            poses: work(joints * POSES, FIRST_MEMBERS)?,
            joints: [work(joints, FIRST_MEMBERS)?, work(joints, FIRST_MEMBERS)?],
            instances: work(80, FIRST_PARTS)?,
            places_before: work(affine, FIRST_PARTS)?,
            rooms: work(32, FIRST_PARTS)?,
            there: work(4, FIRST_PARTS / 32 + 1)?,
        };
        Ok(Self {
            pipelines,
            buffers,
            lanes: vec![],
            groups: Groups::default(),
            known: vec![],
            free: vec![],
            places: Places::default(),
            parts: vec![],
            holds: vec![],
            of_batch: vec![],
            batches: BTreeMap::new(),
            drawn: vec![],
            changed: vec![],
            lists_changed: false,
            list: vec![],
            numbers: vec![],
            rests: vec![],
            rests_of: HashMap::new(),
            reaches: vec![],
            reaches_of: HashMap::new(),
            members: vec![],
            turn: 0,
            missing: vec![],
            bones: vec![],
            frame: 0,
            count: 0,
            is_drawn: false,
            has_moved: false,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Lets go of the resources of targets that are about to be destroyed.
    pub fn forget(&mut self, device: &mut dyn Device) {
        self.groups.clear(device);
        self.lanes.iter_mut().for_each(|lane| lane.groups.clear(device));
    }

    /// Takes somebody in. `rest` leads from the space of the model at rest to that of each bone, and `about` tells of each
    /// part the state of its pipeline, how many indices its mesh has and where that is. None if there is no room for him.
    pub fn add(
        &mut self,
        device: &mut dyn Device,
        rest: &[Affine],
        parts: &[CrowdPart],
        about: &[(u32, u32, &MeshBounds)],
    ) -> Result<Option<MemberId>> {
        let fits = rest.len() <= CROWD_JOINTS
            && self.parts.len() + parts.len() <= MOST_PARTS
            && self.known.len() - self.free.len() < MOST_MEMBERS
            && parts.iter().all(|part| usize::from(part.piece) < CROWD_PIECES);
        if !fits || rest.is_empty() {
            return Ok(None);
        }
        let slot = self.free.pop().unwrap_or_else(|| {
            self.known.push(None);
            self.known.len() as u32 - 1
        });
        let bits = rest.iter().flat_map(|m| m.0.into_iter().flatten().map(f32::to_bits)).collect();
        let (rests, is_old) = (&mut self.rests, &mut self.buffers.rests.is_old);
        let rest_first = *self.rests_of.entry(bits).or_insert_with(|| {
            *is_old = true;
            rests.extend(rest);
            (rests.len() - rest.len()) as u32
        });
        let first = self.places.take(parts.len() as u32);
        let end = first as usize + parts.len();
        if self.parts.len() < end {
            self.parts.resize(end, Part::NOBODY);
            self.holds.resize(end, Hold::default());
            self.of_batch.resize(end, ((0, 0, 0), 0));
        }
        for (at, (part, (state, indices, bounds))) in (first..).zip(parts.iter().zip(about)) {
            let (reach, reach_count) = match part.bends {
                true => self.reach_of(part.mesh, bounds).into(),
                false => (0, 0),
            };
            let (joint, offset) = part.hangs.unwrap_or((NONE, Affine::IDENTITY));
            // As seen from the bone itself.
            let held = match part.hangs {
                Some((joint, offset)) => {
                    Affine3A::from(rest[joint as usize]) * Affine3A::from(offset)
                }
                None => Affine3A::IDENTITY,
            };
            let [x, y, z, _] = part.sphere;
            let arm = held.transform_point3(Vec3::new(x, y, z)).length();
            self.holds[at as usize] = Hold { arm, wide: longest(&held) };
            let [from, below] = part.levels.map(u32::from);
            self.parts[at as usize] = Part {
                offset,
                color: part.color,
                sphere: part.sphere,
                uv_offset: part.uv_offset,
                sizes: part.sizes,
                member: slot,
                joint,
                levels: from | below << 8 | u32::from(part.level) << 16,
                piece: u32::from(part.piece),
                finest: first + part.finest[0] as u32,
                finest_count: part.finest[1] as u32,
                reach,
                reach_count,
            };
            self.changed.push(at);
            let key = (*state, part.material.0, part.mesh.0);
            let batch = Batch { mesh: part.mesh, material: part.material };
            let (.., list) = self.batches.entry(key).or_insert_with(|| (batch, *indices, vec![]));
            self.of_batch[at as usize] = (key, list.len() as u32);
            list.push(at);
        }
        self.lists_changed = true;
        let parts = first..end as u32;
        let joints = rest.len() as u32;
        self.known[slot as usize] = Some(Known {
            parts,
            joints,
            rest: rest_first,
            poses: [None; POSES],
            reach: [0.0; POSES],
            seen: None,
        });
        self.count += 1;
        self.make_room(device)?;
        Ok(Some(MemberId(slot)))
    }

    /// The spheres around what each joint of a mesh moves.
    fn reach_of(&mut self, mesh: MeshId, bounds: &MeshBounds) -> [u32; 2] {
        let (reaches, is_old) = (&mut self.reaches, &mut self.buffers.reaches.is_old);
        *self.reaches_of.entry(mesh).or_insert_with(|| {
            *is_old = true;
            let first = reaches.len() as u32;
            reaches.extend(bounds.reaches().map(|(joint, center, radius)| Reach {
                center: center.into(),
                radius,
                joint,
                pad: [0; 3],
            }));
            [first, reaches.len() as u32 - first]
        })
    }

    pub fn remove(&mut self, member: MemberId) {
        let Some(known) = self.known.get_mut(member.0 as usize).and_then(Option::take) else {
            return;
        };
        for at in known.parts.clone() {
            let (key, place) = self.of_batch[at as usize];
            if let Some((.., list)) = self.batches.get_mut(&key) {
                list.swap_remove(place as usize);
                if let Some(moved) = list.get(place as usize) {
                    self.of_batch[*moved as usize].1 = place;
                }
                if list.is_empty() {
                    self.batches.remove(&key);
                }
            }
            self.parts[at as usize] = Part::NOBODY;
            self.changed.push(at);
        }
        self.places.give_back(known.parts);
        self.free.push(member.0);
        self.lists_changed = true;
        self.count -= 1;
    }

    /// Makes room for everybody who is known.
    fn make_room(&mut self, device: &mut dyn Device) -> Result<()> {
        let (members, parts) = (self.known.len(), self.parts.len());
        let Buffers { poses, joints, instances, places_before, rooms, .. } = &mut self.buffers;
        let mut grown = poses.fit(device, members)?;
        for list in joints {
            grown |= list.fit(device, members)?;
        }
        if grown {
            // What was in them is gone.
            for own in self.known.iter_mut().flatten() {
                (own.poses, own.seen) = ([None; POSES], None);
            }
        }
        for list in [instances, places_before, rooms] {
            grown |= list.fit(device, parts)?;
        }
        if self.buffers.parts.fit(device, parts)? {
            grown = true;
            self.changed = (0..parts as u32).collect();
        }
        if grown {
            self.has_moved = true;
            self.forget(device);
        }
        Ok(())
    }

    /// Hands over what a frame has to tell, and adds the work that puts everybody where he belongs.
    pub fn begin(
        &mut self,
        device: &mut dyn Device,
        frame: &CrowdFrame,
        eye: [f32; 3],
        steps: &mut Steps,
    ) -> Result<()> {
        self.turn = 1 - self.turn;
        if std::mem::take(&mut self.lists_changed) {
            self.arrange();
        }
        self.write_members(frame);
        self.ask_for_bones(frame.bones);
        self.look_over(frame, eye.into());
        let pose_news = self.missing.iter().map(|own| PoseNews {
            slot: own.to.0 * POSES as u32 + own.to.1 as u32,
            first: own.first,
            count: own.count,
            pad: 0,
        });
        let pose_news: Vec<_> = pose_news.collect();
        self.changed.sort_unstable();
        self.changed.dedup();
        let news =
            |slot: &u32| PartNews { part: self.parts[*slot as usize], slot: *slot, pad: [0; 3] };
        let part_news: Vec<_> = self.changed.iter().map(news).collect();
        self.changed.clear();
        let settings = Settings {
            eye: [eye[0], eye[1], eye[2], frame.scale],
            detail: [frame.detail, frame.tiny, 0.0, 0.0],
            counts: [
                self.members.len() as u32,
                self.parts.len() as u32,
                part_news.len() as u32,
                pose_news.len() as u32,
            ],
            sizes: [CROWD_JOINTS as u32, 0, 0, 0],
        };
        let own = &mut self.buffers;
        let grown = own.members.fit(device, self.members.len())?
            | own.part_news.fit(device, part_news.len())?
            | own.pose_news.fit(device, pose_news.len())?
            | own.bones.fit(device, self.bones.len())?
            | own.rests.fit(device, self.rests.len())?
            | own.reaches.fit(device, self.reaches.len())?
            | own.list.fit(device, self.list.len())?
            | own.there.fit(device, self.list.len() / 32 + 1)?
            | own.batches.fit(device, self.numbers.len())?;
        device.write_buffer(own.settings, bytemuck::bytes_of(&settings))?;
        let listed = [self.list.len() as u32, 0, 0, 0];
        device.write_buffer(own.listed, bytemuck::bytes_of(&listed))?;
        own.members.send(device, &self.members)?;
        own.part_news.send(device, &part_news)?;
        own.pose_news.send(device, &pose_news)?;
        own.bones.send(device, &self.bones)?;
        own.rests.keep(device, &self.rests)?;
        own.reaches.keep(device, &self.reaches)?;
        own.list.keep(device, &self.list)?;
        own.batches.keep(device, &self.numbers)?;
        if grown {
            self.forget(device);
        }

        let own = &self.buffers;
        let [now, before] = [self.turn, 1 - self.turn].map(|turn| own.joints[turn].buffer);
        let common = [own.settings, own.members.buffer];
        let with = |more: &[Buffer]| -> Vec<Resource> {
            common.iter().chain(more).map(|buffer| Resource::Buffer(*buffer)).collect()
        };
        let take = with(&[
            own.part_news.buffer,
            own.parts.buffer,
            own.pose_news.buffer,
            own.bones.buffer,
            own.poses.buffer,
        ]);
        let bend = with(&[own.poses.buffer, own.rests.buffer, now, before]);
        let place = with(&[
            own.parts.buffer,
            now,
            before,
            own.reaches.buffer,
            own.instances.buffer,
            own.places_before.buffer,
            own.rooms.buffer,
        ]);
        let gather = [own.listed, own.rooms.buffer, own.list.buffer, own.there.buffer];
        let gather = gather.map(Resource::Buffer);
        let take = self.groups.get(device, self.pipelines.take_parts, &take)?;
        let bend = self.groups.get(device, self.pipelines.bend, &bend)?;
        let place = self.groups.get(device, self.pipelines.place, &place)?;
        let gather = self.groups.get(device, self.pipelines.gather, &gather)?;
        let [members, parts, part_news, pose_news] = settings.counts;
        let people = [
            (self.pipelines.take_parts, take, part_news.div_ceil(32)),
            (self.pipelines.take_poses, take, pose_news.div_ceil(8)),
            (self.pipelines.bend, bend, members.div_ceil(8)),
        ];
        let things = [
            (self.pipelines.place, place, parts.div_ceil(32)),
            (self.pipelines.gather, gather, (listed[0] / 32 + 1).div_ceil(8)),
        ];
        for (name, work) in [("crowd", &people[..]), ("crowd parts", &things)] {
            let work = work.iter().filter(|(.., across)| *across > 0);
            let dispatches = work.map(|(pipeline, bindings, across)| Dispatch {
                pipeline: *pipeline,
                bindings: *bindings,
                groups: [*across, 1],
            });
            steps.compute(name, dispatches);
        }
        Ok(())
    }

    fn write_members(&mut self, frame: &CrowdFrame) {
        let nobody = Member {
            place: Affine::IDENTITY,
            place_before: Affine::IDENTITY,
            first_joint: 0,
            joints: 0,
            hidden: [0; 2],
            poses: [0; 2],
            share: 0.0,
            level: 0,
            rest: 0,
            is_new: 0,
            pad: [0; 2],
        };
        self.members.clear();
        self.members.resize(self.known.len(), nobody);
        self.missing.clear();
        self.frame += 1;
        let mut bones = 0;
        for (at, stance) in (0..).zip(frame.stances) {
            let slot = stance.member.0;
            let Some(Some(known)) = self.known.get_mut(slot as usize) else { continue };
            let first_pose = slot * POSES as u32;
            let poses = known.find(stance.poses);
            for (pose, (place, is_missing)) in (0..).zip(poses) {
                if is_missing {
                    let (to, count) = ((slot, place), known.joints);
                    self.missing.push(Missing { stance: at, pose, to, first: bones, count });
                    bones += count;
                }
            }
            self.members[slot as usize] = Member {
                place: stance.place,
                place_before: stance.place_before,
                first_joint: slot * CROWD_JOINTS as u32,
                joints: known.joints,
                hidden: [stance.hidden as u32, (stance.hidden >> 32) as u32],
                poses: poses.map(|(place, _)| first_pose + place as u32),
                share: stance.share,
                level: u32::from(stance.level),
                rest: known.rest,
                is_new: u32::from(known.seen != Some(self.frame - 1)),
                pad: [0; 2],
            };
            known.seen = Some(self.frame);
        }
    }

    /// Gets the bones of the poses that are missing.
    fn ask_for_bones(&mut self, bones: &dyn CrowdBones) {
        let all = self.missing.last().map_or(0, |last| last.first + last.count);
        self.bones.resize(all as usize, Bone::default());
        let mut rest = &mut self.bones[..];
        let work = self
            .missing
            .iter()
            .map(|own| (own, rest.split_off_mut(..own.count as usize).unwrap_or_default()));
        let work: Vec<_> = work.collect();
        let reach = work.into_par_iter().with_min_len(64).map(|(own, to)| {
            bones.write(own.stance as usize, own.pose as usize, to);
            to.iter().map(|bone| Vec3::from(bone.place).length()).fold(0.0, f32::max)
        });
        let reach: Vec<f32> = reach.collect();
        for (own, reach) in self.missing.iter().zip(reach) {
            if let Some(known) = &mut self.known[own.to.0 as usize] {
                known.reach[own.to.1] = reach;
            }
        }
    }

    /// Finds out of which batches nothing can be seen. Each face is a batch of its own, and only those that are near are
    /// drawn with it. To ask the graphics card about all of them would take longer than everything else.
    fn look_over(&mut self, frame: &CrowdFrame, eye: Vec3) {
        let may = |numbers: &BatchNumbers| {
            let parts = numbers.first as usize..(numbers.first + numbers.count) as usize;
            numbers.count > FEW
                || self.list[parts].iter().any(|at| self.may_be_drawn(*at as usize, frame, eye))
        };
        let seen: Vec<bool> = self.numbers.par_iter().with_min_len(256).map(may).collect();
        self.drawn.iter_mut().zip(seen).for_each(|(drawn, seen)| drawn.1 = seen);
    }

    /// False only if a part is not drawn whatever pose its member is in. `is_drawn` in `crowd_place.wgsl` decides in the end.
    fn may_be_drawn(&self, at: usize, frame: &CrowdFrame, eye: Vec3) -> bool {
        let part = &self.parts[at];
        let (Some(member), Some(Some(known))) =
            (self.members.get(part.member as usize), self.known.get(part.member as usize))
        else {
            return false;
        };
        if member.joints == 0 || member.level != 0 || part.levels >> 16 != 0 {
            return member.joints != 0;
        }
        let place = Affine3A::from(member.place);
        let (stretch, far) = (longest(&place), Vec3::from(place.translation).distance(eye));
        let reach = known.reach.into_iter().fold(0.0, f32::max);
        let finest = part.finest as usize..(part.finest + part.finest_count) as usize;
        finest.into_iter().any(|at| {
            let (own, hold) = (&self.parts[at], self.holds[at]);
            let radius = own.sphere[3] * hold.wide * stretch;
            let from = if own.joint == NONE { 0.0 } else { reach };
            let away = far - (from + hold.arm) * stretch;
            // A little more, since the graphics card rounds otherwise.
            let most = 1.001 * radius * frame.scale / (away - radius).max(1e-3);
            most * frame.detail >= part.sizes[0]
        })
    }

    /// Lists the parts of each batch.
    fn arrange(&mut self) {
        self.list.clear();
        self.numbers.clear();
        self.drawn.clear();
        for (batch, indices, parts) in self.batches.values() {
            let (first, count) = (self.list.len() as u32, parts.len() as u32);
            self.numbers.push(BatchNumbers { first, count, indices: *indices, pad: 0 });
            self.drawn.push((*batch, true));
            self.list.extend(parts);
        }
        self.buffers.list.is_old = true;
        self.buffers.batches.is_old = true;
    }

    /// Adds the work that finds what a view sees: its number, world to clip space, and the tiles for what is hidden.
    pub fn look(
        &mut self,
        device: &mut dyn Device,
        lane: usize,
        view: &Mat4,
        tiles: Option<&Tiles>,
        round: Round,
        steps: &mut Steps,
    ) -> Result<()> {
        while self.lanes.len() <= lane {
            self.lanes.push(Seen::new(device)?);
        }
        let parts = self.list.len();
        let (batches, words) = (self.drawn.len(), parts / 32 + 1);
        let blocks = words.div_ceil(BLOCK as usize);
        let own = &mut self.lanes[lane];
        let grown = own.words.fit(device, words)?
            | own.blocks.fit(device, blocks + 1)?
            | own.order.fit(device, parts)?
            | own.numbers.fit(device, batches)?;
        if grown {
            own.groups.clear(device);
        }
        let own = &mut self.lanes[lane];
        let [x, y, z, w] = view.transpose().to_cols_array_2d().map(Vec4::from_array);
        let (tiles_view, picture, levels) = tiles.map_or_else(Default::default, Tiles::told);
        let settings = LookSettings {
            view_projection: tiles_view,
            picture,
            counts: [parts as u32, batches as u32, words as u32, round as u32],
            levels,
            planes: [w + x, w - x, w + y, w - y, z, w - z].map(|plane| plane.to_array()),
        };
        let values = own.settings[round as usize];
        device.write_buffer(values, bytemuck::bytes_of(&settings))?;
        let buffers = &self.buffers;
        let resources = [
            values,
            buffers.rooms.buffer,
            buffers.list.buffer,
            buffers.batches.buffer,
            // Something has to be there, and nobody looks at it without tiles.
            tiles.map_or(buffers.batches.buffer, Tiles::buffer),
            own.words.buffer,
            own.blocks.buffer,
            own.order.buffer,
            own.numbers.buffer,
            buffers.there.buffer,
        ];
        let resources = resources.map(Resource::Buffer);
        let bindings = own.groups.get(device, self.pipelines.look, &resources)?;
        let words = words as u32;
        let work = [
            (self.pipelines.look, words.div_ceil(8)),
            (self.pipelines.sum, blocks as u32),
            (self.pipelines.sum_blocks, 1),
            (self.pipelines.write_order, words.div_ceil(16)),
            (self.pipelines.write_numbers, (batches as u32).div_ceil(16)),
        ];
        let work = work.into_iter().filter(|(_, across)| *across > 0);
        let dispatches: Vec<_> = work
            .map(|(pipeline, across)| Dispatch { pipeline, bindings, groups: [across, 1] })
            .collect();
        steps.compute("crowd look", dispatches);
        Ok(())
    }

    /// Where the draws of a view find their instances, and the numbers of the first batch of a round.
    pub fn draws(&self, lane: usize, round: Round) -> Option<(Buffer, Buffer, u32)> {
        let own = self.lanes.get(lane)?;
        let first = round as u32 * self.drawn.len() as u32 * NUMBERS;
        Some((own.order.buffer, own.numbers.buffer, first))
    }

    pub fn instances(&self) -> Instances {
        let Buffers { instances, joints, places_before, .. } = &self.buffers;
        Instances {
            instances: instances.buffer,
            joints: joints[self.turn].buffer,
            places_before: places_before.buffer,
            joints_before: joints[1 - self.turn].buffer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_poses_that_are_not_there_have_to_be_told() {
        let mut known = Known {
            parts: 0..0,
            joints: 1,
            rest: 0,
            poses: [None; 2],
            reach: [0.0; 2],
            seen: None,
        };
        let mut told = |from: u64, to: u64| known.find([from, to]);
        assert_eq!(told(7, 7), [(0, true), (0, false)]);
        assert_eq!(told(7, 8), [(0, false), (1, true)]);
        assert_eq!(told(7, 8), [(0, false), (1, false)]);
        // The new one takes the place of the one that is over.
        assert_eq!(told(8, 9), [(1, false), (0, true)]);
        assert_eq!(told(20, 21), [(0, true), (1, true)]);
        // Back to the one before.
        assert_eq!(told(19, 20), [(1, true), (0, false)]);
    }

    #[test]
    fn places_that_are_given_back_are_taken_again() {
        let mut places = Places::default();
        let [a, b, c] = [5, 7, 3].map(|count| places.take(count));
        assert_eq!(([a, b, c], places.end), ([0, 5, 12], 15));
        places.give_back(5..12);
        assert_eq!((places.take(4), places.take(3), places.take(1)), (5, 9, 15));
        // Those that touch each other are one again.
        places.give_back(0..5);
        places.give_back(9..12);
        places.give_back(5..9);
        assert_eq!((places.take(12), places.end), (0, 16));
    }
}
