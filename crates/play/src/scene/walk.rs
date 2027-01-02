//! How something with a body gets about: along walls, over steps, up and down slopes, and off ledges.

use super::{Ground, Hit, Scene, near::Near};
use glam::{DVec2, DVec3};

/// A body that goes upright through a scene, or that lies along its way like that of a horse. It is as thick as `radius`
/// around a line, and its foot is below that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Everything stays at least so far away from that line.
    pub radius: f64,
    /// The lower and the upper end of the line, above the foot.
    pub low: f64,
    pub high: f64,
    /// Radians beyond which a slope is a wall.
    pub steepest: f64,
    /// For a body that lies: how far the two ends are ahead of the foot, and where it points on the map.
    pub lies: Option<([f64; 2], DVec2)>,
}

/// A person of the usual size.
impl Default for Walker {
    fn default() -> Self {
        Self::person(1.0)
    }
}

/// How thick a body is, and how far it keeps off every surface.
const WIDE: [f64; 2] = [0.25, 0.05];

impl Walker {
    /// A person of some size. Nothing is too steep for people by itself.
    pub fn person(size: f64) -> Self {
        let steepest = std::f64::consts::FRAC_PI_2;
        Self {
            radius: WIDE[0] + WIDE[1],
            low: 0.75 * size,
            high: 1.45 * size,
            steepest,
            lies: None,
        }
    }

    /// Something upright that is so wide and so high, and goes over what is low in the same way as a person.
    pub fn upright(radius: f64, height: f64) -> Self {
        let own = Self::person((height - radius).max(radius) / 1.45);
        Self { radius, ..own }
    }

    /// A horse of some size that points there on the map.
    pub fn horse(size: f64, ahead: DVec2) -> Self {
        let [back, front] = openwarband_mission::horses::LONG.map(|far| f64::from(far) * size);
        let [low, high] = openwarband_mission::horses::HIGH.map(f64::from);
        Self {
            radius: f64::from(openwarband_mission::horses::THICK[0]) + WIDE[1],
            low: low * size,
            high: high * size,
            steepest: f64::from(openwarband_mission::horses::STEEPEST).to_radians(),
            lies: Some(([back, front], ahead)),
        }
    }

    /// The highest edge that does not touch it.
    pub fn step(&self) -> f64 {
        self.low - self.radius
    }

    /// The ends of the line in the middle of the body of somebody who stands here.
    fn ends(&self, foot: DVec3) -> [DVec3; 2] {
        let ([back, front], ahead) = self.lies.unwrap_or_default();
        [foot + (ahead * back).extend(self.low), foot + (ahead * front).extend(self.high)]
    }

    /// What stops it on this way, and how it gets out of what it is in.
    fn sweep(&self, scene: &Near, foot: DVec3, way: DVec3) -> Option<Hit> {
        let [low, high] = self.ends(foot);
        match self.lies {
            Some(_) => scene.sweep_lying([low, high], self.radius, way),
            None => {
                let foot = low - DVec3::Z * self.radius;
                scene.sweep(foot, self.radius, high.z - low.z + 2.0 * self.radius, way)
            }
        }
    }

    /// Metres from its foot to the places of a box around it that it may touch, to the sides, down and up.
    fn around(&self) -> [f64; 3] {
        let long = self.lies.map_or(0.0, |([back, front], _)| back.abs().max(front.abs()));
        let side = self.radius + long;
        [side, self.low.min(self.high) - self.radius, self.low.max(self.high) + self.radius]
    }
}

/// How something goes on for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// How far it comes up at most, and how far below its foot the ground may be so that it still stands on it.
    pub climbs: f64,
    pub drops: f64,
    /// How far it comes at most out of something that it is in.
    pub gets_out: f64,
    /// It is in the air, and its way goes up or down as well.
    pub floats: bool,
}

impl Pace {
    /// As much as there is, for whoever only wants to know where somebody gets.
    pub const AT_ONCE: Self =
        Self { climbs: f64::INFINITY, drops: 0.5, gets_out: f64::INFINITY, floats: false };
}

/// Where a walker has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    pub foot: DVec3,
    /// What it stands on. Nothing in the air.
    pub ground: Option<Ground>,
    /// What kept it from going all the way.
    pub wall: Option<Hit>,
}

