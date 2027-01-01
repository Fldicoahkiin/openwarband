//! How something on two feet gets about: along walls, up steps, down slopes and off ledges.

use super::{Ground, Hit, Scene, near::Near};
use glam::DVec3;

/// What walks. Its body is a capsule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// How far from its middle a wall stops it that it walks into. At its sides it is narrower, see
    /// [`Walker::side`].
    pub radius: f64,
    pub height: f64,
    /// Metres that a step may rise.
    pub step: f64,
    /// Radians beyond which a slope is a wall.
    pub steepest: f64,
}

/// Like the people of the original, see `docs/measurements.md`. Each number lies in the middle between
/// what lets them pass and what stops them.
impl Default for Walker {
    fn default() -> Self {
        Self { radius: 0.355, height: 1.635, step: 0.565, steepest: 62.5f64.to_radians() }
    }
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

/// Ground that rises by less than this for each metre is gentle: an angle of about 35 degrees.
const GENTLE: f64 = 0.7;

/// Ground below a foot, and whether it is right under its middle. Otherwise it is a ledge at its side,
/// or what lies around a gap.
type Below = (Ground, bool);

/// Half as wide as the narrowest gap between two walls that people of the original pass, for each metre
/// that a wall ahead stops them from.
const SIDE: f64 = 0.3025 / 0.355;

impl Walker {
    /// Half the width of the body.
    pub fn side(&self) -> f64 {
        self.radius * SIDE
    }

    /// The part of the body that nothing may get into. What is lower than a step is no obstacle.
    fn sweep(&self, scene: &Near, foot: DVec3, way: DVec3) -> Option<Hit> {
        let height = (self.height - self.step).max(self.side() * 2.0);
        scene.sweep(foot + DVec3::Z * self.step, self.side(), height, way)
    }

    /// The same for a level way. What it walks into stops it a little earlier than what is beside it.
    fn ahead(&self, scene: &Near, foot: DVec3, way: DVec3) -> Option<Hit> {
        let (length, more) = (way.length(), self.radius - self.side());
        let hit = self.sweep(scene, foot, way * ((length + more) / length))?;
        let share = (hit.share * (length + more) - more).max(0.0) / length;
        (share < 1.0).then_some(Hit { share, ..hit })
    }

    /// The ground at most `down` below a foot, or up to a step above it.
    fn below(&self, scene: &Near, foot: DVec3, down: f64) -> Option<Below> {
        let from = foot + DVec3::Z * self.step;
        // A ball instead of a point, which would fall through the gap between two planks.
        let radius = self.radius * 0.6;
        // At a ledge the middle of the ball hangs lower than what holds it.
        let reach = self.step + down + radius;
        let hit = scene.sweep(from, radius, radius * 2.0, DVec3::Z * -reach)?;
        let ball = from.z - reach * hit.share;
        let near = |height: f64| height >= foot.z - down - 1e-9;
        let middle = scene.ground(from, self.step + down).filter(|ground| near(ground.height));
        // On a slope the ball rests this much higher than the ground under its middle.
        let higher = |ground: &Ground| radius * (1.0 / ground.normal.z.max(0.05) - 1.0) + 0.05;
        if let Some(ground) = middle.filter(|ground| ball - ground.height <= higher(ground)) {
            return Some((ground, true));
        }
        // It is held at its side. That is a ledge if it is no higher than a step, and if somebody can
        // stand on what lies behind the point.
        let behind = hit.point - hit.normal.with_z(0.0).normalize_or_zero() * 0.01;
        let top = scene.ground(behind + DVec3::Z * 0.05, 0.1);
        let normal = top.map_or(DVec3::Z, |top| top.normal);
        let fits = near(hit.point.z)
            && hit.point.z <= foot.z + self.step
            && normal.z >= self.steepest.cos();
        if fits {
            let material = top.map_or(hit.material, |top| top.material);
            return Some((Ground { height: hit.point.z, normal, material }, false));
        }
        middle.map(|ground| (ground, true))
    }

    /// Whether there is ground right under a foot.
    fn stands(&self, scene: &Near, foot: DVec3) -> bool {
        // Mostly it is under its middle, which is found out sooner than all of [`Walker::below`].
        let middle = scene.ground(foot + DVec3::Z * self.step, self.step + TOUCHING);
        middle.is_some_and(|ground| ground.height >= foot.z - TOUCHING)
            || self.below(scene, foot, TOUCHING).is_some()
    }

