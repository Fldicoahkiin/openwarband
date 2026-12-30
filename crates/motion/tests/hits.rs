//! Who hits whom. The boxes that the man of blocks is made of are read from his mesh here, and whether
//! a staff goes through them is worked out in the test.

mod support;

use glam::{Quat, Vec3};
use openwarband_model::{Mesh, Node, Placement, Readers, Transform};
use openwarband_motion::{
    Figure, Graph, Hit, Person, PersonId, Rigid, STEP, Target, Told, Whom, World, abouts,
};
use std::{f32::consts::PI, sync::Arc};
use support::{man, man_moves};

/// The lowest and the highest corner of every bone's own block, while the model stands in the file.
fn blocks(figure: &Figure) -> Vec<Option<[Vec3; 2]>> {
    let mut out = vec![None; figure.bones.len()];
    for placement in &figure.model.placements {
        let mesh = &figure.model.meshes[placement.mesh];
        let mut matrices = vec![];
        let skin = placement.skin.unwrap();
        figure.matrices(skin, &figure.stands, &mut matrices);
        for (v, p) in mesh.positions.iter().enumerate() {
            let joint = usize::from(mesh.influences.of(v).next().unwrap().0);
            let bone = figure.of_node[figure.model.skins[skin].joints[joint]];
            let p = matrices[joint].transform_point3((*p).into());
            let [low, high] = out[bone].unwrap_or([p, p]);
            out[bone] = Some([low.min(p), high.max(p)]);
        }
    }
    out
}

/// How far a point is outside of a box, or how deep inside with a minus.
fn outside([low, high]: [Vec3; 2], p: Vec3) -> f32 {
    let d = (low - p).max(p - high);
    d.max(Vec3::ZERO).length() + d.max_element().min(0.0)
}

/// Everything of one man, seen from the pose of the file.
fn nearest(figure: &Figure, blocks: &[Option<[Vec3; 2]>], world: &[Rigid], p: Vec3) -> f32 {
    let of = blocks.iter().enumerate().filter_map(|(bone, block)| {
        let p = figure.stands[bone].point(world[bone].inverse().point(p));
        Some(outside((*block)?, p))
    });
    of.fold(f32::MAX, f32::min)
}

struct Fight {
    world: World,
    striker: PersonId,
}

impl Fight {
    /// Somebody at the origin who looks along Y, and strikes.
    fn new((figure, graph): &(Arc<Figure>, Arc<Graph>)) -> Self {
        let mut world = World::new();
        let ground = [[-30.0, -30.0], [30.0, -30.0], [30.0, 30.0], [-30.0, -30.0], [30.0, 30.0]];
        let ground = [&ground[..], &[[-30.0, 30.0]]].concat();
        world.add_solid(&ground.iter().map(|p| Vec3::new(p[0], p[1], 0.0)).collect::<Vec<_>>());
        let striker = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, 0.0));
        Self { world, striker }
    }

    fn strike(&mut self) -> Vec<Hit> {
        self.world.person_mut(self.striker).unwrap().send("attack", Told::default());
        let mut hits = vec![];
        for _ in 0..70 {
            self.world.step();
            hits.extend(self.world.take_hits());
        }
        hits
    }
}