/// Walls that one move may slide along, one after the other.
const MOST_WALLS: usize = 5;
/// A foot that is this close to the ground stands on it.
const TOUCHING: f64 = 0.02;
/// Ground that is so much higher than a foot is a wall.
const TOO_HIGH: f64 = openwarband_mission::walking::TOO_HIGH as f64;

/// The same, along the map.
fn level(normal: DVec3) -> DVec3 {
    normal.with_z(0.0).normalize_or_zero()
}

impl Walker {
    /// The ground under the middle of a foot, no farther down than that and no wall up. There may be a crack between two things
    /// that stand side by side, into which nobody falls.
    fn ground(&self, scene: &Near, foot: DVec3, down: f64) -> Option<Ground> {
        /// Metres to the sides where the ground is looked for beside a crack.
        const CRACK: f64 = 0.02;
        let at = |side: DVec3| scene.ground(foot + side + DVec3::Z * TOO_HIGH, TOO_HIGH + down);
        at(DVec3::ZERO).or_else(|| {
            let sides = [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y];
            let beside = sides.into_iter().filter_map(|side| at(side * CRACK));
            beside.max_by(|a, b| a.height.total_cmp(&b.height))
        })
    }

    /// The same as [`Walker::go`] for one who stands on gentle ground with nothing else around. Then only the height of the
    /// ground under his middle matters. Nothing for everybody else.
    fn stroll(&self, scene: &Near, foot: DVec3, way: DVec3, pace: &Pace) -> Option<Walk> {
        let rises = scene.rises().filter(|_| !pace.floats && way.z == 0.0)?;
        let to = foot + way;
        let ground = self.ground(scene, to, pace.drops)?;
        // The ground is no closer to the line in its body than this, wherever the foot has been on its way.
        let under = rises * way.length() + (foot.z - ground.height).abs();
        let [back, front] = self.lies.map_or([0.0; 2], |(ends, _)| ends.map(f64::abs));
        let least = (self.low - rises * back).min(self.high - rises * front) - under;
        if least < (self.radius + 1e-3) * (1.0 + rises * rises).sqrt() {
            return None;
        }
        Some(self.stands(to, foot.z, ground, pace, None))
    }

    /// Somebody who has got here and stands on that ground now. It takes him a while to come up.
    fn stands(
        &self,
        foot: DVec3,
        before: f64,
        ground: Ground,
        pace: &Pace,
        wall: Option<Hit>,
    ) -> Walk {
        let height = ground.height.min(foot.z.max(before + pace.climbs));
        Walk { foot: foot.with_z(height), ground: Some(ground), wall }
    }

    /// Moves it, whatever is in the way.
    fn go(&self, scene: &Near, foot: DVec3, way: DVec3, pace: &Pace) -> Walk {
        let before = foot;
        let mut foot = foot;
        // Something may have been put where it is.
        if let Some(out) = self.sweep(scene, foot, DVec3::ZERO).and_then(|hit| hit.out) {
            foot += out.with_z(out.z.max(0.0)).clamp_length_max(pace.gets_out);
        }
        let (foot, wall) = self.slide(scene, foot, way, pace.floats);
        let down = if pace.floats { 0.0 } else { pace.drops + (foot.z - before.z).max(0.0) };
        match self.ground(scene, foot, down) {
            Some(ground) => self.stands(foot, before.z, ground, pace, wall),
            None => match self.held(scene, foot) {
                Some(ground) => {
                    Walk { foot: foot.with_z(ground.height), ground: Some(ground), wall }
                }
                None => Walk { foot, ground: None, wall },
            },
        }
    }

    /// What holds it up that has no ground under its middle: edges on two sides of a gap that is too narrow for it. From a single
    /// one it slides off.
    fn held(&self, scene: &Near, foot: DVec3) -> Option<Ground> {
        /// Metres down in which it has to touch something, and aside in which something else has to be.
        const NEAR: [f64; 2] = [0.05, 0.03];
        let [down, aside] = NEAR;
        let hit = self.sweep(scene, foot, DVec3::NEG_Z * down).filter(|hit| hit.normal.z > 0.0)?;
        let at = foot - DVec3::Z * (down * hit.share);
        // It does not climb the other one for that.
        let flat = Self { steepest: 0.0, ..*self };
        let (to, _) = flat.slide(scene, at, level(hit.normal) * aside, false);
        let Hit { normal, material, part, .. } = hit;
        (to.distance(at) < aside / 2.0).then_some(Ground { height: at.z, normal, material, part })
    }

