//! What the player does on the screens of a module, as events: the pointer, the mouse and letters.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Module, Play, Recording, World};
use openwarband_screens::{Blending, Font, Shape, ShapeCorner, Shelf};
use small::Module as Small;
use std::rc::Rc;
use support::{Folder, key, steps};

/// Every mesh is 100 units wide and high, and only `A` is in the font.
#[derive(Debug)]
struct Squares(Font);

impl Shelf for Squares {
    fn font(&self) -> &Font {
        &self.0
    }

    fn mesh(&self, _: i64) -> Rc<[Shape]> {
        let corners = [[0.0, 0.0], [0.1, 0.0], [0.1, 0.1], [0.0, 0.0], [0.1, 0.1], [0.0, 0.1]];
        let corner = |[x, y]: [f32; 2]| ShapeCorner { place: [x, y, 0.0], ..Default::default() };
        [Shape { corners: corners.map(corner).to_vec(), ..Shape::default() }].into()
    }

    fn named(&self, _: &str) -> Rc<[Shape]> {
        self.mesh(0)
    }

    fn material(&self, _: &str) -> (Blending, i8) {
        (Blending::Over, 0)
    }
}

/// A module with the presentations that the engine opens by itself. The one for custom battles has a box to type
/// into at 500, 300 and a button at 700, 300, which closes it.
fn module() -> Small {
    let load = "set_fixed_point_multiplier 1000\ncreate_simple_text_box_overlay $box\n\
        position_set_x 1 500\nposition_set_y 1 300\noverlay_set_position $box 1\n\
        create_image_button_overlay $button 1 1\nposition_set_x 1 700\n\
        overlay_set_position $button 1";
    let change = "store_trigger_param_1 :part\ntry_begin\neq :part $button\n\
        presentation_set_duration 0\nelse_try\nstr_store_string_reg s5 s0\ntry_end";
    Small::default()
        .script("game_start", "assign $begun 1")
        .script("game_quick_start", "assign $quick 1")
        .script("load", load)
        .script("change", change)
        .file("presentations.txt", |module| {
            let [load, change] = ["load", "change"].map(|name| module.operations(name));
            format!(
                "presentationsfile version 1\n 3\nprsnt_credits 1 0 0\n\nprsnt_banners 0 0 0\n\n\
                 prsnt_battle 0 0 2\n-60.000000 {load}\n-62.000000 {change}\n\n"
            )
        })
}

fn font() -> Font {
    Font::read(
        "<FontData width=\"100\" height=\"100\" font_size=\"20\">\
         <character code=\"65\" u=\"10\" v=\"20\" w=\"20\" h=\"30\" postshift=\"10\" />",
    )
    .unwrap()
}

/// A game that begins with the main menu, after its first two steps.
fn game(folder: &Folder) -> Play {
    module().write(&folder.0.join("modules/Small"));
    let mut module = Module::open(&folder.0.join("modules/Small")).unwrap();
    module.first_menu = true;
    module.shelf = Some(Rc::new(Squares(font())));
    // The main menu is touched where its letters are.
    let words = ["ui_start_a_new_game", "ui_custom_battle", "ui_exit_to_windows"];
    let words = words.map(|name| (name.to_owned(), "A".to_owned()));
    module.machine.words = words.into_iter().collect();
    let host = Host::with_world(folder.options(), |world: &mut World| world.enter(module));
    let mut play = Play::new(host.unwrap());
    play.record();
    let now = play.clock().now();
    play.input.moved(key("window"), [1600.0, 900.0], now);
    steps(&mut play, 2);
    play
}

/// Clicks at a place, and lets the module do what follows.
fn click(play: &mut Play, place: [f64; 2]) {
    let now = play.clock().now();
    play.input.moved(key("pointer"), place, now);
    play.input.press(key("mouse_left"), now);
    steps(play, 1);
    let now = play.clock().now();
    play.input.release(key("mouse_left"), now);
    steps(play, 3);
}

/// Where a line of the main menu is, from 0. The window has the proportions of its picture.
fn line(number: usize) -> [f64; 2] {
    [145.0, 470.9 - 40.0 * number as f64 + 10.0]
}

fn global(play: &Play, name: &str) -> i64 {
    let world = play.plugins.world();
    let machine = &world.module.as_ref().unwrap().machine;
    let place = machine.data().names.globals.iter().position(|own| own == name).unwrap();
    machine.state.globals[place]
}

#[test]
fn a_campaign_begins_when_the_player_wants_one() {
    let folder = Folder::new("screens-campaign");
    let mut play = game(&folder);
    assert_eq!(global(&play, "begun"), 0);
    assert!(play.plugins.world().wants_pointer());
    click(&mut play, line(1));
    assert_eq!(global(&play, "begun"), 1);
    assert!(!play.plugins.world().wants_pointer());
}

