//! What one channel does with the actions of a list, by their flags.

use glam::{Affine3A, Mat3, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Actions, Channel, Clips, Flags, Happens, Held, Master, Paces, Skeleton, Start,
};
use openwarband_module::read;

/// Rows as they stand in `actions.txt`. Movements of the legs, a cut that is held ready and one that
/// follows its release, a jump, a hit, and a death.
const LIST: &str = "12\r
 stand 0 16777216  2\r
  3.000000 anim_human 50 52 1342177280 0 0.000000 0.000000 0.000000  0.250000 \r
  3.000000 anim_human 80 82 1358954496 0 0.000000 0.000000 0.000000  0.500000 \r
 run_forward 256 17825792  1\r
  0.800000 run_man_forward 0 24 805306628 58726 0.000000 0.000000 0.000000  0.400000 \r
 walk_backward 256 17825792  1\r
  1.000000 man_walk 32 0 2415919364 58726 0.000000 0.000000 0.000000  0.000000 \r
 ready_cut 1680998400 1717567498  1\r
  0.350000 attacks 2 5 7 0 0.000000 0.000000 0.000000  0.000000 \r
 release_cut 1680998400 2183135242  1\r
  0.600000 attacks 5 28 6 0 0.000000 0.000000 0.000000  0.000000 \r
 release_cut_continue 0 35651585  1\r
  0.400000 attacks 28 40 2 0 0.000000 0.000000 0.000000  0.000000 \r
 cancel 0 1109393420  1\r
  0.250000 sword_loop01 10 11 9 0 0.000000 0.000000 0.000000  0.000000 \r
 jump 256 2197815298  1\r
  1.000000 jump 22 46 2 0 0.000000 0.000000 0.000000  0.000000 \r
 jump_loop 256 50331650  1\r
  0.500000 jump_loop 0 14 268435460 0 0.000000 0.000000 0.000000  0.000000 \r
 jump_end 256 50331681  1\r
  0.300000 jump 48 55 3 0 0.000000 0.000000 0.000000  0.000000 \r
 strike 1024 176160848  1\r
  0.550000 strikes 881 905 516 230 0.000000 0.000000 0.000000  0.000000 \r
 fall 9218 92274783  1\r
  1.000000 death_chest 4 37 529 230 0.000000 0.000000 0.000000  0.500000 \r
";

const STEP: f32 = 1.0 / 60.0;

fn actions() -> Actions {
    Actions::new(&read("actions.txt", LIST.into()).unwrap()).unwrap()
}

struct One {
    actions: Actions,
    channel: Channel,
    paces: Paces,
}

impl One {
    fn new() -> Self {
        Self { actions: actions(), channel: Channel::default(), paces: Paces::default() }
    }

    fn start(&mut self, name: &str) -> bool {
        self.start_so(name, &Start::default())
    }

    fn start_so(&mut self, name: &str, start: &Start) -> bool {
        let number = self.actions.find(name).unwrap();
        self.channel.start(&self.actions, number, start)
    }

    fn now(&self) -> &str {
        self.channel.running(&self.actions).map_or("", |(action, _)| &action.name)
    }

    /// Goes on for so many seconds, and tells how often what has happened.
    fn go(&mut self, seconds: f32) -> [usize; 3] {
        let mut all = [0; 3];
        for _ in 0..(seconds / STEP).round() as usize {
            let Happens { steps, sounds, ends, .. } =
                self.channel.advance(&self.actions, &self.paces, STEP);
            for (all, now) in all.iter_mut().zip([steps, sounds, ends]) {
                *all += usize::from(now);
            }
        }
        all
    }
}

#[test]
fn flags_are_read_by_their_names() {
    let actions = actions();
    let get = |name: &str| actions.get(actions.find(name).unwrap()).unwrap();
    let cut = get("anim_release_cut");
    assert!(cut.flags.has(Flags::RIGHT_CUT | Flags::VERTICAL_SWORD) && cut.flags.length() == 100);
    assert!(!cut.flags.has(Flags::LEFT_CUT) && !cut.flags.has(Flags::ENFORCE_LOWER));
    assert!(cut.master.has(Master::PLAY | Master::CONTINUE_TO_NEXT | Master::USE_WEAPON_SPEED));
    assert_eq!((cut.master.priority(), cut.parts[0].flags.blend()), (10, 6));
    let fall = get("fall");
    assert!(fall.flags.has(Flags::ENFORCE_ALL | Flags::ALIGN_WITH_GROUND | Flags::LOCK_CAMERA));
    assert_eq!((fall.master.priority(), fall.parts[0].offset), (95, 0.5));
    assert!((fall.parts[0].sounds[0] - 0.9).abs() < 0.01 && fall.parts[0].sounds[1] == 0.0);
}

