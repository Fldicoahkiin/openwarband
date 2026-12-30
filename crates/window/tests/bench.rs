//! Somebody changes a scene of the game with the mouse and the keyboard, and an agent meanwhile.
//!
//! Needs `OPENWARBAND_GAME`, the heights of the grounds in `OPENWARBAND_REFERENCE/ground` and a graphics card.
//! `OPENWARBAND_OUT` names a folder for the pictures.

use glam::Vec3;
use openwarband_agent::Engine;
use openwarband_edit::{Draft, ObjectId};
use openwarband_play::Key;
use openwarband_stage::scene::Place;
use openwarband_window::{
    bench::Bench,
    editing::Keep,
    place::Visit,
    session::{Session, Setup},
    window::What,
};
use serde_json::json;
use std::time::{Duration, Instant};

fn named(name: &str) -> std::path::PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

const SCENE: &str = "scn_quick_battle_3";
const SIZE: [u32; 2] = [1280, 720];

struct Hand<'a> {
    session: Session<'a>,
    bench: Bench,
}

impl Hand<'_> {
    fn hear(&mut self, what: What) {
        self.bench.hear(what, self.session.editing.as_mut().unwrap(), SIZE);
    }

    fn down(&mut self, key: &str) {
        self.hear(What::Down(Key::named(key).unwrap()));
    }

    fn up(&mut self, key: &str) {
        self.hear(What::Up(Key::named(key).unwrap()));
    }

    fn press(&mut self, key: &str) {
        self.down(key);
        self.up(key);
    }

    fn with_ctrl(&mut self, key: &str) {
        self.down("left_ctrl");
        self.press(key);
        self.up("left_ctrl");
    }

    fn draft(&self) -> &Draft {
        self.session.editing.as_ref().unwrap().draft()
    }

    fn steps(&self) -> Vec<&str> {
        self.draft().done().iter().map(|step| step.title.as_str()).collect()
    }

    fn place(&self, id: ObjectId) -> Vec3 {
        self.draft().object(id).unwrap().position.into()
    }

    /// Metres that something stands above the ground.
    fn above(&self, id: ObjectId) -> f32 {
        let at = self.place(id);
        at.z - self.draft().heights().unwrap().at(at.truncate())
    }

    /// Lets pictures go by until the hand has rested long enough for one more step.
    fn rest(&mut self) {
        let (before, until) = (self.steps().len(), Instant::now() + Duration::from_secs(10));
        while self.steps().len() == before {
            assert!(Instant::now() < until, "nothing came of it");
            self.session.edit_by_hand(&mut self.bench, 0.0);
            std::thread::yield_now();
        }
    }

    fn picture(&mut self, name: &str) {
        for _ in 0..16 {
            self.session.edit_by_hand(&mut self.bench, 0.0);
            self.session.draw(0.0).unwrap();
        }
        if let Some(out) = std::env::var_os("OPENWARBAND_OUT") {
            let path = std::path::Path::new(&out).join(format!("{name}.png"));
            self.session.save_picture(&path).unwrap();
        }
    }
}