    /// The last place on the way from a foot where its head still has room when it has come up to the
    /// ground there. Something hangs too low above `to`.
    fn under(&self, scene: &Near, foot: DVec3, to: DVec3) -> DVec3 {
        /// Halves of the way, down to a few millimetres.
        const HALVES: usize = 6;
        let (mut free, mut last, mut low) = (foot, 0.0, 1.0);
        for _ in 0..HALVES {
            let share = (last + low) * 0.5;
            let at = foot + (to - foot) * share;
            let ground = self.below(scene, at, self.step).filter(|(ground, _)| {
                let rise = (ground.height - foot.z).max(0.0);
                ground.normal.z >= self.steepest.cos()
                    && self.sweep(scene, at, DVec3::Z * rise).is_none()
            });
            match ground {
                Some((ground, _)) => (free, last) = (at.with_z(ground.height), share),
                None => low = share,
            }
        }
        free
    }

    /// The same as [`Walker::go`] for one who stands on gentle ground with nothing else around. Then only the
    /// height of the ground under his middle matters. Nothing for everybody else.
    fn stroll(&self, scene: &Near, foot: DVec3, way: DVec3) -> Option<Walk> {
        // By how much a ball that lies on such ground is higher than the ground under its middle, for each metre of
        // its radius.
        let higher = (1.0 + GENTLE * GENTLE).sqrt() - 1.0;
        let length = way.truncate().length();
        let ahead = length + self.radius - self.side();
        // The body, which begins a step above the foot, does not get to the ground, and the ball of
        // `Walker::below` finds what is under its middle.
        let is_clear = ahead * GENTLE + self.side() * higher + 2.0 * TOUCHING < self.step
            && self.radius * 0.6 * higher < 0.049
            && self.steepest.cos() * (1.0 + GENTLE * GENTLE).sqrt() < 1.0;
        if !is_clear || way.z > 0.0 || !scene.is_bare(GENTLE) {
            return None;
        }
        let up = DVec3::Z * self.step;
        let stands = scene.ground(foot + up, self.step + TOUCHING)?;
        if (stands.height - foot.z).abs() > TOUCHING {
            return None;
        }
        let to = if length * length < 1e-12 { foot } else { foot + way.with_z(0.0) };
        let ground = scene.ground(to + up, self.step * 2.0)?;
        Some(Walk { foot: to.with_z(ground.height), ground: Some(ground), wall: None })
    }

    /// Moves it, whatever is in the way.
    fn go(&self, scene: &Near, foot: DVec3, way: DVec3) -> Walk {
        let mut foot = foot;
        // Something may have been put where it is.
        if let Some(out) = self.sweep(scene, foot, DVec3::ZERO).and_then(|hit| hit.out) {
            foot += out.with_z(0.0);
        }
        let stands = way.z <= 0.0 && self.stands(scene, foot);
        if way.z > 0.0 {
            let head = scene.sweep(foot, self.side(), self.height, DVec3::Z * way.z);
            foot.z += way.z * head.map_or(1.0, |hit| hit.share);
        }
        let (mut foot, wall) = self.slide(scene, foot, way.with_z(0.0), stands);
        if way.z > 0.0 {
            return Walk { foot, ground: None, wall };
        }
        let down = if stands { self.step } else { -way.z };
        let ground = self.below(scene, foot, down).map(|(ground, _)| ground);
        foot.z = ground.map_or(foot.z + way.z, |ground| ground.height);
        Walk { foot, ground, wall }
    }