    /// Goes as far as it can, then on along what is in the way. Nothing holds it back there.
    fn slide(&self, scene: &Near, foot: DVec3, way: DVec3, floats: bool) -> (DVec3, Option<Hit>) {
        let (mut foot, mut rest, mut wall) = (foot, way, None);
        let mut before: Option<DVec3> = None;
        for _ in 0..MOST_WALLS {
            if rest.length_squared() < 1e-12 {
                break;
            }
            let Some(hit) = self.sweep(scene, foot, rest) else {
                foot += rest;
                break;
            };
            foot += rest * hit.share;
            rest *= 1.0 - hit.share;
            wall = Some(hit);
            let normal = match hit.normal {
                // What hangs down from above presses nobody into the ground, and nothing that is too steep is climbed.
                normal if normal.z < 0.0 && !floats => level(normal),
                normal if normal.z < self.steepest.cos() => level(normal),
                normal => normal,
            };
            rest -= normal * rest.dot(normal).min(0.0);
            // Where two walls meet, there is only the way along both of them.
            if let Some(other) = before.filter(|other| rest.dot(*other) < -1e-9) {
                let along = other.cross(normal).normalize_or_zero();
                rest = along * rest.dot(along);
                if !floats {
                    rest.z = rest.z.max(0.0);
                }
            }
            if normal == DVec3::ZERO {
                break;
            }
            before = Some(normal);
        }
        (foot, wall)
    }
}

impl Scene {
    /// Moves something that walks. It follows the ground up and down steps, and goes along what it cannot get over. If its way
    /// goes up or down, it rises or falls until there is ground, unless it stands on some already.
    pub fn walk(&self, foot: DVec3, walker: &Walker, way: DVec3) -> Walk {
        /// Whoever falls slides off what is beside him, and so goes only so far at once.
        const PIECE: f64 = 0.1;
        let floats = way.z > 0.0
            || way.z < 0.0 && self.ground(foot + DVec3::Z * TOUCHING, 2.0 * TOUCHING).is_none();
        if !floats {
            return self.stride(foot, walker, way.with_z(0.0), &Pace::AT_ONCE);
        }
        let pieces = (-way.z / PIECE).ceil().clamp(1.0, 10_000.0);
        let pace = Pace { floats, ..Pace::AT_ONCE };
        let mut walk = self.stride(foot, walker, way / pieces, &pace);
        for _ in 1..pieces as u32 {
            if walk.ground.is_some() {
                break;
            }
            walk = self.stride(walk.foot, walker, way / pieces, &pace);
        }
        walk
    }

    /// The same for somebody who does it in a moment, and gets no farther than he can.
    pub fn stride(&self, foot: DVec3, walker: &Walker, way: DVec3, pace: &Pace) -> Walk {
        let [side, low, high] = walker.around();
        let wide = DVec3::splat(side + way.truncate().length() + WIDE[1]);
        // As far down as the ground may be, and as far up as it gets.
        let climbs = way.length();
        let under = (pace.drops + climbs - way.z.min(0.0)).max(-low);
        let above = high.max(TOO_HIGH) + climbs;
        let low = foot - wide.with_z(under + WIDE[1]);
        let high = foot + wide.with_z(above + WIDE[1]);
        let near = Near::around(self, foot, low, high, walker.lies.is_some());
        let walk = walker.stroll(&near, foot, way, pace);
        walk.unwrap_or_else(|| walker.go(&near, foot, way, pace))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};
    use openwarband_mission::walking;

