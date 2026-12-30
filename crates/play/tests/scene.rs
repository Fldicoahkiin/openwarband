//! Capsules at 50 metres a second against a tower, a step, a ramp and corners.

#[allow(dead_code)]
mod support;

use glam::{DVec3, Vec3};
use openwarband_play::{Hit, Scene};
use support::Folder;

const RADIUS: f64 = 0.35;
const HEIGHT: f64 = 1.8;
/// What a capsule goes in one step at 50 metres a second.
const STEP: f64 = 50.0 / 60.0;
/// How deep it may get into a surface, with some room for rounding.
const DEEP: f64 = 1.01e-4;

/// Numbers that look like chance (SplitMix64).
struct Dice(u64);

impl Dice {
    fn share(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.share()
    }

    fn within(&mut self, low: DVec3, high: DVec3) -> DVec3 {
        DVec3::from_array(std::array::from_fn(|i| self.between(low[i], high[i])))
    }

    fn direction(&mut self) -> DVec3 {
        loop {
            let v = self.within(DVec3::splat(-1.0), DVec3::splat(1.0));
            if (0.01..1.0).contains(&v.length_squared()) {
                return v.normalize();
            }
        }
    }
}

/// Six sides, the lower four corners first, counter-clockwise from above.
#[derive(Clone)]
struct Block([DVec3; 8]);

impl Block {
    fn new(low: [f64; 3], high: [f64; 3]) -> Self {
        let ([x0, y0, z0], [x1, y1, z1]) = (low, high);
        let ring = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        Self(std::array::from_fn(|i| {
            let (x, y) = ring[i % 4];
            DVec3::new(x, y, if i < 4 { z0 } else { z1 })
        }))
    }

    /// Rises from nothing at its lower y to `rise` at its upper one.
    fn ramp(low: [f64; 2], high: [f64; 2], rise: f64) -> Self {
        let mut block = Self::new([low[0], low[1], -1.0], [high[0], high[1], 0.0]);
        block.0[6].z = rise;
        block.0[7].z = rise;
        block
    }

    fn sides(&self) -> [[DVec3; 4]; 6] {
        let c = &self.0;
        [[3, 2, 1, 0], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]
            .map(|side| side.map(|i| c[i]))
    }

    fn corners(&self) -> Vec<Vec3> {
        let side = |[a, b, c, d]: [DVec3; 4]| [a, b, c, a, c, d].map(|v| v.as_vec3());
        self.sides().into_iter().flat_map(side).collect()
    }

    /// Whether a place is inside. Plain planes, which have nothing to do with triangles.
    fn holds(&self, place: DVec3) -> bool {
        self.sides().iter().all(|[a, b, c, _]| (b - a).cross(c - a).dot(place - a) < 0.0)
    }
}

struct Site {
    name: &'static str,
    blocks: Vec<Block>,
    /// Where capsules start.
    starts: [DVec3; 2],
}

impl Site {
    fn scene(&self) -> Scene {
        let mut scene = Scene::default();
        for block in &self.blocks {
            scene.add_shape(&block.corners(), "stone");
        }
        scene
    }

    /// A place on the surface of anything but the floor.
    fn aim(&self, dice: &mut Dice) -> DVec3 {
        let block = &self.blocks[1 + (dice.share() * (self.blocks.len() - 1) as f64) as usize];
        let [a, b, _, d] = block.sides()[(dice.share() * 6.0) as usize];
        a + (b - a) * dice.share() + (d - a) * dice.share()
    }

    fn triangles(&self) -> Vec<Vec3> {
        self.blocks.iter().flat_map(Block::corners).collect()
    }
}