/// The game in this scene, whose changes are kept in this folder.
fn setup(scene: &str, folder: &std::path::Path) -> Setup {
    Setup {
        plugins: vec![],
        only: vec![],
        language: Default::default(),
        settings: None,
        campaign: None,
        visit: Some(Visit {
            game: named("OPENWARBAND_GAME"),
            module: "Native".into(),
            place: Place {
                scene: scene.into(),
                grounds: Some(named("OPENWARBAND_REFERENCE").join("ground")),
                ..Default::default()
            },
        }),
        keep: Some(Keep::Own(folder.to_owned())),
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: Default::default(),
        size: SIZE,
        listening: Default::default(),
        agent: None,
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn a_hand_and_an_agent_change_the_same_scene() {
    let folder = std::env::temp_dir().join(format!("openwarband-bench-{}", std::process::id()));
    let mut setup = setup(SCENE, &folder);
    let (game, work) = setup.game().unwrap();
    let session = Session::new(setup, game.as_ref(), work).unwrap();
    let mut hand = Hand { session, bench: Bench::default() };
    let ground = hand.draft().heights().unwrap().at(glam::Vec2::new(345.0, 200.0));
    let eye = Vec3::new(345.0, 190.0, ground + 5.0);
    hand.bench.begin(eye, (Vec3::new(345.0, 200.0, ground) - eye).normalize());

    // Finds a barrel by its name and puts it where the pointer is.
    hand.hear(What::Pointer([640.0, 360.0]));
    hand.press("f");
    "barrex\u{8}l".chars().for_each(|letter| hand.hear(What::Letter(letter)));
    hand.picture("bench-search");
    hand.press("enter");
    let id = hand.draft().objects().last().unwrap().0;
    assert_eq!(hand.steps(), ["put spr_barrel"]);
    // It stands on the ground, although its origin is in its middle.
    let stands = hand.above(id);
    assert!((0.4..0.6).contains(&stands), "{stands}");
    let at = Vec3::new(345.0, 200.0, ground + stands);
    assert!(hand.place(id).distance(at) < 0.6, "{}", hand.place(id));
    hand.session.edit_by_hand(&mut hand.bench, 0.0);

    // Takes it and drags it to the right. It follows the ground.
    let from = hand.place(id);
    hand.down("mouse_left");
    hand.hear(What::Pointer([900.0, 360.0]));
    hand.picture("bench-drag");
    assert_eq!(hand.place(id), from, "it moves when the hand lets go");
    hand.up("mouse_left");
    let to = hand.place(id);
    // The ground falls to the right, so what the pointer is on there is further away as well.
    assert!(to.x > from.x + 2.0 && (to.y - from.y).abs() < 4.0, "{from} to {to}");
    assert!((hand.above(id) - stands).abs() < 0.01, "{}", hand.above(id));

    // Turning and lifting become one step when the hand rests.
    hand.hear(What::Move(Key::named("wheel").unwrap(), [0.0, 9.0]));
    hand.press("page_up");
    hand.rest();
    let right = hand.draft().object(id).unwrap().axes[0];
    assert!((right[1] - 45f32.to_radians().sin()).abs() < 1e-3, "{right:?}");
    assert!((hand.above(id) - stands - 0.1).abs() < 0.01);
    hand.picture("bench-moved");
    assert_eq!(hand.steps().len(), 3);

    // An agent takes back the last step and makes one of its own. The hand goes on from there.
    let script = json!({ "script": "step a cart of the agent\nplace spr_cart at 350 204 ground" });
    for arguments in [json!({ "do": "undo" }), script] {
        hand.session.edit("edit", arguments.as_object().unwrap()).unwrap();
    }
    assert_eq!(hand.steps()[2], "a cart of the agent");
    let editing = hand.session.editing.as_ref();
    assert!(hand.bench.said(editing).contains("a cart of the agent"));
    hand.picture("bench-agent");
    hand.with_ctrl("z");
    hand.with_ctrl("z");
    assert_eq!(hand.steps(), ["put spr_barrel"]);
    assert_eq!(hand.place(id), from);
    hand.with_ctrl("y");
    assert_eq!(hand.place(id), to);

    // What an agent deletes is in nobody's hand any more.
    hand.down("mouse_left");
    hand.up("mouse_left");
    let all = json!({ "script": format!("delete {id}") });
    hand.session.edit("edit", all.as_object().unwrap()).unwrap();
    hand.session.edit_by_hand(&mut hand.bench, 0.0);
    hand.press("delete");
    assert_eq!(hand.steps().len(), 3);
    hand.with_ctrl("s");
    let saved = std::fs::read(folder.join(format!("scenes/Native/{SCENE}.sco"))).unwrap();
    assert_eq!(saved, hand.draft().bytes().unwrap());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Prints how long everything takes that a hand waits for.
#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn how_long_a_hand_waits() {
    for scene in ["scn_village_1", "scn_town_1_tavern", "scn_town_8_center"] {
        let folder =
            std::env::temp_dir().join(format!("openwarband-bench-{}-{scene}", std::process::id()));
        let mut setup = setup(scene, &folder);
        let (game, work) = setup.game().unwrap();
        let session = Session::new(setup, game.as_ref(), work).unwrap();
        let mut hand = Hand { session, bench: Bench::default() };
        // A little above where people start.
        let start = hand.session.play.plugins.world().entries[&0].0.as_vec3();
        hand.bench.begin(start + Vec3::Z * 2.5, Vec3::new(0.0, 1.0, -0.4).normalize());
        hand.hear(What::Pointer([640.0, 400.0]));
        let mut told = vec![format!("{} objects", hand.draft().objects().count())];
        let mut time = |name: &str, hand: &mut Hand, act: &mut dyn FnMut(&mut Hand)| {
            let begun = Instant::now();
            act(hand);
            told.push(format!("{name} {:.1} ms", begun.elapsed().as_secs_f64() * 1e3));
        };
        let picture = |hand: &mut Hand| hand.session.edit_by_hand(&mut hand.bench, 0.0);
        time("search opened", &mut hand, &mut |hand| hand.press("f"));
        time("one letter", &mut hand, &mut |hand| hand.hear(What::Letter('b')));
        "arrel".chars().for_each(|letter| hand.hear(What::Letter(letter)));
        time("put down", &mut hand, &mut |hand| hand.press("enter"));
        time("scene loaded again", &mut hand, &mut |hand| picture(hand));
        time("click", &mut hand, &mut |hand| hand.down("mouse_left"));
        time("one move of the pointer", &mut hand, &mut |hand| {
            hand.hear(What::Pointer([700.0, 400.0]));
        });
        time("marks of one picture", &mut hand, &mut |hand| picture(hand));
        time("let go", &mut hand, &mut |hand| hand.up("mouse_left"));
        time("scene loaded again", &mut hand, &mut |hand| picture(hand));
        println!("{scene}: {}", told.join(", "));
        assert_eq!(hand.steps()[0], "put spr_barrel");
        std::fs::remove_dir_all(&folder).ok();
    }
}