    /// Goes as far as it can, then on along the wall that is in the way. One that stands follows the
    /// ground.
    fn slide(&self, scene: &Near, foot: DVec3, way: DVec3, stands: bool) -> (DVec3, Option<Hit>) {
        let (mut foot, mut rest, mut wall) = (foot, way, None);
        let mut before = None;
        for _ in 0..MOST_WALLS {
            if rest.length_squared() < 1e-12 {
                break;
            }
            let mut hit = self.ahead(scene, foot, rest);
            let mut next = foot + rest * hit.map_or(1.0, |hit| hit.share);
            if stands && let Some((ground, middle)) = self.below(scene, next, self.step) {
                let rise = ground.height - foot.z;
                let uphill = middle && rise > 1e-6 && rest.dot(ground.normal) < 0.0;
                let steep = uphill && ground.normal.z < self.steepest.cos();
                let above =
                    (rise > 0.0).then(|| self.sweep(scene, next, DVec3::Z * rise)).flatten();
                if steep || above.is_some() {
                    // Nobody can climb this, or there is no room above it.
                    let point = next.with_z(ground.height);
                    let (normal, material) = (ground.normal, ground.material);
                    let slope = Hit {
                        share: 0.0,
                        point,
                        normal,
                        material,
                        part: super::NO_PART,
                        out: None,
                        back: false,
                    };
                    hit = Some(above.filter(|_| !steep).unwrap_or(slope));
                    next = if steep { foot } else { self.under(scene, foot, next) };
                } else {
                    next.z = ground.height;
                }
            }
            rest -= (next - foot).with_z(0.0);
            foot = next;
            let Some(hit) = hit else { break };
            wall = Some(hit);
            let along = hit.normal.with_z(0.0).normalize_or_zero();
            rest -= along * rest.dot(along).min(0.0);
            // Where two walls meet, sliding along one of them may lead back into the other.
            if along == DVec3::ZERO || before.is_some_and(|before| rest.dot(before) < -1e-9) {
                break;
            }
            before = Some(along);
        }
        (foot, wall)
    }
}

impl Scene {
    /// Moves something that walks. While it stands and is not sent upwards, it follows the ground up
    /// and down steps; what is too steep it goes around. In the air, `way.z` is how far it rises or
    /// falls, until there is ground.
    pub fn walk(&self, foot: DVec3, walker: &Walker, way: DVec3) -> Walk {
        // As far as it gets, with a step down and one up.
        let wide = DVec3::splat(walker.radius + way.truncate().length() + 0.05);
        let low = foot - wide.with_z(walker.step * 2.0 + walker.radius - way.z.min(0.0));
        let high = foot + wide.with_z(walker.step + walker.height + way.z.max(0.0) + 0.05);
        let near = Near::new(self, low, high);
        walker.stroll(&near, foot, way).unwrap_or_else(|| walker.go(&near, foot, way))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// The top of a box and its four sides.
    fn block(scene: &mut Scene, low: [f32; 3], high: [f32; 3]) {
        let [x0, y0, z0] = low;
        let [x1, y1, z1] = high;
        let mut side = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
            scene.add_shape(&[a, b, c, a, c, d].map(Vec3::from), "stone");
        };
        side([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]);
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
        scene.add_parted_shape(
            &corners,
            &vec![earth; count],
            &vec![super::super::GROUND_PART; count],
        );
        scene
    }

    #[test]
    fn whoever_strolls_gets_where_he_would_have_got_with_all_questions_asked() {
        let (mut strolled, mut asked) = (0, 0);
        for seed in 0..40 {
            let scene = hills(0.2 + seed as f32 * 0.02, seed);
            let walker = Walker::default();
            let mut foot = DVec3::new(0.3, -0.2, 0.0);
            foot.z = scene.ground(foot + DVec3::Z * 9.0, 20.0).unwrap().height;
            for step in 0..400 {
                let turn = f64::from(seed) + f64::from(step) * 0.05;
                let fast = f64::from(step % 7) * 0.03;
                let way = DVec3::new(turn.cos() * fast, turn.sin() * fast, -0.15);
                let near = Near::new(&scene, foot - 3.0, foot + 3.0);
                let whole = walker.go(&near, foot, way);
                // Each box is as large as what one walk needs.
                let walk = scene.walk(foot, &walker, way);
                assert_eq!(walk, whole, "hills {seed}, step {step}");
                let wide = DVec3::new(0.6, 0.6, 2.5);
                let near = Near::new(&scene, foot - wide, foot + wide);
                match walker.stroll(&near, foot, way) {
                    Some(walk) => {
                        assert_eq!(walk, whole, "hills {seed}, step {step}");
                        strolled += 1;
                    }
                    None => asked += 1,
                }
                foot = whole.foot;
            }
        }
        assert!(strolled > 3000 && asked > 300, "{strolled} strolled, {asked} did not");
    }

    /// Walks towards +X at five metres a second.
    fn go(scene: &Scene, from: DVec3, seconds: f64) -> Walk {
        let mut walk = Walk { foot: from, ground: None, wall: None };
        for _ in 0..(seconds * 60.0) as u32 {
            walk = scene.walk(walk.foot, &Walker::default(), DVec3::X * (5.0 / 60.0));
        }
        walk
    }

    #[test]
    fn it_climbs_stairs_and_stops_at_what_is_higher_than_a_step() {
        let mut scene = floor();
        for i in 0..10 {
            let x = 2.0 + i as f32 * 0.3;
            block(&mut scene, [x, -1.0, 0.0], [x + 0.3, 1.0, 0.2 * (i + 1) as f32]);
        }
        block(&mut scene, [5.0, -1.0, 0.0], [9.0, 1.0, 2.0]);
        block(&mut scene, [9.0, -1.0, 0.0], [12.0, 1.0, 2.65]);
        let walk = go(&scene, DVec3::ZERO, 6.0);
        // The lower end of the body is round, so it comes a little over the edge of what stops it.
        let near = (8.69..8.85).contains(&walk.foot.x);
        assert!(near && (walk.foot.z - 2.0).abs() < 1e-6, "{walk:?}");
        assert!(walk.wall.unwrap().normal.x < -0.5);
    }