fn sites() -> Vec<Site> {
    // Nobody gets past its edge in a second.
    let floor = Block::new([-80.0, -80.0, -1.0], [80.0, 80.0, 0.0]);
    // Four storeys that step in, with ledges between them.
    let mut tower = vec![floor.clone()];
    let (mut wide, mut z) = (3.6, 0.0);
    for high in [13.0, 11.5, 10.5, 8.5] {
        tower.push(Block::new([-wide, -wide, z], [wide, wide, z + high]));
        z += high;
        let out = wide + 0.55;
        tower.push(Block::new([-out, -out, z], [out, out, z + 0.375]));
        z += 0.375;
        wide -= 0.42;
    }
    assert!((z - 45.0).abs() < 1e-9);
    let place = DVec3::new;
    let leaning = Block(std::array::from_fn(|i| {
        let (x, y) = [(-6.0, 1.0), (-5.8, 1.0), (-3.8, 5.0), (-4.0, 5.0)][i % 4];
        place(x, y, if i < 4 { 0.0 } else { 4.0 })
    }));
    vec![
        Site {
            name: "tower",
            blocks: tower,
            starts: [place(-12.0, -12.0, 0.01), place(12.0, 12.0, 48.0)],
        },
        Site {
            name: "step",
            blocks: vec![floor.clone(), Block::new([-3.0, 0.0, 0.0], [3.0, 2.0, 0.18])],
            starts: [place(-5.0, -4.0, 0.001), place(5.0, 5.0, 2.0)],
        },
        Site {
            name: "ramp",
            blocks: vec![floor.clone(), Block::ramp([-2.0, 0.0], [2.0, 5.0], 3.0)],
            starts: [place(-6.0, -4.0, 0.01), place(6.0, 9.0, 5.0)],
        },
        Site {
            name: "corners",
            // Two inner corners, one of 90 degrees and one of about 63, and their outer sides.
            blocks: vec![
                floor,
                Block::new([-6.0, 5.0, 0.0], [6.0, 5.2, 4.0]),
                Block::new([5.0, -6.0, 0.0], [5.2, 5.0, 4.0]),
                leaning,
            ],
            starts: [place(-3.0, -4.0, 0.01), place(4.6, 4.6, 2.5)],
        },
    ]
}

#[derive(Clone, Copy, Debug)]
struct Question {
    foot: DVec3,
    radius: f64,
    height: f64,
    way: DVec3,
}

fn sweep(scene: &Scene, q: &Question) -> Option<Hit> {
    scene.sweep(q.foot, q.radius, q.height, q.way)
}

/// A place where the capsule is in nothing, as far as the scene knows.
fn free(scene: &Scene, dice: &mut Dice, site: &Site, radius: f64, height: f64) -> DVec3 {
    loop {
        let foot = dice.within(site.starts[0], site.starts[1]);
        let inside = scene.sweep(foot, radius, height, DVec3::ZERO).is_some();
        let middle = foot + DVec3::Z * height * 0.5;
        if !inside && !site.blocks.iter().any(|b| b.holds(middle)) {
            return foot;
        }
    }
}

#[test]
fn nothing_gets_through_at_fifty_metres_a_second() {
    let mut dice = Dice(1);
    for site in sites() {
        let scene = site.scene();
        let (mut met, mut deepest) = (0, 0.0f64);
        for run in 0..1000 {
            let mut foot = free(&scene, &mut dice, &site, RADIUS, HEIGHT);
            let aim = site.aim(&mut dice);
            let mut heading = (aim - foot).normalize() * STEP;
            let mut touched = false;
            for step in 0..60 {
                // Along whatever is in the way, as people move.
                let mut way = heading;
                for _ in 0..3 {
                    let Some(hit) = scene.sweep(foot, RADIUS, HEIGHT, way) else {
                        foot += way;
                        break;
                    };
                    assert_eq!(hit.out, None, "{} {run}, step {step}: in something", site.name);
                    touched = true;
                    foot += way * hit.share;
                    way *= 1.0 - hit.share;
                    way -= hit.normal * way.dot(hit.normal).min(0.0);
                }
                // The axis of the capsule never gets into anything, and stays a radius above the
                // floor.
                for part in 0..=6 {
                    let up = RADIUS + (HEIGHT - 2.0 * RADIUS) * f64::from(part) / 6.0;
                    let place = foot + DVec3::Z * up;
                    let through = site.blocks.iter().any(|b| b.holds(place));
                    assert!(!through, "{} {run}, step {step}: inside at {place}", site.name);
                }
                deepest = deepest.max(-foot.z);
                if step % 20 == 19 {
                    heading = dice.direction() * STEP;
                }
            }
            met += u32::from(touched);
        }
        println!("{}: 1000 runs of 60 steps, {met} met something", site.name);
        assert!(met > 700, "{}: too few runs meet anything", site.name);
        assert!(deepest < DEEP, "{}: {deepest} metres under the floor", site.name);
    }
}