#[test]
fn a_blow_hits_whom_the_staff_goes_through() {
    let who = man();
    let figure = &who.0;
    let (blocks, staff) = (blocks(figure), figure.bone("staff").unwrap());
    let [low, high] = blocks[staff].unwrap();
    let along = |n: usize| {
        let middle = (low + high) * 0.5;
        Vec3::new(middle.x, low.y + (high.y - low.y) * n as f32 / 60.0, middle.z)
    };
    let points: Vec<Vec3> =
        (0..=60).map(|n| figure.stands[staff].inverse().point(along(n))).collect();
    let (mut hit, mut missed, mut close) = (0, 0, 0);
    for n in 0..240 {
        // In front of him and to his sides, from too close to too far away.
        let turn = Quat::from_rotation_z((n as f32 * 0.618_034).fract() * 2.6 - 1.3);
        let far = 0.7 + 2.0 * ((n * 7) % 240) as f32 / 240.0;
        let at = turn * Vec3::Y * far;
        let mut fight = Fight::new(&who);
        let yaw = n as f32 * 1.1 % (2.0 * PI);
        let other = fight.world.add(Person::new(figure.clone(), who.1.clone(), at, yaw));
        let striker = fight.striker;
        fight.world.person_mut(striker).unwrap().send("attack", Told::default());
        let place = |world: &World| world.person(striker).unwrap().bones()[staff];
        let (mut least, mut hits, mut last) = (f32::MAX, vec![], place(&fight.world));
        for _ in 0..70 {
            fight.world.step();
            let now = place(&fight.world);
            if fight.world.person(striker).unwrap().blow().is_some() {
                let bones = fight.world.person(other).unwrap().bones();
                for part in 0..=16 {
                    let share = part as f32 / 16.0;
                    let staff =
                        Rigid::new(last.turn.slerp(now.turn, share), last.at.lerp(now.at, share));
                    let gap = |p: &Vec3| nearest(figure, &blocks, bones, staff.point(*p));
                    least = points.iter().map(gap).fold(least, f32::min);
                }
            }
            last = now;
            hits.extend(fight.world.take_hits());
        }
        // The middle of the staff is 1.75 cm below its surface, and a limb is not quite a capsule.
        if least < -0.03 {
            assert_eq!(hits.len(), 1, "{n}: {far} m away, {least} m: {hits:?}");
            hit += 1;
        } else if least > 0.09 {
            assert!(hits.is_empty(), "{n}: {far} m away, {least} m: {hits:?}");
            missed += 1;
        } else {
            close += 1;
        }
        for hit in hits {
            assert_eq!((hit.who, hit.whom), (striker, Whom::Person(other)));
            assert_eq!(hit.with, staff);
            assert!(hit.bone.is_some() && hit.speed > 0.5 && hit.way.is_normalized(), "{hit:?}");
            // His own staff is long.
            assert!((hit.at - at).truncate().length() < 1.8, "{hit:?}");
        }
    }
    println!("{hit} hit, {missed} missed, {close} too close to tell");
    assert!(hit > 60 && missed > 60 && close < 80);
}

/// The man of blocks with a shield before him: a board that hangs on his pelvis.
fn man_with_a_shield() -> (Arc<Figure>, Arc<Graph>) {
    let path = std::path::Path::new(support::MAN);
    let mut model = Readers::default().open(path).unwrap();
    let above = model.nodes.iter().position(|node| node.name == "pelvis").unwrap();
    let shield = model.nodes.len();
    model.nodes.push(Node {
        name: "shield".into(),
        parent: Some(above),
        rest: Transform { translation: Vec3::new(0.0, 0.40, 0.0), ..Transform::IDENTITY },
        ..Node::default()
    });
    let half = Vec3::new(0.6, 0.02, 0.8);
    let corner = |n: usize| {
        let sign = |bit: usize| if n & bit == 0 { -1.0 } else { 1.0 };
        (half * Vec3::new(sign(1), sign(2), sign(4))).to_array()
    };
    let mesh = Mesh {
        positions: (0..8).map(corner).collect(),
        normals: vec![[0.0, 1.0, 0.0]; 8],
        indices: vec![0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3],
        ..Mesh::default()
    };
    model.meshes.push(mesh);
    let mesh = model.meshes.len() - 1;
    model.placements.push(Placement { mesh, node: Some(shield), skin: None });
    let figure = Figure::new(model, abouts(&std::fs::read(path).unwrap())).unwrap();
    let graph = man_moves(&figure);
    (Arc::new(figure), graph)
}

#[test]
fn a_shield_that_is_in_the_way_is_what_is_hit() {
    let (bare, shielded) = (man(), man_with_a_shield());
    let mut struck = vec![];
    for (figure, graph) in [&bare, &shielded] {
        let mut fight = Fight::new(&bare);
        let at = Vec3::new(0.0, 1.7, 0.0);
        fight.world.add(Person::new(figure.clone(), graph.clone(), at, PI));
        let hits = fight.strike();
        assert_eq!(hits.len(), 1, "{hits:?}");
        struck.push(figure.bones[hits[0].bone.unwrap()].name.clone());
    }
    assert_ne!(struck[0], "shield");
    assert_eq!(struck[1], "shield", "without it the blow lands on {}", struck[0]);
}