#[test]
fn an_action_gives_way_only_to_what_is_as_important() {
    let mut one = One::new();
    assert!(one.start("run_forward") && one.start("stand") && one.start("ready_cut"));
    assert!(!one.start("stand") && !one.start("run_forward"));
    // He holds it ready, for as long as he likes.
    one.go(2.0);
    assert_eq!((one.now(), one.channel.progress), ("ready_cut", 1.0));
    assert!(!one.start("ready_cut") && one.start("release_cut"));
    one.go(0.1);
    assert!(one.start("cancel") && one.start("strike") && !one.start("release_cut"));
    // Another hit begins it anew, and nothing follows a death.
    one.go(0.2);
    assert!(one.start("strike") && one.channel.progress == 0.0);
    assert!(one.start("fall") && !one.start("strike") && !one.start("fall"));
    one.go(9.0);
    assert!(one.now() == "fall" && !one.start("stand"));
    let forced = Start { forced: true, ..Start::default() };
    assert!(one.start_so("stand", &forced) && one.now() == "stand");
}

#[test]
fn only_who_has_come_to_the_end_of_what_he_does_is_at_rest() {
    let mut one = One::new();
    let nothing = one.channel.rests();
    assert!(nothing.is_some());
    one.start("fall");
    assert_eq!((one.channel.rests(), one.go(0.5), one.channel.rests()), (None, [0, 0, 0], None));
    // What was there before has to be gone from the pose as well.
    one.go(4.0);
    let lies = one.channel.rests();
    assert!(lies.is_some() && lies != nothing);
    one.go(5.0);
    assert_eq!(one.channel.rests(), lies);
    // Whoever walks never is.
    let mut other = One::new();
    other.start("run_forward");
    other.go(3.0);
    assert_eq!(other.channel.rests(), None);
}

#[test]
fn what_runs_once_leaves_the_channel_or_goes_on_to_the_next() {
    let mut one = One::new();
    one.start("strike");
    assert_eq!(one.go(0.5), [0, 1, 0]);
    assert_eq!((one.go(0.1), one.now()), ([0, 0, 1], ""));
    one.start("jump");
    one.go(1.1);
    // In the air it goes round and round until he lands.
    assert_eq!(one.now(), "jump_loop");
    assert_eq!((one.go(3.0), one.now()), ([0, 0, 0], "jump_loop"));
    assert!(!one.start("run_forward") && one.start("jump_end"));
    one.start_so("release_cut", &Start { forced: true, ..Start::default() });
    one.go(0.7);
    assert!(one.now() == "release_cut_continue" && (0.2..0.3).contains(&one.channel.progress));
}

#[test]
fn a_movement_comes_in_as_slowly_as_its_flags_say() {
    let comes = |before: &str, name: &str, speed: f32| {
        let mut one = One::new();
        one.start(before);
        one.start_so(name, &Start { speed, ..Start::default() });
        let steps = (0..).take_while(|_| {
            one.go(STEP);
            one.channel.share() < 1.0
        });
        steps.count() as f32 * STEP
    };
    let near =
        |own: f32, wanted: f32| assert!((own - wanted).abs() < 2.0 * STEP, "{own}, not {wanted}");
    // `arf_blend_in_6` takes 0.6 seconds, and with a faster weapon less.
    near(comes("stand", "ready_cut", 1.0), 0.61);
    near(comes("stand", "ready_cut", 2.0), 0.31);
    // Without such a flag it takes 1.5 seconds.
    near(comes("run_forward", "stand", 1.0), 1.51);
}

#[test]
fn a_faster_weapon_takes_less_time() {
    let mut one = One::new();
    one.start_so("release_cut", &Start { speed: 1.2, ..Start::default() });
    one.go(0.25);
    assert!((one.channel.progress - 0.5).abs() < 0.04, "{}", one.channel.progress);
}