#[test]
fn the_order_of_triangles_changes_no_bit() {
    let mut dice = Dice(2);
    for site in sites() {
        let corners = site.triangles();
        let build = |order: &[usize], parts: usize| {
            let mut scene = Scene::default();
            for part in order.chunks(order.len().div_ceil(parts)) {
                let list: Vec<Vec3> =
                    part.iter().flat_map(|&t| corners[t * 3..t * 3 + 3].to_vec()).collect();
                let materials: Vec<_> = part
                    .iter()
                    .map(|t| scene.material_id(["grass", "stone", "wood"][t % 3]))
                    .collect();
                scene.add_mixed_shape(&list, &materials);
            }
            scene
        };
        let mut order: Vec<usize> = (0..corners.len() / 3).collect();
        let first = build(&order, 1);
        for parts in [1, 2, 5] {
            for i in (1..order.len()).rev() {
                order.swap(i, (dice.share() * (i + 1) as f64) as usize);
            }
            let other = build(&order, parts);
            for _ in 0..2000 {
                // Straight ways and round numbers make ties, which are what matters here.
                let foot = dice.within(site.starts[0], site.starts[1]);
                let foot = if dice.share() < 0.5 { foot.round() } else { foot };
                let way = dice.direction();
                let way = if dice.share() < 0.5 { way.round() } else { way };
                let named = |scene: &Scene, hit: Option<Hit>| {
                    hit.map(|h| {
                        let bits = [h.point, h.normal, h.out.unwrap_or_default()]
                            .map(|v| v.to_array().map(f64::to_bits));
                        (h.share.to_bits(), bits, scene.material(h.material).to_owned())
                    })
                };
                let ask = |scene: &Scene| {
                    let ground = scene.ground(foot, 60.0);
                    let ground =
                        ground.map(|g| (g.height.to_bits(), scene.material(g.material).to_owned()));
                    let hit = scene.sweep(foot, RADIUS, HEIGHT, way * 6.0);
                    (named(scene, hit), named(scene, scene.ray(foot, way * 30.0)), ground)
                };
                assert_eq!(ask(&first), ask(&other), "{}: {foot} {way}", site.name);
            }
        }
    }
}

/// Questions of one kind, with what the engine has to say to them.
struct Group {
    name: String,
    triangles: Vec<Vec3>,
    questions: Vec<Question>,
    hits: Vec<Option<Hit>>,
}

impl Group {
    /// Whether it is about ways, and not about where capsules start.
    fn moves(&self) -> bool {
        !self.name.ends_with("inside") && !self.name.ends_with("out")
    }
}

fn write(groups: &[Group]) -> serde_json::Value {
    let list = groups.iter().map(|g| {
        let triangles: Vec<f64> =
            g.triangles.iter().flat_map(|c| c.as_dvec3().to_array()).collect();
        let questions: Vec<f64> = g
            .questions
            .iter()
            .flat_map(|q| {
                let ([x, y, z], [dx, dy, dz]) = (q.foot.to_array(), q.way.to_array());
                [x, y, z, q.radius, q.height, dx, dy, dz]
            })
            .collect();
        let (name, moves) = (&g.name, g.moves());
        serde_json::json!({
            "name": name, "moves": moves, "triangles": triangles, "questions": questions
        })
    });
    list.collect()
}

#[derive(serde::Deserialize)]
struct Answers {
    start: Vec<f64>,
    full: Vec<Option<f64>>,
    shallow: Vec<Option<f64>>,
    deep: Vec<Option<f64>>,
}

fn ask(groups: &[Group]) -> Vec<Answers> {
    let python = std::env::var_os("OPENWARBAND_PYTHON").unwrap_or_else(|| "python3".into());
    let folder = Folder::new("sweep");
    let (questions, answers) = (folder.0.join("questions.json"), folder.0.join("answers.json"));
    std::fs::write(&questions, write(groups).to_string()).unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/sweep.py");
    let status =
        std::process::Command::new(python).arg(script).args([&questions, &answers]).status();
    assert!(status.expect("Python with numpy, or OPENWARBAND_PYTHON").success());
    serde_json::from_str(&std::fs::read_to_string(&answers).unwrap()).unwrap()
}

/// Goes towards the site from a random place until something is close.
fn near(scene: &Scene, site: &Site, radius: f64, height: f64, dice: &mut Dice) -> DVec3 {
    let mut foot = free(scene, dice, site, radius, height);
    let aim = site.aim(dice) - DVec3::Z * height * dice.share();
    for _ in 0..40 {
        let way = (aim - foot).normalize_or(DVec3::X) * STEP * 0.9;
        match scene.sweep(foot, radius, height, way) {
            None => foot += way,
            Some(hit) => return foot + way * (hit.share - 0.5 * dice.share()).max(0.0),
        }
    }
    foot
}

