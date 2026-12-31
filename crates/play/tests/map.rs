//! The player on the map of a small module: he points, clicks, turns the view and waits.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Module, Play, Recording, View, World};
use openwarband_script::Aim;
use small::Module as Small;
use support::{Folder, key, steps};

/// A wide plain, on which parties keep still, and the player sees the nearest two.
fn plain() -> Small {
    let map =
        "4\n-500 -500 0\n500 -500 0\n500 500 0\n-500 500 0\n2\n3 0 3  0 1 2 \n3 0 3  0 2 3 \n";
    let small = Small::default().file("map.txt", |_| map.into());
    small.file("module.ini", |_| "seeing_range = 20\ntime_multiplier = 0.25\n".into())
}

/// A campaign after its first two steps, seen in a window that is as wide as it is high.
fn begin(folder: &Folder, module: &Small) -> Play {
    module.write(&folder.0.join("modules/Small"));
    let module = Module::open(&folder.0.join("modules/Small")).unwrap();
    let host = Host::with_world(folder.options(), |world: &mut World| world.enter(module));
    let mut play = Play::new(host.unwrap());
    play.record();
    let now = play.clock().now();
    play.input.moved(key("window"), [800.0, 800.0], now);
    steps(&mut play, 2);
    play
}

fn point(play: &mut Play, place: [f64; 2]) {
    let now = play.clock().now();
    play.input.moved(key("pointer"), place, now);
    steps(play, 1);
}

fn hold(play: &mut Play, name: &str, count: u64) {
    play.input.press(key(name), play.clock().now());
    steps(play, count);
    play.input.release(key(name), play.clock().now());
    steps(play, 1);
}

/// Waits for more than a quarter of an hour, after which he sees who is near.
fn look_around(play: &mut Play) {
    hold(play, "space", 70);
}

/// Turns the wheel so many notches up, or down if there are fewer than none, and waits until the view is there.
fn wheel(play: &mut Play, notches: i32) {
    for _ in 0..notches.abs() {
        play.input.moved(key("wheel"), [0.0, notches.signum().into()], play.clock().now());
        steps(play, 1);
    }
    steps(play, 120);
}

/// Presses the left button and lets it go, which is when the click counts.
fn click(play: &mut Play) {
    play.input.press(key("mouse_left"), play.clock().now());
    steps(play, 1);
    play.input.release(key("mouse_left"), play.clock().now());
    steps(play, 1);
}

fn aim(play: &Play) -> Option<Aim> {
    play.plugins.world().module.as_ref().unwrap().machine.state.campaign.aim
}

fn hours(play: &Play) -> f64 {
    play.plugins.world().module.as_ref().unwrap().machine.state.campaign.hours
}

fn place(play: &Play) -> [f32; 3] {
    let world = play.plugins.world();
    world.module.as_ref().unwrap().machine.state.campaign.parties[0].place
}

fn view(play: &Play) -> View {
    play.plugins.world().view()
}

/// Where a place of the plain is in the window: 1000 from left to right, and 750 from below.
fn seen_at(view: &View, x: f64, y: f64) -> [f64; 2] {
    let forward = view.forward();
    let right = glam::DVec3::new(view.yaw.cos(), view.yaw.sin(), 0.0);
    let way = glam::DVec3::new(x, y, 0.0) - view.place;
    let half = (view.fov / 2.0).tan() * way.dot(forward);
    let up = right.cross(forward);
    [500.0 + 500.0 * way.dot(right) / half, 375.0 + 375.0 * way.dot(up) / half]
}

#[test]
fn a_click_on_the_ground_sends_the_party_there() {
    let folder = Folder::new("map-ground");
    let mut play = begin(&folder, &plain());
    assert!(play.plugins.world().wants_pointer());
    let to = seen_at(&view(&play), 4.0, 3.0);
    point(&mut play, to);
    click(&mut play);
    let Some(Aim::Place([x, y])) = aim(&play) else { panic!("{:?}", aim(&play)) };
    assert!((x - 4.0).abs() < 0.05 && (y - 3.0).abs() < 0.05, "{x} {y}");
    steps(&mut play, 60 * 20);
    let [x, y, _] = place(&play);
    assert!((x - 4.0).hypot(y - 3.0) < 0.7 && aim(&play).is_none(), "{x} {y}");
    // The view has gone along. It looks at a place above him, or near that.
    let view = view(&play);
    let to = glam::DVec3::new(f64::from(x), f64::from(y), 1.0) - view.place;
    assert!(to.normalize().dot(view.forward()) > 0.998, "{to:?}");
}

#[test]
fn a_click_on_a_party_sends_him_after_it() {
    let folder = Folder::new("map-party");
    let mut play = begin(&folder, &plain());
    look_around(&mut play);
    wheel(&mut play, -20);
    // The party with the number 3 stands 7.4 units to the south.
    let to = seen_at(&view(&play), 0.0, -7.2);
    point(&mut play, to);
    assert_eq!(play.plugins.world().overlook.points_at(), Some(Aim::Party(3)));
    click(&mut play);
    assert_eq!(aim(&play), Some(Aim::Party(3)));
}