    /// What was measured in the original, see `docs/measurements.md`.
    #[test]
    fn it_passes_and_stops_where_the_people_of_the_original_do() {
        for (high, passes) in [(0.56f32, true), (0.57, false)] {
            let mut scene = floor();
            block(&mut scene, [2.0, -2.0, 0.0], [9.0, 2.0, high]);
            assert_eq!(go(&scene, DVec3::ZERO, 1.0).foot.x > 3.0, passes, "a step of {high}");
        }
        for (low, passes) in [(1.64f32, true), (1.63, false)] {
            let mut scene = floor();
            block(&mut scene, [2.0, -2.0, low], [3.0, 2.0, low + 1.0]);
            assert_eq!(go(&scene, DVec3::ZERO, 1.0).foot.x > 3.0, passes, "a beam at {low}");
        }
        for (wide, passes) in [(0.615f32, true), (0.595, false)] {
            // Somebody who comes a little beside the middle finds the way in as well.
            for beside in [0.0, 0.1, -0.15] {
                let mut scene = floor();
                block(&mut scene, [2.0, -9.0, 0.0], [6.0, -wide / 2.0, 3.0]);
                block(&mut scene, [2.0, wide / 2.0, 0.0], [6.0, 9.0, 3.0]);
                let walk = go(&scene, DVec3::Y * beside, 1.5);
                assert_eq!(walk.foot.x > 6.5, passes, "a gap of {wide} from {beside}: {walk:?}");
            }
        }
        let mut scene = floor();
        block(&mut scene, [2.0, -2.0, 0.0], [3.0, 2.0, 3.0]);
        let walk = go(&scene, DVec3::ZERO, 1.0);
        assert!((2.0 - walk.foot.x - 0.355).abs() < 1e-3, "{walk:?}");
        // Whoever stands there and turns goes along the wall, and does not come nearer.
        let along = scene.walk(walk.foot, &Walker::default(), DVec3::new(0.05, 0.05, 0.0));
        assert!((along.foot - walk.foot - DVec3::Y * 0.05).length() < 0.02, "{along:?}");
    }

    #[test]
    fn a_shorter_one_gets_as_far_as_a_taller_one_under_something_that_hangs_down() {
        let mut scene = floor();
        let slope = [[2.0, -9.0, 0.0], [2.0, 9.0, 0.0], [5.0, 9.0, 3.0], [5.0, -9.0, 3.0]];
        let [a, b, c, d] = slope.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
        block(&mut scene, [2.5, -5.0, 1.5], [2.6, 5.0, 1.6]);
        let gone = |height: f64| {
            let walker = Walker { radius: 0.3, height, step: 0.45, ..Walker::default() };
            scene.walk(DVec3::X * 2.0, &walker, DVec3::X * 0.4).foot.x
        };
        assert!(gone(1.8) > 2.15 && gone(1.65) > gone(1.8) - 0.01, "{} {}", gone(1.65), gone(1.8));
    }

    #[test]
    fn it_follows_slopes_up_to_the_steepest_and_goes_around_others() {
        for (degrees, climbs) in [(30f32, true), (60.0, true), (65.0, false), (80.0, false)] {
            let mut scene = floor();
            let top = 3.0 * degrees.to_radians().tan();
            let corners = [[2.0, -9.0, 0.0], [2.0, 9.0, 0.0], [5.0, 9.0, top], [5.0, -9.0, top]];
            let [a, b, c, d] = corners.map(Vec3::from);
            scene.add_shape(&[a, b, c, a, c, d], "stone");
            let walk = go(&scene, DVec3::ZERO, 0.9);
            assert_eq!(walk.foot.z > 1.0, climbs, "{degrees} degrees: {walk:?}");
        }
    }