#[test]
fn legs_go_with_their_round_and_make_their_sounds() {
    let mut one = One::new();
    one.start("run_forward");
    let mut steps = 0;
    for n in 0..240 {
        one.paces.walk = (n as f32 / 48.0).fract();
        steps += usize::from(one.channel.advance(&one.actions, &one.paces, STEP).steps);
        // This one is 0.4 of a round ahead.
        assert_eq!(one.channel.progress, (one.paces.walk + 0.4).fract());
    }
    // Two for each round.
    assert_eq!(steps, 10);
    // One that goes backwards runs its frames the other way.
    one.paces.walk = 0.25;
    let frame = |one: &mut One| {
        one.channel.advance(&one.actions, &one.paces, STEP);
        let (_, part) = one.channel.running(&one.actions).unwrap();
        one.channel.frame(part)
    };
    assert!((frame(&mut one) - 0.65 * 24.0).abs() < 0.01);
    one.start("walk_backward");
    assert!((frame(&mut one) - 8.0).abs() < 0.01);
}

#[test]
fn what_he_holds_decides_which_part_runs() {
    let mut one = One::new();
    let held = Held { two_handed_blade: true, lance: false };
    one.start_so("stand", &Start { held, choice: 5, ..Start::default() });
    assert_eq!(one.channel.part(), 1);
    one.channel.stop();
    one.start_so("stand", &Start { choice: 5, ..Start::default() });
    assert_eq!(one.channel.part(), 0);
    // There is none for a lance.
    one.channel.stop();
    let held = Held { two_handed_blade: false, lance: true };
    one.start_so("stand", &Start { held, choice: 5, ..Start::default() });
    assert_eq!(one.channel.part(), 0);
}

#[test]
fn a_script_puts_somebody_anywhere_in_an_action() {
    let mut one = One::new();
    one.start("strike");
    one.channel.jump(0.9);
    one.go(0.1);
    assert_eq!(one.now(), "");
    one.start("fall");
    one.go(2.0);
    one.channel.jump(0.0);
    one.go(0.5);
    assert!((one.channel.progress - 0.5).abs() < 0.02);
}

/// People have twenty bones: the first one, and then legs, spine, thorax, head and arms. These stand above
/// each other.
fn bones() -> Skeleton {
    let bone = |n: usize| assets::Bone {
        name: format!("bone {n}"),
        parent: match n {
            0 => None,
            1 | 4 | 7 => Some(0),
            10 | 15 => Some(8),
            n => Some(n - 1),
        },
        axes: Mat3::IDENTITY.to_cols_array(),
        position: [0.0, 0.0, 0.1],
    };
    Skeleton::new(&assets::Skeleton::new("skel_human".into(), (0..20).map(bone).collect()).unwrap())
}

#[test]
fn the_upper_body_goes_up_and_down_with_the_look() {
    let actions = actions();
    let start = |name: &str| {
        let mut channel = Channel::default();
        // Nothing of the pose before is left after a moment.
        let start = Start { blend: 0.0, ..Start::default() };
        channel.start(&actions, actions.find(name).unwrap(), &start);
        channel.advance(&actions, &Paces::default(), 2.0 * STEP);
        channel
    };
    // The clips are not there, so the bones stay as they are at rest.
    let places = |upper: &str, up: f32| -> Vec<Affine3A> {
        let skeleton = bones();
        let mut pose = skeleton.rest();
        let channels = [start("run_forward"), start(upper)];
        skeleton.pose(&actions, &Clips::default(), &channels, Vec2::new(0.0, up), &mut pose);
        skeleton.places(&pose)
    };
    let ahead = |place: &Affine3A| place.transform_vector3(Vec3::Y);
    let cut = places("ready_cut", 0.6);
    // The legs stay, half of it is in the spine, and all of it in the thorax and whatever hangs on it.
    assert!((ahead(&cut[3]) - Vec3::Y).length() < 1e-5);
    for (bone, up) in [(7, 0.3f32), (8, 0.6), (9, 0.6), (19, 0.6)] {
        let wanted = Vec3::new(0.0, up.cos(), up.sin());
        assert!((ahead(&cut[bone]) - wanted).length() < 1e-5, "{bone}: {}", ahead(&cut[bone]));
    }
    assert!((ahead(&places("strike", 0.6)[19]) - Vec3::Y).length() < 1e-5);
}