#[test]
fn a_target_is_hit_like_anybody_once_for_each_blow() {
    let mut fight = Fight::new(&man());
    let target = Target { at: Vec3::new(0.0, 1.5, 0.0), radius: 0.35, height: 1.8 };
    let id = fight.world.add_target(target);
    let first = fight.strike();
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!((first[0].whom, first[0].bone), (Whom::Target(id), None));
    assert!((first[0].at.truncate() - target.at.truncate()).length() < 0.36, "{first:?}");
    let second = fight.strike();
    assert_eq!(second.len(), 1);
    assert_ne!(first[0].blow, second[0].blow);
    // Lower than the staff goes.
    fight.world.target_mut(id).unwrap().height = 0.3;
    assert!(fight.strike().is_empty());
    assert!(fight.world.remove_target(id));
    assert!(fight.strike().is_empty());
}

#[test]
fn only_what_the_graph_names_strikes() {
    let (figure, _) = man();
    let strike = "strike = { play = \"strike\", at = \"file\",";
    assert!(support::MAN_MOVES.contains(strike));
    let hits = |with: &str| {
        let text = support::MAN_MOVES.replace(strike, &format!("{strike} with = {with},"));
        let graph = Arc::new(Graph::read(&text, "man.lua", &figure).unwrap());
        let mut fight = Fight::new(&(figure.clone(), graph));
        fight.world.add_target(Target { at: Vec3::new(0.0, 1.5, 0.0), radius: 0.35, height: 1.8 });
        fight.strike()
    };
    let name = |hit: &Hit| figure.bones[hit.with].name.clone();
    assert_eq!(hits("\"staff\"").iter().map(name).collect::<Vec<_>>(), ["staff"]);
    // A foot does not get that far.
    assert!(hits("{ \"foot.L\", \"foot.R\" }").is_empty());
}

#[test]
fn a_ball_touches_those_first_whom_it_meets_first() {
    let (figure, graph) = man();
    let mut world = World::new();
    let at = [3.0, 1.0, 2.0].map(|y| Vec3::new(0.0, y, 0.0));
    let ids = at.map(|at| world.add(Person::new(figure.clone(), graph.clone(), at, 0.0)));
    let target =
        world.add_target(Target { at: Vec3::new(0.0, 4.0, 0.0), radius: 0.3, height: 1.8 });
    let all = world.touched(Vec3::new(0.0, -1.0, 1.2), 0.1, Vec3::Y * 6.0);
    let whom: Vec<Whom> = all.iter().map(|touch| touch.whom).collect();
    let [third, first, second] = ids.map(Whom::Person);
    assert_eq!(whom, [first, second, third, Whom::Target(target)]);
    // The front of a capsule of 30 cm, less the ball.
    assert!((all[3].share * 6.0 - 4.6).abs() < 0.005, "{:?}", all[3]);
    assert!(all.windows(2).all(|two| two[0].share <= two[1].share));
    assert_eq!(all[3].bone, None);
    // Over their heads, and a ball that stays where it is.
    assert!(world.touched(Vec3::new(0.0, -1.0, 2.3), 0.1, Vec3::Y * 6.0).is_empty());
    let near = world.touched(Vec3::new(0.0, 1.0, 1.0), 0.2, Vec3::ZERO);
    assert_eq!(near.iter().map(|touch| touch.whom).collect::<Vec<_>>(), [first]);
    assert!(world.touched(Vec3::NAN, 0.2, Vec3::ZERO).is_empty());
}