#[test]
fn a_custom_battle_opens_its_screen_and_leads_back_to_the_main_menu() {
    let folder = Folder::new("screens-battle");
    let mut play = game(&folder);
    let shown = |play: &Play| -> Vec<i64> {
        let world = play.plugins.world();
        let screens = world.module.as_ref().unwrap().machine.screens.screens();
        screens.iter().map(|screen| screen.presentation).collect()
    };
    let first = shown(&play);
    click(&mut play, line(4));
    assert_eq!((shown(&play), global(&play, "quick")), (vec![2], 1));
    click(&mut play, [750.0, 350.0]);
    assert_eq!(shown(&play), first);
    // What it has done to the campaign is gone with the next one.
    click(&mut play, line(1));
    assert_eq!([global(&play, "begun"), global(&play, "quick")], [1, 0]);
}

#[test]
fn what_is_typed_comes_to_the_script_and_plays_again_from_a_recording() {
    let folder = Folder::new("screens-typed");
    let mut play = game(&folder);
    click(&mut play, line(4));
    click(&mut play, [510.0, 310.0]);
    for letter in "战AA\u{8}".chars() {
        let now = play.clock().now();
        play.input.moved(key("letter"), [f64::from(u32::from(letter)), 0.0], now);
    }
    steps(&mut play, 2);
    let typed = |play: &Play| {
        play.plugins.world().module.as_ref().unwrap().machine.state.strings[5].clone()
    };
    assert_eq!(typed(&play), "战A");
    let recording = Recording::parse(&play.recording().unwrap().text()).unwrap();
    let mut again = game(&folder);
    again.replay(&recording);
    steps(&mut again, 12);
    assert_eq!(typed(&again), "战A");
}

/// The texts on the main menu, and what has gone wrong with its files.
fn first_menu(play: &mut Play) -> (Vec<String>, Vec<String>) {
    play.plugins.refresh();
    steps(play, 1);
    let problems = play.plugins.problems();
    let world = play.plugins.world();
    let screens = world.module.as_ref().unwrap().machine.screens.screens();
    let texts = screens[0].parts().iter().map(|part| part.text.clone()).collect();
    (texts, problems.iter().map(ToString::to_string).collect())
}

#[test]
fn a_module_has_a_screen_of_its_own_until_its_file_is_gone_or_wrong() {
    let folder = Folder::new("screens-own");
    let mut play = game(&folder);
    let original = first_menu(&mut play);
    let file = "modules/Small/screens/main_menu.lua";
    folder.write(file, "return { { \"text\", text = \"Mine\" } }");
    assert_eq!(first_menu(&mut play), (vec!["Mine".to_owned()], vec![]));
    folder.write(file, "return {\n{ \"text\", txt = \"Not mine\" } }");
    let (texts, problems) = first_menu(&mut play);
    assert_eq!(texts, original.0);
    assert!(problems[0].contains("Small/screens/main_menu.lua:2"), "{problems:?}");
    std::fs::remove_file(folder.0.join(file)).unwrap();
    assert_eq!(first_menu(&mut play), original);
}

#[test]
fn a_module_has_controls_of_its_own() {
    let folder = Folder::new("screens-controls");
    let mut play = game(&folder);
    let controls = |play: &Play| {
        let world = play.plugins.world();
        world.module.as_ref().unwrap().machine.screens.controls.clone()
    };
    let original = controls(&play);
    let file = "modules/Small/screens/controls.lua";
    folder
        .write(file, "return { slider = { { \"picture\", mesh = \"mine\", touch = \"track\" } } }");
    assert_eq!(first_menu(&mut play).1, Vec::<String>::new());
    assert_ne!(controls(&play), original);
    folder.write(file, "return { slidr = {} }");
    assert!(first_menu(&mut play).1[0].contains("Small/screens/controls.lua:1"));
    assert_eq!(controls(&play), original);
}

#[test]
fn a_plugin_changes_one_part_and_leaves_the_others() {
    let folder = Folder::new("screens-change");
    folder.write("a/main.lua", "");
    folder.write(
        "a/changes/main_menu.lua",
        "return { { before = \"lines\", { \"text\", text = \"New\" } } }",
    );
    let mut play = game(&folder);
    let (texts, problems) = first_menu(&mut play);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((&*texts[0], &*texts[1], texts.len()), ("main_menu_nord", "New", 10));
}

#[test]
fn the_player_can_leave_the_game() {
    let folder = Folder::new("screens-leave");
    let mut play = game(&folder);
    click(&mut play, line(7));
    assert!(play.plugins.world().module.as_ref().unwrap().quits);
}
