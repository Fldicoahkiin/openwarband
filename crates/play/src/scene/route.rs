//! Finding a way on foot. Nothing is prepared beforehand: the search tries out steps with
//! [`Scene::walk`], so a way that it finds can be walked.

use super::{MaterialId, Scene, Walk, Walker};
use glam::DVec3;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

/// Metres between the places that are tried.
const CELL: f64 = 0.3;
/// Longest piece of one try. A thin wall is met at any speed, but a gap in the floor is not.
const PIECE: f64 = 0.15;

/// Points to go to one after the other, each in a straight line.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub points: Vec<DVec3>,
    pub length: f64,
}

/// Why there is no way.
#[derive(Clone, Debug, PartialEq)]
pub struct NoRoute {
    /// The place that is closest to the goal and can be reached, and the way there.
    pub nearest: DVec3,
    pub points: Vec<DVec3>,
    /// What was in the way there on the side of the goal.
    pub walls: Vec<MaterialId>,
    /// The search has ended before everything was tried.
    pub given_up: bool,
}

type Key = (i32, i32, i32);

struct Node {
    foot: DVec3,
    from: Option<Key>,
    cost: f64,
    done: bool,
}

/// Costs in the order of whole numbers, so that every search goes the same way.
fn whole(cost: f64) -> u64 {
    (cost * 1e6) as u64
}

impl Scene {
    /// Walks straight to a place on the map. `None` if it does not get there.
    fn straight(&self, foot: DVec3, walker: &Walker, to: DVec3) -> Option<DVec3> {
        let mut foot = foot;
        loop {
            let rest = (to - foot).with_z(0.0);
            let far = rest.length();
            if far < 1e-3 {
                return Some(foot);
            }
            let Walk { foot: next, ground, .. } =
                self.walk(foot, walker, rest * (PIECE / far).min(1.0));
            let gone = far - (to - next).with_z(0.0).length();
            // Along a wall is not straight ahead.
            if ground.is_none() || gone < far.min(PIECE) * 0.95 {
                return None;
            }
            foot = next;
        }
    }

    /// Whether a place is a small island, such as a roof or the inside of a closed house, and
    /// somebody at `from` is not on it. This takes a moment, however large the scene is.
    ///
    /// Whoever cannot get out of a place cannot get into it.
    pub fn is_cut_off(&self, from: DVec3, place: DVec3, walker: &Walker, near: f64) -> bool {
        let mut inside = Search::new(place, DVec3::splat(f64::INFINITY));
        matches!(inside.run(self, walker, near, ISLAND), End::Everywhere)
            && !inside.nodes.contains_key(&key(from))
    }

    /// Looks for the way between two places on the ground, which ends within `near` metres of `to`.
    /// It tries `most` places at most; a village has some 200,000.
    pub fn route(
        &self,
        from: DVec3,
        to: DVec3,
        walker: &Walker,
        near: f64,
        most: usize,
    ) -> Result<Route, NoRoute> {
        // From outside, a closed house is found out only after everything else has been tried.
        let closed = self.is_cut_off(from, to, walker, near);
        let mut search = Search::new(from, to);
        match search.run(self, walker, near, if closed { ISLAND * 4 } else { most }) {
            End::There(at) => {
                let points = self.shorten(&search.chain(at), walker);
                let length = points.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
                Ok(Route { points, length })
            }
            end => {
                let foot = search.nodes[&search.nearest].foot;
                let mut walls = vec![];
                for turn in [0.0, 0.5, -0.5, 1.0, -1.0] {
                    let way = (to - foot).with_z(0.0).normalize_or_zero();
                    let way = glam::DQuat::from_rotation_z(turn) * way * CELL;
                    let wall = self.walk(foot, walker, way).wall.map(|hit| hit.material);
                    walls.extend(wall.filter(|wall| !walls.contains(wall)));
                }
                let points = self.shorten(&search.chain(search.nearest), walker);
                let given_up = matches!(end, End::Tired) && !closed;
                Err(NoRoute { nearest: foot, points, walls, given_up })
            }
        }
    }

    /// Leaves out points between two that a straight walk connects.
    fn shorten(&self, points: &[DVec3], walker: &Walker) -> Vec<DVec3> {
        let mut out = vec![points[0]];
        let mut at = 0;
        while at + 1 < points.len() {
            let arrives = |to: usize| {
                let end = self.straight(points[at], walker, points[to]);
                end.is_some_and(|end| (end.z - points[to].z).abs() < 0.1)
            };
            // Twice as far each time, then back to the last one that works.
            let (mut good, mut step) = (at + 1, 2);
            while at + step < points.len() && arrives(at + step) {
                good = at + step;
                step *= 2;
            }
            let end = (at + step).min(points.len());
            good = (good + 1..end).rev().find(|&to| arrives(to)).unwrap_or(good);
            out.push(points[good]);
            at = good;
        }
        out
    }
}

/// Places that are tried from the goal outwards.
const ISLAND: usize = 3000;