    /// The top of a box and its four sides.
    fn block(scene: &mut Scene, low: [f32; 3], high: [f32; 3]) {
        let [x0, y0, z0] = low;
        let [x1, y1, z1] = high;
        let mut side = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
            scene.add_shape(&[a, b, c, a, c, d].map(Vec3::from), "stone");
        };
        side([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]);
        side([x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]);
        for (a, b) in
            [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])]
        {
            side([a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]);
        }
    }

    fn floor() -> Scene {
        let mut scene = Scene::default();
        block(&mut scene, [-50.0, -50.0, -1.0], [50.0, 50.0, 0.0]);
        scene
    }

    const STEP: f64 = 1.0 / 60.0;

    /// Somebody who goes as people of a mission do: what holds him up makes him slower.
    fn runs(scene: &Scene, walker: &Walker, from: DVec3, way: DVec2, seconds: f64) -> Vec<Walk> {
        let (full, gains) = (way.length() as f32, walking::gains(10, 0, 0.0));
        let (mut foot, mut speed, mut all) = (from, 0.0f32, vec![]);
        for _ in 0..(seconds / STEP) as usize {
            speed = (speed + gains * STEP as f32).min(full);
            let pace = Pace {
                climbs: f64::from(walking::CLIMBS) * STEP,
                drops: f64::from(walking::steps_down(speed, STEP as f32)),
                gets_out: 10.0 * STEP,
                floats: false,
            };
            let step = way.normalize() * f64::from(speed) * STEP;
            let walk = scene.stride(foot, walker, step.extend(0.0), &pace);
            let went = (walk.foot - foot).truncate().length() as f32;
            speed = walking::held_up(Vec2::Y * speed, went, STEP as f32).y;
            foot = walk.foot;
            all.push(walk);
        }
        all
    }

    fn person() -> Walker {
        Walker::default()
    }

    /// Where somebody is after a while who wants to go to +X at so many metres a second.
    fn end(scene: &Scene, walker: &Walker, speed: f64, seconds: f64) -> Walk {
        *runs(scene, walker, DVec3::ZERO, DVec2::X * speed, seconds).last().unwrap()
    }

    /// A slope of so many degrees from X 2 on, three metres long on the map.
    fn slope(scene: &mut Scene, degrees: f32) {
        let top = 3.0 * degrees.to_radians().tan();
        let corners = [[2.0, -9.0, 0.0], [2.0, 9.0, 0.0], [5.0, 9.0, top], [5.0, -9.0, top]];
        let [a, b, c, d] = corners.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
    }

    #[test]
    fn on_level_ground_he_goes_all_of_his_way() {
        let scene = floor();
        let way = DVec3::new(0.05, 0.03, 0.0);
        let walk = scene.stride(DVec3::ZERO, &person(), way, &Pace::AT_ONCE);
        assert_eq!((walk.foot, walk.wall), (way, None));
        assert_eq!(walk.ground.unwrap().normal, DVec3::Z);
    }

    #[test]
    fn he_goes_up_what_his_body_does_not_touch_and_a_little_more() {
        // The lower end of his body is 0.75 - 0.3 metres above his feet. It slides over what is a little higher.
        for (high, passes) in [(0.44f32, true), (0.5, true), (0.6, false), (1.4, false)] {
            let mut scene = floor();
            block(&mut scene, [2.0, -2.0, 0.0], [9.0, 2.0, high]);
            let walk = end(&scene, &person(), 3.5, 1.5);
            assert_eq!(walk.foot.x > 2.5, passes, "a step of {high}: {walk:?}");
        }
        // It takes him a while: 4.5 metres a second.
        let mut scene = floor();
        block(&mut scene, [2.0, -2.0, 0.0], [9.0, 2.0, 0.3]);
        let all = runs(&scene, &person(), DVec3::ZERO, DVec2::X * 3.5, 1.5);
        assert!(all.iter().all(|walk| walk.wall.is_none() && walk.ground.is_some()));
        let first = all.iter().position(|walk| walk.foot.z > 0.0).unwrap();
        let heights: Vec<f64> = all[first..first + 5].iter().map(|walk| walk.foot.z).collect();
        for (own, wanted) in heights.iter().zip([0.075, 0.15, 0.225, 0.3, 0.3]) {
            assert!((own - wanted).abs() < 1e-6, "{heights:?}");
        }
    }

    #[test]
    fn he_follows_steps_down_and_falls_from_ledges() {
        let mut scene = floor();
        block(&mut scene, [-9.0, -1.0, 0.0], [1.0, 1.0, 1.2]);
        for i in 0..3 {
            let x = 1.0 + i as f32 * 0.4;
            block(&mut scene, [x, -1.0, 0.0], [x + 0.4, 1.0, 1.2 - 0.3 * (i + 1) as f32]);
        }
        let all = runs(&scene, &person(), DVec3::Z * 1.2, DVec2::X * 3.5, 1.2);
        assert!(all.iter().all(|walk| walk.ground.is_some()));
        assert_eq!(all.last().unwrap().foot.z, 0.0);
        // Ground 1.2 metres below is none for him. In the air he goes on, and lands on it.
        let side = DVec3::new(-5.0, 1.35, 1.2);
        let walk = scene.stride(side, &person(), DVec3::Y * 0.05, &Pace::AT_ONCE);
        assert_eq!((walk.ground, walk.foot), (None, side + DVec3::Y * 0.05));
        let falls = Pace { floats: true, ..Pace::AT_ONCE };
        let down = |by: f64| scene.stride(walk.foot, &person(), DVec3::new(0.0, 0.3, -by), &falls);
        assert!(down(0.5).ground.is_none() && (down(0.5).foot.z - 0.7).abs() < 1e-9);
        assert_eq!((down(1.3).ground.is_some(), down(1.3).foot.z), (true, 0.0));
    }

    #[test]
    fn a_slope_stops_him_once_it_touches_his_body() {
        // The line in his body begins 0.75 metres above his feet, and a slope is 0.75 x cos of its angle away from there. It has
        // to be 0.3 metres, which is so up to 66.4 degrees, and for a smaller one up to 64.2.
        for (size, degrees, climbs) in
            [(1.0, 45.0f32, true), (1.0, 64.0, true), (1.0, 69.0, false), (0.92, 67.0, false)]
        {
            let mut scene = floor();
            slope(&mut scene, degrees);
            let walk = end(&scene, &Walker::person(size), 2.0, 2.0);
            assert_eq!(walk.foot.z > 1.0, climbs, "{size}, {degrees} degrees: {walk:?}");
        }
    }

    #[test]
    fn a_door_has_to_be_as_wide_and_as_high_as_he_is() {
        // 2 x 0.3 metres, also for somebody who comes a little beside the middle.
        for (wide, passes) in [(0.61f32, true), (0.59, false)] {
            for beside in [0.0, 0.1, -0.15] {
                let mut scene = floor();
                block(&mut scene, [2.0, -9.0, 0.0], [6.0, -wide / 2.0, 3.0]);
                block(&mut scene, [2.0, wide / 2.0, 0.0], [6.0, 9.0, 3.0]);
                let from = DVec3::Y * beside;
                let all = runs(&scene, &person(), from, DVec2::X * 3.5, 3.0);
                let walk = all.last().unwrap();
                assert_eq!(walk.foot.x > 6.5, passes, "a gap of {wide} from {beside}: {walk:?}");
            }
        }
        // 1.45 x size + 0.3 metres.
        for (size, low, passes) in [(1.0, 1.76f32, true), (1.0, 1.74, false), (0.92, 1.64, true)] {
            let mut scene = floor();
            block(&mut scene, [2.0, -2.0, low], [3.0, 2.0, low + 1.0]);
            let walk = end(&scene, &Walker::person(size), 3.5, 2.0);
            assert_eq!(walk.foot.x > 3.5, passes, "a beam at {low}: {walk:?}");
        }
    }

    #[test]
    fn he_slides_along_walls_and_stays_in_a_corner() {
        let mut scene = floor();
        block(&mut scene, [2.0, -9.0, 0.0], [3.0, 9.0, 3.0]);
        block(&mut scene, [-9.0, 2.0, 0.0], [9.0, 3.0, 3.0]);
        let to = |x: f64, y: f64, seconds: f64| {
            *runs(&scene, &person(), DVec3::ZERO, DVec2::new(x, y), seconds).last().unwrap()
        };
        // 0.3 metres from the wall, whose part of his way is gone and not the other one.
        let along = to(2.5, 1.0, 1.2);
        assert!((along.foot.x - 1.7).abs() < 1e-3 && along.foot.y > 0.5, "{along:?}");
        let corner = to(2.0, 2.0, 3.0);
        assert!((corner.foot - DVec3::new(1.7, 1.7, 0.0)).length() < 1e-2, "{corner:?}");
    }

    #[test]
    fn something_that_was_put_where_he_is_moves_him_out() {
        let mut scene = floor();
        block(&mut scene, [0.1, -2.0, 0.0], [3.0, 2.0, 3.0]);
        let pace = Pace { gets_out: 10.0 * STEP, ..Pace::AT_ONCE };
        let walk = scene.stride(DVec3::ZERO, &person(), DVec3::ZERO, &pace);
        // Ten metres a second, until he is 0.3 metres away.
        assert!((walk.foot.x + 10.0 * STEP).abs() < 1e-6, "{walk:?}");
        let walk = scene.stride(walk.foot, &person(), DVec3::ZERO, &pace);
        assert!((walk.foot.x + 0.2).abs() < 1e-3, "{walk:?}");
    }

    #[test]
    fn he_does_not_fall_through_a_gap_or_get_stuck_at_a_seam() {
        let mut scene = Scene::default();
        for i in 0..40 {
            let x = i as f32 * 0.25;
            block(&mut scene, [x, -1.0, -0.1], [x + 0.2, 1.0, 0.0]);
        }
        scene.add_shape(
            &[[-50.0, -50.0, -0.1], [50.0, -50.0, -0.1], [0.0, 90.0, -0.1]].map(Vec3::from),
            "earth",
        );
        let all = runs(&scene, &person(), DVec3::X * 0.1, DVec2::X * 3.5, 1.5);
        assert!(all.iter().all(|walk| walk.wall.is_none() && walk.ground.is_some()));
        assert!(all.iter().all(|walk| walk.foot.z > -0.11), "{:?}", all.last());
    }

    #[test]
    fn two_edges_hold_up_whoever_does_not_fit_between_them_and_one_does_not() {
        let mut scene = Scene::default();
        block(&mut scene, [-3.0, -3.0, 0.0], [-0.2, 3.0, 1.0]);
        let falls = |scene: &Scene| scene.walk(DVec3::Z * 1.5, &Walker::default(), DVec3::Z * -3.0);
        let walk = falls(&scene);
        assert!(walk.ground.is_none() && walk.foot.z < 0.0 && walk.foot.x > 0.0, "{walk:?}");
        // Both are 0.2 metres from his middle. The line in his body is 0.3 metres from them then, which is 0.224 above them,
        // and it begins 0.75 metres above his feet.
        block(&mut scene, [0.2, -3.0, 0.0], [3.0, 3.0, 1.0]);
        let walk = falls(&scene);
        let high = 1.0 + (0.09f64 - 0.04).sqrt() - 0.75;
        assert!(walk.ground.is_some() && (walk.foot.z - high).abs() < 1e-3, "{walk:?} {high}");
    }

    #[test]
    fn nobody_falls_into_the_crack_between_two_things() {
        let mut scene = Scene::default();
        block(&mut scene, [-9.0, -9.0, 0.0], [0.0, 9.0, 1.0]);
        block(&mut scene, [0.001, -9.0, 0.0], [9.0, 9.0, 1.1]);
        // His middle is right over it, and there is nothing below.
        let to = DVec3::new(0.0005, 0.0, 1.0);
        let walk = scene.walk(to - DVec3::X * 0.1, &Walker::default(), DVec3::X * 0.1);
        assert!((walk.foot - to.with_z(1.1)).length() < 1e-6, "{}", walk.foot);
        assert!(walk.ground.is_some());
    }

    #[test]
    fn a_horse_is_long_and_gets_up_nothing_that_is_steeper_than_forty_degrees() {
        let horse = Walker::horse(1.0, DVec2::X);
        let end = |scene: &Scene, walker: &Walker| {
            *runs(scene, walker, DVec3::ZERO, DVec2::X * 3.0, 2.5).last().unwrap()
        };
        // Its breast is 0.67 metres ahead, and 0.4 metres around that are its body.
        let mut scene = floor();
        block(&mut scene, [3.0, -2.0, 0.0], [4.0, 2.0, 3.0]);
        let walk = end(&scene, &horse);
        assert!((3.0 - walk.foot.x - 1.07).abs() < 1e-3, "{walk:?}");
        for (degrees, climbs) in [(35.0f32, true), (48.0, false)] {
            let mut scene = floor();
            slope(&mut scene, degrees);
            let walk = end(&scene, &horse);
            assert_eq!(walk.foot.z > 1.0, climbs, "{degrees} degrees: {walk:?}");
        }
        for (wide, passes) in [(0.81f32, true), (0.79, false)] {
            let mut scene = floor();
            block(&mut scene, [3.0, -9.0, 0.0], [4.0, -wide / 2.0, 3.0]);
            block(&mut scene, [3.0, wide / 2.0, 0.0], [4.0, 9.0, 3.0]);
            assert_eq!(end(&scene, &horse).foot.x > 4.5, passes, "a gap of {wide}");
        }
    }

    /// Hills of triangles, each of which rises by up to so much for each metre, as far as it is known.
    fn hills(high: f32, seed: u32) -> Scene {
        let height = |x: i32, y: i32| {
            let mixed = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) as u32;
            let mixed = mixed.wrapping_add(seed).wrapping_mul(2_654_435_761);
            (mixed >> 16) as f32 / 65_536.0 * high
        };
        let corner = |x: i32, y: i32| Vec3::new(x as f32, y as f32, height(x, y));
        let cells = (-9..9).flat_map(|x| (-9..9).map(move |y| (x, y)));
        let corners: Vec<Vec3> = cells
            .flat_map(|(x, y)| {
                let [a, b] = [corner(x, y), corner(x + 1, y)];
                let [c, d] = [corner(x + 1, y + 1), corner(x, y + 1)];
                [a, b, c, a, c, d]
            })
            .collect();
        let mut scene = Scene::default();
        let earth = scene.material_id("earth");
        let count = corners.len() / 3;
        let parts = vec![super::super::GROUND_PART; count];
        scene.add_parted_shape(&corners, &vec![earth; count], &parts);
        scene
    }

    #[test]
    fn whoever_strolls_gets_where_he_would_have_got_with_all_questions_asked() {
        let (mut strolled, mut asked) = ([0; 2], [0; 2]);
        for seed in 0..40 {
            let scene = hills(0.1 + seed as f32 * 0.04, seed);
            let mut foot = DVec3::new(0.3, -0.2, 0.0);
            foot.z = scene.ground(foot + DVec3::Z * 9.0, 20.0).unwrap().height;
            for step in 0..400 {
                let turn = f64::from(seed) + f64::from(step) * 0.05;
                let way = DVec3::new(turn.cos(), turn.sin(), 0.0);
                let walkers = [person(), Walker::horse(0.9, way.truncate())];
                let which = usize::from(step % 2 == 1);
                let walker = &walkers[which];
                let way = way * f64::from(step % 7) * 0.02;
                let pace = Pace { climbs: 0.075, drops: 0.6, gets_out: 0.2, floats: false };
                let near = Near::new(&scene, foot - 3.0, foot + 3.0);
                let whole = walker.go(&near, foot, way, &pace);
                // Each box is as large as what one walk needs.
                let walk = scene.stride(foot, walker, way, &pace);
                assert_eq!(walk, whole, "hills {seed}, step {step}");
                let wide =
                    if which == 1 { DVec3::new(1.4, 1.4, 2.5) } else { DVec3::new(0.6, 0.6, 2.5) };
                let near = Near::new(&scene, foot - wide, foot + wide);
                match walker.stroll(&near, foot, way, &pace) {
                    Some(walk) => {
                        assert_eq!(walk, whole, "hills {seed}, step {step}");
                        strolled[which] += 1;
                    }
                    None => asked[which] += 1,
                }
                foot = whole.foot;
            }
        }
        let enough = strolled.iter().all(|n| *n > 2000) && asked.iter().all(|n| *n > 200);
        assert!(enough, "{strolled:?} strolled, {asked:?} did not");
    }
}