#[test]
fn nothing_below_a_menu_can_be_clicked() {
    let folder = Folder::new("map-menu");
    let module = plain()
        .script("game_event_party_encounter", "jump_to_menu 0")
        .script("leave", "change_screen_return")
        .file("menus.txt", |module| {
            let leave = module.operations("leave");
            format!(
                "menusfile version 1\n 1\nmenu_met 0 met none 0  1\n mno_go  0   Go.  {leave}  . \n"
            )
        });
    let mut play = begin(&folder, &module);
    // The campaign begins with its first menu.
    let choose = |play: &mut Play| {
        let mut world = play.plugins.world_mut();
        assert!(world.module.as_mut().unwrap().machine.choose(0));
    };
    choose(&mut play);
    look_around(&mut play);
    wheel(&mut play, -20);
    let to = seen_at(&view(&play), 0.0, -7.2);
    point(&mut play, to);
    click(&mut play);
    assert_eq!(aim(&play), Some(Aim::Party(3)));
    steps(&mut play, 60 * 20);
    assert_eq!(aim(&play), None);
    click(&mut play);
    assert_eq!((aim(&play), play.plugins.world().overlook.points_at()), (None, None));
    choose(&mut play);
    steps(&mut play, 2);
    click(&mut play);
    assert!(aim(&play).is_some());
}

#[test]
fn time_passes_while_he_waits_and_faster_if_he_hurries() {
    let folder = Folder::new("map-waits");
    let mut play = begin(&folder, &plain());
    steps(&mut play, 60);
    assert_eq!(hours(&play), 0.0);
    // Four seconds are an hour.
    hold(&mut play, "space", 240);
    let waited = hours(&play);
    assert!((waited - 1.0).abs() < 0.02, "{waited}");
    play.input.press(key("left_ctrl"), play.clock().now());
    hold(&mut play, "space", 240);
    let hurried = hours(&play) - waited;
    assert!((hurried - 10.0).abs() < 0.2, "{hurried}");
}

#[test]
fn the_view_turns_comes_nearer_and_goes_no_farther_than_the_module_lets_it() {
    let folder = Folder::new("map-view");
    let limits = "map_min_x = -3\nmap_max_x = 5\nmap_max_distance = 40\n";
    let mut play = begin(&folder, &plain().file("module.ini", |_| limits.into()));
    let begun = view(&play);
    play.input.press(key("mouse_right"), play.clock().now());
    steps(&mut play, 1);
    point(&mut play, [600.0, 375.0]);
    play.input.release(key("mouse_right"), play.clock().now());
    steps(&mut play, 120);
    // A tenth of the width, which is 80 points. It goes on for a while, and loses 9.8 of its speed in a second.
    let turned = begun.yaw - view(&play).yaw;
    let wanted = 80.0 * (4.0 * 0.5f64).exp() * 0.03 / 60.0 * 10.0 / 9.8;
    assert!((turned - wanted).abs() < 1e-4, "{turned} {wanted}");
    let distance = |play: &Play| play.plugins.world().overlook.distance();
    wheel(&mut play, -30);
    assert!((distance(&play) - 40.0).abs() < 1e-9);
    wheel(&mut play, 30);
    assert!((distance(&play) - 3.5).abs() < 1e-9);
    // Turned back to the north, it goes to the east until the map ends.
    play.input.press(key("mouse_right"), play.clock().now());
    steps(&mut play, 1);
    point(&mut play, [500.0, 375.0]);
    play.input.release(key("mouse_right"), play.clock().now());
    steps(&mut play, 120);
    hold(&mut play, "d", 600);
    let end = seen_at(&view(&play), 5.0, 0.0);
    assert!((end[0] - 500.0).abs() < 0.5, "{end:?}");
}

#[test]
fn the_view_looks_straight_down_from_far_away() {
    let folder = Folder::new("map-above");
    let mut play = begin(&folder, &plain());
    let begun = view(&play);
    assert!((begun.pitch + 0.23 + 0.014 * 5.0).abs() < 1e-9, "{begun:?}");
    wheel(&mut play, -30);
    let above = view(&play);
    assert!((above.pitch + std::f64::consts::FRAC_PI_2).abs() < 1e-6, "{above:?}");
    // He is still in the middle of the picture, below the eye.
    assert!((above.place - glam::DVec3::new(0.0, 0.0, 176.0)).length() < 1e-3, "{above:?}");
}

#[test]
fn what_he_does_on_the_map_can_be_played_again() {
    let folder = Folder::new("map-again");
    let module = plain();
    let mut play = begin(&folder, &module);
    let to = seen_at(&view(&play), -6.0, 5.0);
    point(&mut play, to);
    hold(&mut play, "mouse_left", 90);
    hold(&mut play, "w", 30);
    play.input.moved(key("wheel"), [0.0, 2.0], play.clock().now());
    hold(&mut play, "space", 30);
    let recording: Recording = play.recording().unwrap();
    let mut again = begin_with(&folder, &recording);
    for frame in &recording.frames {
        again.frame(*frame);
    }
    assert_eq!(again.recording().unwrap().results, recording.results);
    assert_eq!((place(&again), view(&again)), (place(&play), view(&play)));
}

fn begin_with(folder: &Folder, recording: &Recording) -> Play {
    let module = Module::open(&folder.0.join("modules/Small")).unwrap();
    let host = Host::with_world(folder.options(), |world: &mut World| world.enter(module));
    let mut play = Play::new(host.unwrap());
    play.record();
    play.replay(recording);
    play
}