fn key(foot: DVec3) -> Key {
    let [x, y] = [foot.x, foot.y].map(|v| (v / CELL).round() as i32);
    // Two floors above each other are different places.
    (x, y, foot.z.round() as i32)
}

/// How a search has ended.
enum End {
    There(Key),
    /// Everything that can be reached has been tried.
    Everywhere,
    Tired,
}

struct Search {
    to: DVec3,
    nodes: HashMap<Key, Node>,
    open: BinaryHeap<Reverse<(u64, Key)>>,
    nearest: Key,
}

impl Search {
    /// A goal at infinity is one that is never reached.
    fn new(from: DVec3, to: DVec3) -> Self {
        let start = key(from);
        let node = Node { foot: from, from: None, cost: 0.0, done: false };
        let open = BinaryHeap::from([Reverse((0, start))]);
        Self { to, nodes: HashMap::from([(start, node)]), open, nearest: start }
    }

    fn far(&self, foot: DVec3) -> f64 {
        if self.to.is_finite() { foot.distance(self.to) } else { 0.0 }
    }

    /// The best places first, by A*.
    fn run(&mut self, scene: &Scene, walker: &Walker, near: f64, most: usize) -> End {
        for _ in 0..most {
            let at = loop {
                let Some(Reverse((_, at))) = self.open.pop() else { return End::Everywhere };
                let node = self.nodes.get_mut(&at).expect("it was put there with its node");
                if !std::mem::replace(&mut node.done, true) {
                    break at;
                }
            };
            let (foot, cost) = (self.nodes[&at].foot, self.nodes[&at].cost);
            if self.to.is_finite() && self.far(foot) <= near {
                return End::There(at);
            }
            if self.far(foot) < self.far(self.nodes[&self.nearest].foot) {
                self.nearest = at;
            }
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let middle = [at.0 + dx, at.1 + dy].map(|v| f64::from(v) * CELL);
                let goal = DVec3::new(middle[0], middle[1], foot.z);
                let Some(foot) = scene.straight(foot, walker, goal) else { continue };
                let (next, cost) = (key(foot), cost + f64::from(dx * dx + dy * dy).sqrt() * CELL);
                if self.nodes.get(&next).is_none_or(|known| !known.done && cost < known.cost) {
                    self.nodes.insert(next, Node { foot, from: Some(at), cost, done: false });
                    self.open.push(Reverse((whole(cost + self.far(foot)), next)));
                }
            }
        }
        End::Tired
    }

    fn chain(&self, end: Key) -> Vec<DVec3> {
        let mut points = vec![];
        let mut at = Some(end);
        while let Some(key) = at {
            points.push(self.nodes[&key].foot);
            at = self.nodes[&key].from;
        }
        points.reverse();
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn wall(scene: &mut Scene, from: [f32; 2], to: [f32; 2], name: &str) {
        let at = |p: [f32; 2], z: f32| Vec3::new(p[0], p[1], z);
        let [a, b, c, d] = [at(from, 0.0), at(to, 0.0), at(to, 3.0), at(from, 3.0)];
        scene.add_shape(&[a, b, c, a, c, d], name);
    }

    /// A floor with a wall across, and a door in it that is 90 cm wide.
    fn room(door: bool) -> Scene {
        let mut scene = Scene::default();
        let floor = [[-9.0, -9.0], [9.0, -9.0], [9.0, 9.0], [-9.0, -9.0], [9.0, 9.0], [-9.0, 9.0]];
        scene.add_shape(&floor.map(|[x, y]| Vec3::new(x, y, 0.0)), "floor");
        let edge = if door { 6.0 } else { 9.0 };
        wall(&mut scene, [0.0, -9.0], [0.0, edge], "wall");
        wall(&mut scene, [0.0, 6.9], [0.0, 9.0], "wall");
        scene
    }

    #[test]
    fn it_finds_the_door_and_the_way_can_be_walked() {
        let scene = room(true);
        let (from, to) = (DVec3::new(-5.0, -5.0, 0.0), DVec3::new(5.0, -5.0, 0.0));
        let route = scene.route(from, to, &Walker::default(), 0.3, 100_000).unwrap();
        // Up to the door and back down: two sides of 12.5 metres.
        assert!((24.0..26.5).contains(&route.length), "{route:?}");
        assert!(route.points.len() < 12, "{route:?}");
        let mut foot = from;
        for &point in &route.points {
            foot = scene.straight(foot, &Walker::default(), point).unwrap();
        }
        assert!(foot.distance(to) < 0.3);
    }

    #[test]
    fn it_says_how_far_one_can_go_and_what_is_there() {
        let scene = room(false);
        let (from, to) = (DVec3::new(-5.0, -5.0, 0.0), DVec3::new(5.0, -5.0, 0.0));
        let no = scene.route(from, to, &Walker::default(), 0.3, 100_000).unwrap_err();
        assert!((no.nearest - DVec3::new(-0.3, -5.0, 0.0)).length() < 0.31, "{no:?}");
        assert_eq!(no.walls.iter().map(|&w| scene.material(w)).collect::<Vec<_>>(), ["wall"]);
        assert!(!no.given_up);
    }
}