fn questions(site: &Site, scene: &Scene, dice: &mut Dice) -> Vec<(&'static str, Vec<Question>)> {
    let moving = |radius: f64, height: f64, count: usize, dice: &mut Dice| -> Vec<Question> {
        (0..count)
            .map(|_| {
                let foot = near(scene, site, radius, height, dice);
                let aim = site.aim(dice);
                let ahead = dice.share() < 0.5;
                let way = if ahead { (aim - foot).normalize() } else { dice.direction() };
                Question { foot, radius, height, way: way * STEP }
            })
            .collect()
    };
    let runs = moving(RADIUS, HEIGHT, 1000, dice);
    // A camera's ball: twice the radius high, and also straight up and down.
    let mut balls = moving(0.2, 0.4, 300, dice);
    for (i, q) in balls.iter_mut().enumerate().take(200) {
        q.way = DVec3::Z * if i % 2 == 0 { STEP * 4.0 } else { -STEP * 4.0 };
    }
    // Up against something from the start, and half of the ways lead along it.
    let mut touching = moving(RADIUS, HEIGHT, 400, dice);
    touching.retain_mut(|q| {
        let Some(hit) = sweep(scene, q) else { return false };
        q.foot += q.way * hit.share;
        let turn = dice.direction() * STEP;
        let along = turn - hit.normal * turn.dot(hit.normal);
        q.way = if dice.share() < 0.5 { turn } else { along };
        true
    });
    // In something from the start, and then where they are told to go.
    let mut inside = vec![];
    while inside.len() < 200 {
        let foot = near(scene, site, RADIUS, HEIGHT, dice);
        let foot = foot + dice.direction() * dice.between(0.02, 0.3);
        let q = Question { foot, radius: RADIUS, height: HEIGHT, way: dice.direction() * STEP };
        if sweep(scene, &q).is_some_and(|hit| hit.out.is_some()) {
            inside.push(q);
        }
    }
    let out = |q: &Question| {
        let out = sweep(scene, q).and_then(|hit| hit.out).unwrap_or_default();
        Question { foot: q.foot + out, ..*q }
    };
    let moved: Vec<Question> = inside.iter().map(out).collect();
    vec![
        ("50 m/s", runs),
        ("ball", balls),
        ("touching", touching),
        ("inside", inside),
        ("moved out", moved),
    ]
}

#[test]
#[ignore = "needs Python with numpy"]
fn a_slow_program_finds_the_same_contacts() {
    let mut dice = Dice(3);
    let mut groups = vec![];
    for site in sites() {
        let scene = site.scene();
        for (kind, questions) in questions(&site, &scene, &mut dice) {
            let hits = questions.iter().map(|q| sweep(&scene, q)).collect();
            let name = format!("{}, {kind}", site.name);
            groups.push(Group { name, triangles: site.triangles(), questions, hits });
        }
    }

    let mut wrong = vec![];
    println!("name, questions, hits, borderline, most metres apart");
    for (group, answers) in groups.iter().zip(ask(&groups)) {
        let (mut hits, mut open, mut apart) = (0, 0, 0.0f64);
        for (i, (q, hit)) in group.questions.iter().zip(&group.hits).enumerate() {
            let start = answers.start[i];
            let problem = if group.name.ends_with("inside") {
                let far = hit.and_then(|hit| hit.out).map_or(0.0, |out| out.length());
                match hit {
                    Some(hit) if hit.share != 0.0 => Some("it moves although it is inside".into()),
                    _ if start >= q.radius => Some("it is not inside".into()),
                    _ if far < q.radius - start - 1e-6 => Some(format!("{far} is too little")),
                    _ => None,
                }
            } else if start < q.radius - DEEP {
                Some(format!("starts {} deep", q.radius - start))
            } else if !group.moves() {
                None
            } else {
                hits += u32::from(hit.is_some());
                match (hit, answers.shallow[i], answers.deep[i]) {
                    (Some(hit), Some(_), Some(_)) => {
                        let should = answers.full[i].expect("deeper than touching");
                        let off = (hit.share - should).abs() * q.way.length();
                        apart = apart.max(off);
                        (off > 1e-6).then(|| format!("{off} metres apart, should be {should}"))
                    }
                    (None, None, None) => None,
                    // It grazes something between nine and eleven hundredths of a millimetre deep.
                    (_, Some(_), None) => {
                        open += 1;
                        None
                    }
                    (_, shallow, deep) => Some(format!("but {shallow:?} and {deep:?}")),
                }
            };
            if let Some(problem) = problem {
                wrong.push(format!(
                    "{} {i}: {problem}, start {start}\n    {q:?}\n    {hit:?}",
                    group.name
                ));
            }
        }
        println!("{}, {}, {hits}, {open}, {apart:.1e}", group.name, group.questions.len());
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong[..wrong.len().min(6)].join("\n"));
}