    #[test]
    fn it_goes_down_steps_without_leaving_them_and_falls_from_ledges() {
        let mut scene = floor();
        block(&mut scene, [-9.0, -1.0, 0.0], [1.0, 1.0, 1.2]);
        for i in 0..4 {
            let x = 1.0 + i as f32 * 0.3;
            block(&mut scene, [x, -1.0, 0.0], [x + 0.3, 1.0, 1.2 - 0.3 * (i + 1) as f32]);
        }
        let mut foot = DVec3::new(0.0, 0.0, 1.2);
        for _ in 0..60 {
            let walk = scene.walk(foot, &Walker::default(), DVec3::X * (5.0 / 60.0));
            assert!(walk.ground.is_some(), "{walk:?}");
            foot = walk.foot;
        }
        assert_eq!(foot.z, 0.0);
        // Off the side it is in the air, and lands where the floor is.
        let side = DVec3::new(-5.0, 1.5, 1.2);
        let walk = scene.walk(side, &Walker::default(), DVec3::new(0.0, 0.1, -0.1));
        assert!(walk.ground.is_none() && (walk.foot.z - 1.1).abs() < 1e-9, "{walk:?}");
        let walk = scene.walk(walk.foot, &Walker::default(), DVec3::Z * -3.0);
        assert_eq!((walk.ground.is_some(), walk.foot.z), (true, 0.0));
    }

    #[test]
    fn it_does_not_fall_through_a_gap_or_get_stuck_at_a_seam() {
        let mut scene = Scene::default();
        for i in 0..40 {
            let x = i as f32 * 0.25;
            block(&mut scene, [x, -1.0, -0.1], [x + 0.2, 1.0, 0.0]);
        }
        let walk = go(&scene, DVec3::new(0.1, 0.0, 0.0), 1.5);
        assert!((walk.foot - DVec3::new(7.6, 0.0, 0.0)).abs().max_element() < 1e-2, "{walk:?}");
        assert_eq!(walk.wall, None);
    }

    #[test]
    fn it_slides_along_walls_and_stays_in_corners() {
        let mut scene = floor();
        // A wall at 45 degrees, then one straight across.
        let wall = [[2.0, -9.0, 0.0], [13.0, 2.0, 0.0], [13.0, 2.0, 3.0], [2.0, -9.0, 3.0]];
        let [a, b, c, d] = wall.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
        block(&mut scene, [6.0, -9.0, 0.0], [7.0, 9.0, 3.0]);
        let walk = go(&scene, DVec3::new(0.0, -7.0, 0.0), 4.0);
        // It has followed the slanted wall to where it meets the other one, which it comes to neither
        // straight ahead nor with its side.
        assert!((5.645..5.6975).contains(&walk.foot.x), "{walk:?}");
        let rest = go(&scene, walk.foot, 1.0);
        assert!(rest.foot.distance(walk.foot) < 1e-3, "{rest:?}");
    }

    #[test]
    fn a_bump_before_a_steep_way_down_is_no_wall() {
        let mut scene = floor();
        block(&mut scene, [-9.0, -9.0, 0.0], [1.0, 9.0, 3.0]);
        // From three millimetres above the edge down to the floor, at 70 degrees.
        let corners =
            [[1.0, -9.0, 3.003], [2.093, -9.0, 0.0], [2.093, 9.0, 0.0], [1.0, 9.0, 3.003]];
        let [a, b, c, d] = corners.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
        let walk = go(&scene, DVec3::new(0.0, 0.0, 3.0), 1.0);
        assert!(walk.foot.x > 1.3 && walk.foot.z < 3.0, "{walk:?}");
    }

    #[test]
    fn it_does_not_go_where_its_head_has_no_room() {
        let mut scene = floor();
        // A ramp under a ceiling of 2.2 metres.
        let corners = [[2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [6.0, 2.0, 2.0], [6.0, -2.0, 2.0]];
        let [a, b, c, d] = corners.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
        let roof = [[-9.0, -9.0, 2.2], [9.0, -9.0, 2.2], [9.0, 9.0, 2.2], [-9.0, 9.0, 2.2]];
        let [a, b, c, d] = roof.map(Vec3::from);
        scene.add_shape(&[a, b, c, a, c, d], "stone");
        let walk = go(&scene, DVec3::ZERO, 3.0);
        assert!((walk.foot.z - 0.55).abs() < 0.05, "{walk:?}");
    }

    #[test]
    fn a_jump_rises_under_a_roof_and_leaves_the_ground() {
        let mut scene = floor();
        let walk = scene.walk(DVec3::ZERO, &Walker::default(), DVec3::Z * 0.1);
        assert_eq!((walk.ground, walk.foot.z), (None, 0.1));
        block(&mut scene, [-1.0, -1.0, 2.0], [1.0, 1.0, 2.1]);
        let roof = [[-1.0, -1.0, 2.0], [1.0, -1.0, 2.0], [1.0, 1.0, 2.0]].map(Vec3::from);
        scene.add_shape(&roof, "stone");
        let walk = scene.walk(DVec3::ZERO, &Walker::default(), DVec3::Z * 0.5);
        assert!((walk.foot.z - 0.365).abs() < 1e-3, "{walk:?}");
    }
}