#[test]
fn a_lift_says_how_high_and_the_push_how_far() {
    let who = man();
    let height = |fight: &Fight| {
        let parts = fight.world.parts(fight.striker);
        let mass: f32 = parts.iter().map(|(part, _)| part.mass).sum();
        parts.iter().map(|(part, at)| at.at * part.mass).sum::<Vec3>() / mass
    };
    for (push, lift) in [(0.0, 1.0), (0.0, 3.0), (6.0, 1.5), (6.0, 4.0), (12.0, 3.0)] {
        let mut fight = Fight::new(&who);
        let text =
            support::MAN_MOVES.replace("when = \"push > 5\"", "when = \"push > 5 or lift > 0\"");
        let graph = Arc::new(Graph::read(&text, "man.lua", &who.0).unwrap());
        let person = Person::new(who.0.clone(), graph, Vec3::ZERO, 0.0);
        *fight.world.person_mut(fight.striker).unwrap() = person;
        fight.world.step();
        let start = height(&fight);
        let told = Told { dy: 1.0, push, lift, height: 1.0, ..Told::default() };
        fight.world.person_mut(fight.striker).unwrap().send("struck", told);
        let (mut top, mut far, mut falls) = (0.0f32, 0.0, false);
        for _ in 0..240 {
            fight.world.step();
            let now = height(&fight) - start;
            falls |= now.z < top - 0.05;
            top = top.max(now.z);
            if falls && now.z > 0.0 {
                far = now.y;
            }
        }
        println!("push {push}, lift {lift}: {top:.2} m high, {far:.2} m far");
        assert!((top / lift - 1.0).abs() < 0.1, "{top} m instead of {lift}");
        assert!((far - push).abs() < 0.1 * push + 0.15, "{far} m instead of {push}");
    }
}

#[test]
fn he_begins_anew_where_he_is_put() {
    let who = man();
    let mut fight = Fight::new(&who);
    let id = fight.striker;
    let person = fight.world.person_mut(id).unwrap();
    person.set("speed", 1.4);
    person.alive = false;
    person.send("struck", Told { dy: 1.0, push: 8.0, blow: Some(3), ..Told::default() });
    (0..30).for_each(|_| fight.world.step());
    assert!(fight.world.person(id).unwrap().doing(None).unwrap().loose);
    let at = Vec3::new(5.0, -4.0, 0.0);
    let person = fight.world.person_mut(id).unwrap();
    person.begin_anew(at, 1.0);
    assert_eq!((person.jumped(), person.jumped()), (true, false));
    assert_eq!((person.state(), person.root.at), ("stand", at));
    // What has been set stays, and so does the blow that he has felt.
    assert_eq!((person.get("speed"), person.alive), (Some(1.4), false));
    assert!(!person.send("struck", Told { blow: Some(3), ..Told::default() }));
    let bones = person.bones().to_vec();
    let fresh = Person::new(who.0.clone(), who.1.clone(), at, 1.0);
    let far = |a: &Rigid, b: &Rigid| a.at.distance(b.at);
    assert!(bones.iter().zip(fresh.bones()).all(|(a, b)| far(a, b) < 1e-4));
    (0..60).for_each(|_| fight.world.step());
    let person = fight.world.person(id).unwrap();
    assert_eq!(person.state(), "walk");
    let gone = (person.root.at - at).length();
    assert!((0.8..1.5).contains(&gone), "{gone} m in {} s", 60.0 * STEP);
}

#[test]
fn he_turns_as_fast_as_his_graph_says() {
    let (figure, _) = man();
    let turned = |turns: &str| {
        let text = support::MAN_MOVES
            .replace("start = \"stand\",", &format!("start = \"stand\", {turns}"));
        let graph = Arc::new(Graph::read(&text, "man.lua", &figure).unwrap());
        let mut fight = Fight::new(&(figure.clone(), graph));
        let person = fight.world.person_mut(fight.striker).unwrap();
        person.facing = Some(3.0);
        (0..36).for_each(|_| fight.world.step());
        fight.world.person(fight.striker).unwrap().root.yaw()
    };
    let (slow, usual) = (turned("turns = 1,"), turned(""));
    assert!((0.5..0.62).contains(&slow), "{slow}");
    assert!((usual - 3.0).abs() < 0.05, "{usual}");
}
