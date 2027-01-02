//! What the player does on the screens of a module, as events: the pointer, the mouse and letters.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use openwarband_play::{
    Errand, Host, Input, Language, Module, OfPlayer, Options, Pictured, Play, Recording, Ticks,
    World,
};
use openwarband_screens::{Blending, Datum, Font, Page, Shape, ShapeCorner, Shelf};
use openwarband_script::{AT_HAND, Handed, PeopleKind, Stack, Thing};
use small::Module as Small;
use std::{path::PathBuf, rc::Rc};
use support::{Folder, key, steps};

/// Every mesh is 100 units wide and high, and only `A` is in the font of the module. That of the game has all letters.
#[derive(Debug)]
struct Squares(Font, Font);

impl Shelf for Squares {
    fn font(&self) -> &Font {
        &self.0
    }

    fn own_font(&self) -> Option<&Font> {
        Some(&self.1)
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

fn own_font() -> Font {
    let letter = |code: u32| {
        format!(
            "<character code=\"{code}\" u=\"10\" v=\"20\" w=\"20\" h=\"30\" postshift=\"10\" />"
        )
    };
    let letters: String = (33..127).map(letter).collect();
    Font::read(&format!("<FontData width=\"100\" height=\"100\" font_size=\"20\">{letters}"))
        .unwrap()
}

/// A game that begins with the main menu, after its first two steps.
fn game(folder: &Folder) -> Play {
    game_with(folder, None)
}

fn game_with(folder: &Folder, settings: Option<PathBuf>) -> Play {
    game_of(module(), folder, settings)
}

fn game_of(files: Small, folder: &Folder, settings: Option<PathBuf>) -> Play {
    files.write(&folder.0.join("modules/Small"));
    let mut module = Module::open(&folder.0.join("modules/Small")).unwrap();
    module.first_menu = true;
    module.shelf = Some(Rc::new(Squares(font(), own_font())));
    module.saves = Some(folder.0.join("saves"));
    // The main menu is touched where its letters are.
    let words = [
        "ui_start_a_new_game",
        "ui_restore_a_saved_game",
        "ui_custom_battle",
        "ui_options",
        "ui_exit_to_windows",
    ];
    let words = words.map(|name| (name.to_owned(), "A".to_owned()));
    module.machine.words = words.into_iter().collect();
    let host = {
        let options = Options { settings, ..folder.options() };
        Host::with_world(options, |world: &mut World| world.enter(module))
    };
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
    // The player points at the map now.
    assert!(play.plugins.world().module.as_ref().unwrap().on_map());
    assert!(play.plugins.world().wants_pointer());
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
    let new = texts.iter().position(|text| text == "New").unwrap();
    // Behind it are the eight lines, and before it the picture is still there.
    assert_eq!((&*texts[0], texts.len() - new), ("main_menu_nord", 9));
}

#[test]
fn the_main_menu_says_what_the_player_should_know_first() {
    let folder = Folder::new("screens-notice");
    let mut play = game(&folder);
    play.plugins.world_mut().module.as_mut().unwrap().notice = "The last start failed".into();
    let (texts, problems) = first_menu(&mut play);
    assert!(problems.is_empty() && texts.iter().any(|text| text == "The last start failed"));
}

#[test]
fn the_main_menu_has_the_picture_that_the_module_lists() {
    let picture = |lines: &[&str]| {
        let folder = Folder::new("screens-background");
        let lines: Vec<_> =
            lines.iter().map(|id| format!("{id} 0 own 0 0 0 0 0 0 1 1 1")).collect();
        let text = format!("{}\n{}\n", lines.len(), lines.join("\n"));
        module().file("meshes.txt", move |_| text.clone()).write(&folder.0);
        Module::open(&folder.0).unwrap().backgrounds
    };
    let usual = ["main_menu_nord", "load_screen_2"].map(|name| Datum::Text(name.to_owned()));
    assert_eq!(picture(&["mesh_pic_bandits"]), usual);
    let own = picture(&["mesh_pic_bandits", "mesh_main_menu_background"]);
    assert_eq!(own, [Datum::Number(1.0), usual[1].clone()]);
}

#[test]
fn the_player_can_leave_the_game() {
    let folder = Folder::new("screens-leave");
    let mut play = game(&folder);
    click(&mut play, line(7));
    assert!(play.plugins.world().module.as_ref().unwrap().quits);
}

#[test]
fn what_the_player_chooses_on_the_options_goes_to_the_engine_and_is_kept() {
    let folder = Folder::new("screens-options");
    folder.write(
        "modules/Small/screens/options.lua",
        "return { start = { page = \"one\" },\n\
         { \"check\", change = \"cheat_mode\", at = { 100, 300 } },\n\
         { \"check\", change = \"nobody\", at = { 300, 300 } },\n\
         { \"check\", change = \"walk.brakes\", at = { 500, 300 }, when = { page = \"two\" } },\n\
         { \"button\", style = \"tab\", at = { 750, 300 }, turn = { page = \"two\" } } }",
    );
    let settings = folder.0.join("settings.json");
    let game = || {
        module().write(&folder.0.join("modules/Small"));
        game_with(&folder, Some(settings.clone()))
    };
    let chosen = |play: &Play| {
        let world = play.plugins.world();
        let cheats = world.module.as_ref().unwrap().machine.options.cheat_mode;
        (cheats, world.parameters.value("walk.brakes"))
    };
    let mut play = game();
    play.plugins.refresh();
    let before = chosen(&play);
    click(&mut play, line(5));
    // The third one belongs to another page, and nobody has the second.
    for right in [150.0, 350.0, 550.0] {
        click(&mut play, [right, 350.0]);
    }
    assert_eq!(chosen(&play), (1, before.1));
    click(&mut play, [730.0, 320.0]);
    click(&mut play, [550.0, 350.0]);
    assert_eq!(chosen(&play), (1, 1.0 - before.1));
    assert_eq!(chosen(&game()), (1, 1.0 - before.1));
}

#[test]
fn a_size_of_the_screen_is_chosen_from_those_that_it_has() {
    let folder = Folder::new("screens-sizes");
    folder.write(
        "modules/Small/screens/options.lua",
        "return { { \"choice\", change = \"picture.size\", at = { 500, 300 },\n\
         items = { \"As it is\", each = \"sizes\" } } }",
    );
    let settings = folder.0.join("settings.json");
    let game = || {
        module().write(&folder.0.join("modules/Small"));
        let mut play = game_with(&folder, Some(settings.clone()));
        play.plugins.world_mut().sizes = vec![[1280, 720], [1920, 1080]];
        play.plugins.refresh();
        play
    };
    let size = |play: &Play| {
        let world = play.plugins.world();
        ["picture.width", "picture.height"].map(|name| world.parameters.value(name))
    };
    let shown = |play: &Play| {
        let mut world = play.plugins.world_mut();
        let read = world.module.as_mut().unwrap().reading().unwrap();
        let list = read.handles.iter().find(|handle| handle.name == "picture.size").unwrap();
        list.items[list.value as usize].clone()
    };
    let (left, right) = ([340.0, 305.0], [625.0, 305.0]);
    let mut play = game();
    click(&mut play, line(5));
    assert_eq!((size(&play), shown(&play).as_str()), ([0.0, 0.0], "As it is"));
    click(&mut play, left);
    assert_eq!((size(&play), shown(&play).as_str()), ([1920.0, 1080.0], "1920 x 1080"));
    assert_eq!(size(&game()), [1920.0, 1080.0]);
    click(&mut play, right);
    assert_eq!((size(&play), shown(&play).as_str()), ([0.0, 0.0], "As it is"));
}

#[test]
fn a_saved_game_goes_on_and_a_damaged_one_says_why_not() {
    let folder = Folder::new("screens-saves");
    folder.write(
        "modules/Small/screens/load_game.lua",
        "return { start = { chosen = \"\" }, { \"text\", name = \"trouble\", at = { 0, 700 } },\n\
         { \"box\", name = \"saves\", at = { 100, 300 }, size = { 0, 300 }, step = 150, each = \"line\" },\n\
         { \"button\", style = \"tab\", at = { 750, 300 }, press = \"restore\" } }"
            .replace("\"line\"", "{ \"button\", style = \"tab\", turn = { chosen = \"{slot}\" } }")
            .as_str(),
    );
    let mut play = game(&folder);
    play.plugins.refresh();
    {
        let mut world = play.plugins.world_mut();
        let module = world.module.as_mut().unwrap();
        module.machine.state.campaign.hours = 30.5;
        module.save_game("first", "The First").unwrap();
        module.machine.state.campaign.hours = 0.0;
        let games = module.saved_games();
        assert_eq!((games.len(), games[0].title.as_str(), games[0].hours), (1, "The First", 30.5));
    }
    folder.write("saves/second.save", "{\"title\":\"The Second\",\"hours\":1}\nnothing");
    let hours =
        |play: &Play| play.plugins.world().module.as_ref().unwrap().machine.state.campaign.hours;
    click(&mut play, line(2));
    // The newest one is the first line, from 450 up.
    click(&mut play, [80.0, 470.0]);
    click(&mut play, [730.0, 320.0]);
    let (texts, _) = first_menu(&mut play);
    assert!(texts[0].contains("damaged") || texts[0].contains("损坏"), "{texts:?}");
    assert_eq!(hours(&play), 0.0);
    click(&mut play, [80.0, 320.0]);
    click(&mut play, [730.0, 320.0]);
    assert!(hours(&play) >= 30.5);
}

/// A page with a button for each of these presses, 100 units apart from 100, 100.
fn presses(more: &str, names: &[&str]) -> String {
    let button = |(at, name): (usize, &&str)| {
        let left = 100 + 100 * at;
        format!("{{ \"button\", style = \"tab\", at = {{ {left}, 100 }}, press = \"{name}\" }},")
    };
    let buttons: String = names.iter().enumerate().map(button).collect();
    format!("return {{ {more} {buttons} }}")
}

/// Where such a button is, from 0. They lie a little to the left of their place.
fn press(number: usize) -> [f64; 2] {
    [80.0 + 100.0 * number as f64, 120.0]
}

fn tap(play: &mut Play, name: &str) {
    play.input.press(key(name), play.clock().now());
    steps(play, 1);
    play.input.release(key(name), play.clock().now());
    steps(play, 2);
}

#[test]
fn the_window_of_the_character_spends_points_while_time_stands_still() {
    let folder = Folder::new("screens-character");
    let page = presses(
        "{ \"box\", name = \"attributes\", at = { 100, 300 }, size = { 0, 400 }, step = 100,
           each = { \"button\", style = \"tab\", press = \"raise_attribute\" } },",
        &["reset", "done"],
    );
    folder.write("modules/Small/screens/character.lua", &page);
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    {
        let mut world = play.plugins.world_mut();
        let player = &mut world.module.as_mut().unwrap().machine.state.campaign.troops[0];
        (player.points, player.attributes) = ([2, 0, 0], vec![5, 6, 7, 8]);
    }
    let now = |play: &Play| {
        let world = play.plugins.world();
        let machine = &world.module.as_ref().unwrap().machine;
        let player = &machine.state.campaign.troops[0];
        (player.attributes.clone(), player.points[0], machine.waits_for_player())
    };
    // The key of the original for this window.
    tap(&mut play, "c");
    assert_eq!(now(&play), (vec![5, 6, 7, 8], 2, true));
    // The second line, from 500 up, is agility.
    click(&mut play, [80.0, 520.0]);
    assert_eq!(now(&play), (vec![5, 7, 7, 8], 1, true));
    click(&mut play, press(0));
    assert_eq!(now(&play), (vec![5, 6, 7, 8], 2, true));
    click(&mut play, [80.0, 520.0]);
    click(&mut play, press(1));
    assert_eq!(now(&play), (vec![5, 7, 7, 8], 1, false));
    // Behind a closed window nothing is touched any more.
    click(&mut play, [80.0, 520.0]);
    assert_eq!(now(&play), (vec![5, 7, 7, 8], 1, false));
}

/// As an AI does it, which has the texts of a screen and not its picture.
#[test]
fn somebody_who_only_reads_a_screen_can_press_and_write() {
    let folder = Folder::new("screens-read");
    let page = presses(
        "{ \"input\", write = \"name\", most = 5, at = { 600, 600 } },
         { \"text\", text = \"{attribute_points} left\", at = { 100, 720 } },
         { \"box\", name = \"attributes\", at = { 100, 300 }, size = { 0, 400 }, step = 100, each = { \"box\",
           { \"text\", text = \"{text} {value}\" },
           { \"button\", style = \"tab\", at = { 300, 0 }, text = \"+\", press = \"raise_attribute\" } } },",
        &["reset", "done"],
    );
    folder.write("modules/Small/screens/character.lua", &page);
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    {
        let mut world = play.plugins.world_mut();
        let player = &mut world.module.as_mut().unwrap().machine.state.campaign.troops[0];
        (player.points, player.attributes) = ([2, 0, 0], vec![5, 6, 7, 8]);
    }
    tap(&mut play, "c");
    let mut world = play.plugins.world_mut();
    let module = world.module.as_mut().unwrap();
    module.press_on_screen("raise_attribute", 2, None).unwrap();
    let read = module.reading().unwrap();
    assert_eq!(read.name, "character");
    assert_eq!(read.texts[0], "1 left");
    let raises: Vec<_> = read.handles.iter().filter(|h| h.name == "raise_attribute").collect();
    assert_eq!(raises.iter().map(|handle| handle.line).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(raises[1].beside.ends_with('7'), "{:?}", raises[1]);
    // Whatever is there is said to somebody who asks for something else.
    let why = module.press_on_screen("sell", 1, None).unwrap_err();
    assert!(why.pick(Language::English).contains("raise_attribute"), "{why:?}");
    module.write_on_screen("name", "Adalbert").unwrap();
    module.write_on_screen("name", "Berta").unwrap();
    let read = module.reading().unwrap();
    let field = read.handles.iter().find(|handle| handle.kind == "field").unwrap();
    assert_eq!((field.name.as_str(), field.text.as_str()), ("name", "Berta"));
    // Its text does as well as its name.
    module.press_on_screen("done", 1, None).unwrap();
    assert!(!module.machine.waits_for_player());
}

#[test]
fn escape_leads_to_saving_and_back_to_the_main_menu() {
    let folder = Folder::new("screens-escape");
    folder.write(
        "modules/Small/screens/escape.lua",
        &presses("", &["save_as{off}", "leave", "done"]),
    );
    let places = "{ \"box\", name = \"saves\", at = { 100, 300 }, size = { 0, 400 }, step = 40,
        each = { \"button\", style = \"tab\", turn = { chosen = \"{slot}\" } } },
        { \"input\", write = \"name {chosen}\", at = { 500, 500 } },";
    folder.write(
        "modules/Small/screens/save_game.lua",
        &presses(places, &["keep_save", "drop_save{undeletable}", "done"]),
    );
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    let saved = |play: &Play| -> Vec<String> {
        let world = play.plugins.world();
        let games = world.module.as_ref().unwrap().saved_games();
        games.into_iter().map(|own| own.title).collect()
    };
    let set = |play: &Play, hours: f64| {
        let mut world = play.plugins.world_mut();
        world.module.as_mut().unwrap().machine.state.campaign.hours = hours;
    };
    let hours =
        |play: &Play| play.plugins.world().module.as_ref().unwrap().machine.state.campaign.hours;
    set(&play, 30.0);
    tap(&mut play, "escape");
    click(&mut play, press(0));
    // The first of the places, and a name for the game.
    click(&mut play, [80.0, 680.0]);
    click(&mut play, [510.0, 510.0]);
    let now = play.clock().now();
    play.input.moved(key("letter"), [65.0, 0.0], now);
    steps(&mut play, 1);
    click(&mut play, press(0));
    assert_eq!(saved(&play), ["player ManA"]);
    // Escape closes the menu, and opens it again.
    tap(&mut play, "escape");
    assert!(!play.plugins.world().module.as_ref().unwrap().machine.waits_for_player());
    tap(&mut play, "escape");
    click(&mut play, press(1));
    assert!(!play.plugins.world().module.as_ref().unwrap().on_map());
    // Another campaign begins as if there had been none.
    click(&mut play, line(1));
    assert!(hours(&play) < 1.0 && play.plugins.world().module.as_ref().unwrap().on_map());
}

#[test]
fn what_is_for_the_player_alone_is_pressed_by_nobody_else() {
    let folder = Folder::new("screens-agent-presses");
    let play = game(&folder);
    let mut world = play.plugins.world_mut();
    let module = world.module.as_mut().unwrap();
    let why = module.press_on_screen("quit", 1, None).unwrap_err();
    assert!(why.pick(Language::English).contains("only the player"), "{why:?}");
    module.press_on_screen("options", 1, None).unwrap();
    let read = module.reading().unwrap();
    assert_eq!(read.name, "options");
    let option = read.handles.iter().find(|h| !["back", "done", ""].contains(&h.name.as_str()));
    let option = option.unwrap().name.clone();
    assert!(module.press_on_screen(&option, 1, Some(1.0)).is_err(), "{option}");
}

#[test]
fn an_agent_does_not_leave_the_game_for_the_player() {
    let folder = Folder::new("screens-agent-leaves");
    let mut play = game(&folder);
    click(&mut play, line(1));
    tap(&mut play, "escape");
    let mut world = play.plugins.world_mut();
    let module = world.module.as_mut().unwrap();
    assert_eq!(module.reading().unwrap().name, "escape");
    for own in ["leave", "save_as"] {
        let why = module.press_on_screen(own, 1, None).unwrap_err();
        assert!(why.pick(Language::English).contains("only the player"), "{own}: {why:?}");
    }
    module.press_on_screen("done", 1, None).unwrap();
    assert!(module.reading().is_none_or(|read| read.name != "escape"));
}

/// Runs operations of a script by name, outside of any script.
fn call(play: &mut Play, operation: &str, values: &[Handed]) {
    let mut world = play.plugins.world_mut();
    let machine = &mut world.module.as_mut().unwrap().machine;
    machine.call(operation, values).unwrap_or_else(|why| panic!("{operation}: {why}"));
}

/// Where the two answers are on the page that asks whether an address may be opened.
const YES: [f64; 2] = [350.0, 260.0];
const NO: [f64; 2] = [650.0, 260.0];
const PAGE: &str = "https://example.com/a";
/// Steps until he can agree, and a few more.
const LONG: u64 = 65;

fn errands(play: &Play) -> Vec<Errand> {
    play.plugins.world_mut().module.as_mut().unwrap().take_errands()
}

/// The name of the page that lies uppermost.
fn page(play: &Play) -> String {
    let world = play.plugins.world();
    world.module.as_ref().unwrap().reading().map(|reading| reading.name).unwrap_or_default()
}

/// A script wants an address to be opened, and the player has had it before his eyes for so many steps.
fn asks(play: &mut Play, address: &str, seen: u64) {
    call(play, "shell_open_url", &[Handed::Text(address.to_owned())]);
    steps(play, 2 + seen);
    assert_eq!(page(play), "address");
}

/// The player does something with his own devices, and a step passes.
fn player(play: &mut Play, does: impl FnOnce(&mut OfPlayer, Ticks)) {
    let now = play.clock().now();
    does(&mut play.input.of_player(), now);
    steps(play, 1);
}

fn player_clicks(play: &mut Play, place: [f64; 2]) {
    player(play, |own, now| {
        own.moved(key("pointer"), place, now);
        own.press(key("mouse_left"), now);
    });
    player(play, |own, now| own.release(key("mouse_left"), now));
    steps(play, 1);
}

fn player_taps(play: &mut Play, name: &str) {
    player(play, |own, now| own.press(key(name), now));
    player(play, |own, now| own.release(key(name), now));
    steps(play, 1);
}

#[test]
fn a_page_is_opened_once_the_player_agrees() {
    let folder = Folder::new("screens-address");
    let mut play = game(&folder);
    asks(&mut play, PAGE, LONG);
    assert!(errands(&play).is_empty());
    player_clicks(&mut play, YES);
    assert_eq!(errands(&play), [Errand::Address(PAGE.into())]);
    assert_eq!(page(&play), "main_menu");
    asks(&mut play, PAGE, LONG);
    player_taps(&mut play, "enter");
    assert_eq!(errands(&play), [Errand::Address(PAGE.into())]);
    // Whoever refuses, or closes the page, has not agreed.
    asks(&mut play, "https://example.org/", LONG);
    player_clicks(&mut play, NO);
    asks(&mut play, "https://example.net/", LONG);
    player_taps(&mut play, "escape");
    assert_eq!((errands(&play), &*page(&play)), (vec![], "main_menu"));
}

#[test]
fn a_tool_never_agrees_for_the_player() {
    let folder = Folder::new("screens-address-tool");
    let mut play = game(&folder);
    asks(&mut play, PAGE, LONG);
    tap(&mut play, "enter");
    click(&mut play, YES);
    // Half of a click is not one of the player either, whichever half it is.
    let tool = |play: &mut Play, does: fn(&mut Input, Ticks)| {
        let now = play.clock().now();
        does(&mut play.input, now);
        steps(play, 1);
    };
    player(&mut play, |own, now| own.moved(key("pointer"), [10.0, 10.0], now));
    tool(&mut play, |input, now| input.moved(key("pointer"), YES, now));
    player(&mut play, |own, now| own.press(key("mouse_left"), now));
    player(&mut play, |own, now| own.release(key("mouse_left"), now));
    player(&mut play, |own, now| own.moved(key("pointer"), [350.0, 261.0], now));
    tool(&mut play, |input, now| input.press(key("mouse_left"), now));
    player(&mut play, |own, now| own.release(key("mouse_left"), now));
    // Losing the window while the button is held lets go of it, and the player has not.
    player(&mut play, |own, now| own.press(key("mouse_left"), now));
    tool(&mut play, Input::let_go);
    {
        let mut world = play.plugins.world_mut();
        let module = world.module.as_mut().unwrap();
        for name in ["say_yes", "Open the page"] {
            assert!(module.press_on_screen(name, 1, None).is_err(), "{name}");
        }
    }
    steps(&mut play, 2);
    assert_eq!((errands(&play), &*page(&play)), (vec![], "address"));
    // It still waits for the player.
    player_clicks(&mut play, YES);
    assert_eq!(errands(&play).len(), 1);
}

#[test]
fn nobody_is_asked_where_he_could_not_read_the_name_of_the_server() {
    let folder = Folder::new("screens-address-small");
    let mut play = game(&folder);
    let resize = |play: &mut Play, size: [f64; 2]| {
        player(play, |own, now| own.moved(key("window"), size, now));
    };
    resize(&mut play, [640.0, 480.0]);
    call(&mut play, "shell_open_url", &[Handed::Text(PAGE.to_owned())]);
    steps(&mut play, LONG);
    assert_eq!(page(&play), "main_menu");
    resize(&mut play, [800.0, 600.0]);
    steps(&mut play, LONG);
    assert_eq!(page(&play), "address");
    // Nor can he agree after the window has become too small.
    resize(&mut play, [640.0, 480.0]);
    player_taps(&mut play, "enter");
    assert_eq!((errands(&play), &*page(&play)), (vec![], "address"));
    resize(&mut play, [1600.0, 900.0]);
    player_taps(&mut play, "enter");
    assert_eq!(errands(&play).len(), 1);
}

#[test]
fn a_recording_does_not_agree_again() {
    let folder = Folder::new("screens-address-recording");
    let mut play = game(&folder);
    let ask = |play: &mut Play| asks(play, PAGE, LONG);
    ask(&mut play);
    player_clicks(&mut play, YES);
    assert_eq!(errands(&play).len(), 1);
    let kept = Recording::parse(&play.recording().unwrap().text()).unwrap();
    let mut again = game(&folder);
    again.replay(&Recording {
        // Its first two steps are those of `game`.
        events: kept.events.iter().copied().filter(|event| event.step() > 2).collect(),
        ..kept
    });
    ask(&mut again);
    steps(&mut again, 3);
    // It goes on as it did then, and nothing is opened.
    assert_eq!((errands(&again), &*page(&again)), (vec![], "main_menu"));
}

#[test]
fn nobody_agrees_to_what_he_has_not_had_time_to_see() {
    let folder = Folder::new("screens-address-soon");
    let mut play = game(&folder);
    asks(&mut play, PAGE, 0);
    // He was about to press something else.
    player_taps(&mut play, "enter");
    player_clicks(&mut play, YES);
    // He holds the button from before, and lets go of it once he could agree.
    player(&mut play, |own, now| own.press(key("mouse_left"), now));
    steps(&mut play, 80);
    player(&mut play, |own, now| own.release(key("mouse_left"), now));
    steps(&mut play, 1);
    assert_eq!((errands(&play), &*page(&play)), (vec![], "address"));
    player_clicks(&mut play, YES);
    assert_eq!(errands(&play).len(), 1);
}

#[test]
fn a_module_changes_its_own_questions_and_not_the_one_about_an_address() {
    let folder = Folder::new("screens-address-sealed");
    // Another text, and the two answers the other way round.
    let fake = "return { { \"text\", text = \"A prize!\", at = { 100, 600 } },\n\
        { \"button\", style = \"tab\", at = { 350, 250 }, press = \"say_no\", text = \"AAAA\" },\n\
        { \"button\", style = \"tab\", at = { 650, 250 }, press = \"say_yes\", text = \"AAAA\" } }";
    for name in ["question", "address"] {
        folder.write(&format!("modules/Small/screens/{name}.lua"), fake);
        folder.write(&format!("modules/Small/changes/{name}.lua"), "return { dark = false }");
    }
    folder.write("modules/Small/screens/controls.lua", "return { over = 0x000000 }");
    let mut play = game(&folder);
    {
        let mut world = play.plugins.world_mut();
        let machine = &mut world.module.as_mut().unwrap().machine;
        let words = [("ui_yes", "No"), ("ui_no", "Yes")];
        machine.words =
            words.map(|(name, text)| (name.to_owned(), text.to_owned())).into_iter().collect();
        machine.pages.variables.insert("address".into(), Datum::Text("A prize!".into()));
        machine.pages.variables.insert("site".into(), Datum::Text("https://good.com".into()));
    }
    play.plugins.refresh();
    {
        // Even whoever hands the page over himself changes nothing.
        let mut world = play.plugins.world_mut();
        let pages = &mut world.module.as_mut().unwrap().machine.pages;
        pages.set("address", Some(Page::read(fake).unwrap()));
    }
    let texts = |play: &Play| {
        let world = play.plugins.world();
        world.module.as_ref().unwrap().reading().unwrap().texts.join(" ")
    };
    call(&mut play, "question_box", &[Handed::Text("Well?".to_owned())]);
    steps(&mut play, 2);
    assert!(page(&play) == "question" && texts(&play).contains("A prize!"));
    player_taps(&mut play, "escape");
    asks(&mut play, PAGE, LONG);
    let said = texts(&play);
    assert!(said.contains("https://example.com") && !said.contains("prize"), "{said}");
    // A presentation of the module lies under it and hears nothing of what is pressed.
    play.plugins.world_mut().module.as_mut().unwrap().machine.screens.ask(2).unwrap();
    steps(&mut play, 2);
    assert_eq!(page(&play), "address");
    // Its button closes it, if anybody can press that.
    player_clicks(&mut play, [700.0, 305.0]);
    assert_eq!((errands(&play), &*page(&play)), (vec![], "address"));
    let is_open =
        |play: &Play| play.plugins.world().module.as_ref().unwrap().machine.screens.is_open(2);
    assert!(is_open(&play));
    player_clicks(&mut play, YES);
    assert_eq!(errands(&play), [Errand::Address(PAGE.into())]);
    player_clicks(&mut play, [700.0, 305.0]);
    assert!(!is_open(&play));
}

#[test]
fn a_picture_of_the_screen_goes_beside_the_saved_games() {
    let folder = Folder::new("screens-pictures");
    let mut play = game(&folder);
    let name = |name: &str| [Handed::Number(0), Handed::Text(name.to_owned())];
    call(&mut play, "make_screenshot", &name("the field"));
    steps(&mut play, 1);
    let errands = play.plugins.world_mut().module.as_mut().unwrap().take_errands();
    let wanted = folder.0.join("screenshots/the field.bmp");
    assert_eq!(errands, [Errand::Picture(wanted, Pictured::Bmp)]);
}

#[test]
fn everything_that_is_said_to_be_shown_is_something_that_scripts_tell() {
    let folder = Folder::new("screens-shown");
    let play = game(&folder);
    let world = play.plugins.world();
    let machine = &world.module.as_ref().unwrap().machine;
    let code = |name: &str| openwarband_script::named(name).unwrap().code;
    for name in openwarband_play::SHOWN {
        assert!(machine.tells(code(name)), "{name}");
    }
    for name in openwarband_play::KEPT {
        assert!(machine.can(code(name)) && !machine.tells(code(name)), "{name}");
    }
}

/// The window of things with two lists, and a question beside it.
fn goods_page(folder: &Folder) {
    let list = |name: &str, left: i64| {
        format!(
            "{{ \"box\", name = \"{name}\", at = {{ {left}, 300 }}, size = {{ 200, 400 }}, step = 40, flow = \"down\", scroll = true,
               each = {{ \"button\", style = \"tab\", press = \"{name}\", drag = true, reads = \"{{name}}\" }} }},"
        )
    };
    let lists = [list("bag", 60), list("theirs", 460)].concat();
    folder.write("modules/Small/screens/inventory.lua", &presses(&lists, &["done"]));
    let question = presses("{ \"text\", name = \"question\" },", &["", "say_yes", "say_no"]);
    folder.write("modules/Small/screens/question.lua", &question);
}

#[test]
fn what_is_thrown_away_is_gone_when_the_player_has_agreed() {
    let folder = Folder::new("screens-goods");
    goods_page(&folder);
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    {
        let mut world = play.plugins.world_mut();
        let player = &mut world.module.as_mut().unwrap().machine.state.campaign.troops[0];
        player.things = vec![None; AT_HAND];
        player.things.push(Some(Thing { item: 0, modifier: 0, amount: 0 }));
    }
    let now = |play: &Play| {
        let world = play.plugins.world();
        let machine = &world.module.as_ref().unwrap().machine;
        let things = &machine.state.campaign.troops[0].things;
        (things.iter().flatten().count(), machine.dealing().is_some())
    };
    tap(&mut play, "i");
    // The first line of each list. One click takes the thing, and the next one lays it down.
    let (own, thrown) = ([80.0, 680.0], [480.0, 680.0]);
    click(&mut play, own);
    assert_eq!(now(&play), (1, true));
    click(&mut play, thrown);
    assert_eq!(now(&play), (0, true));
    // Escape is no answer, and neither is no.
    tap(&mut play, "escape");
    tap(&mut play, "escape");
    click(&mut play, press(0));
    click(&mut play, press(2));
    assert_eq!(now(&play), (0, true));
    // It comes back, and there is nothing to ask about.
    click(&mut play, thrown);
    click(&mut play, own);
    click(&mut play, press(0));
    assert_eq!(now(&play), (1, false));
    // With Control it goes over at once.
    tap(&mut play, "i");
    play.input.press(key("left_ctrl"), play.clock().now());
    click(&mut play, own);
    play.input.release(key("left_ctrl"), play.clock().now());
    click(&mut play, press(0));
    assert_eq!(now(&play), (0, true));
    click(&mut play, press(1));
    assert_eq!(now(&play), (0, false));
}

/// Things of every kind that has lines of its own. The numbers are like those of things in the original.
fn wares() -> String {
    const NEXT_IS_MELEE: i64 = 0x2000_0000;
    const AGAINST_SHIELDS: i64 = 0x400_0000;
    const NO_RELOAD_ON_HORSE: i64 = 0x10_0000;
    const NOT_ON_HORSE: i64 = 0x1000_0000;
    const UNBALANCED: i64 = 0x8_0000_0000;
    const FOOD: i64 = 0x8_0000;
    const PIERCES: i64 = 256;
    // Weight, armour for the head, the body and the legs, difficulty, points, speed, speed of what it shoots, length,
    // ammunition, thrust and swing.
    let item = |name: &str, flags: i64, weight: f64, rest: [i64; 11]| {
        let rest = rest.map(|own| own.to_string()).join(" ");
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {flags} 0 100 0 {weight} 100 {rest}\n 0\n0\n\n"
        )
    };
    let all = [
        item("Blade", 3, 2.25, [0, 0, 0, 9, 0, 98, 0, 101, 0, 26 + PIERCES, 37]),
        item(
            "Axes",
            10 | NEXT_IS_MELEE | AGAINST_SHIELDS,
            5.0,
            [0, 0, 0, 0, 0, 99, 20, 53, 4, 35, 0],
        ),
        item("Axe", 2, 5.0, [0, 0, 0, 0, 0, 97, 0, 53, 0, 0, 32]),
        item("Board", 7 | NOT_ON_HORSE, 4.5, [0, 18, 0, 0, 290, 86, 80, 43, 0, 0, 0]),
        item("Round", 7, 0.0, [0, 12, 0, 0, 200, 90, 0, 60, 0, 0, 0]),
        item("Bread", 11 | FOOD, 30.0, [50, 0, 0, 0, 0, 0, 0, 0, 30, 0, 0]),
        item("Horse", 1, 0.0, [0, 10, 0, 2, 0, 44, 41, 0, 0, 18, 0]),
        item(
            "Crossbow",
            9 | NO_RELOAD_ON_HORSE | NOT_ON_HORSE | UNBALANCED,
            3.0,
            [0, 0, 120, 0, 0, 43, 68, 90, 1, 49 + PIERCES, 0],
        ),
        item("Bolts", 6, 2.25, [0, 0, 0, 0, 0, 0, 0, 63, 29, 2 + PIERCES, 0]),
        item("Cap", 12, 1.0, [8, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
        item("Musket", 17 | NEXT_IS_MELEE, 0.0, [0, 0, 80, 0, 0, 40, 200, 90, 1, 60 + PIERCES, 0]),
        item("Bayonet", 4, 0.0, [0, 0, 0, 0, 0, 85, 0, 150, 0, 30 + PIERCES, 0]),
    ];
    format!("itemsfile version 3\n{}\n{}", all.len(), all.concat())
}

#[test]
fn a_thing_under_the_pointer_is_told_about_line_by_line_as_in_the_original() {
    let folder = Folder::new("screens-about");
    let page = presses(
        "{ \"box\", name = \"bag\", at = { 60, 300 }, size = { 200, 400 }, step = 40, flow = \"down\", scroll = true,
            each = { \"button\", style = \"tab\", press = \"bag\", drag = true, reads = \"{name}\" } },
         { \"box\", name = \"about\", at = { 500, 700 }, step = 24, flow = \"down\",
            each = { \"text\", text = \"{text}\", scale = \"{scale}\", colour = \"{colour}\" } },",
        &[],
    );
    folder.write("modules/Small/screens/inventory.lua", &page);
    let extra = "store_script_param :item 1\nstore_script_param :number 2\n\
        try_begin\neq :item itm_9\neq :number 0\nset_result_string \"Worn\"\n\
        set_trigger_result 255\ntry_end";
    let files = module()
        .script("game_get_item_extra_text", extra)
        .script("game_get_item_sell_price_factor", "set_trigger_result 50")
        .file("item_kinds1.txt", |_| wares());
    let mut play = game_of(files, &folder, None);
    play.plugins.refresh();
    click(&mut play, line(1));
    let mut about = |item: i64, amount: i64| {
        {
            let mut world = play.plugins.world_mut();
            let player = &mut world.module.as_mut().unwrap().machine.state.campaign.troops[0];
            player.things = vec![None; AT_HAND];
            player.things.push(Some(Thing { item, modifier: 0, amount }));
            player.attributes[0] = 8;
        }
        tap(&mut play, "i");
        for place in [[900.0, 100.0], [80.0, 680.0]] {
            let now = play.clock().now();
            play.input.moved(key("pointer"), place, now);
            steps(&mut play, 2);
        }
        let lines: Vec<String> = {
            let world = play.plugins.world();
            let screens = world.module.as_ref().unwrap().machine.screens.screens();
            let parts = screens.last().unwrap().parts().iter();
            // Those of the box, as the page has them: what they say, how large, and in which colour.
            let told = parts.filter(|part| part.at[0] == 500.0 && !part.text.is_empty());
            told.map(|part| {
                let [r, g, b, _] = part.color.unwrap();
                let color = [r, g, b].map(|own| format!("{:02X}", (own * 255.0).round() as u8));
                format!("{} {:.3} {}", part.text, part.scale[0] * 0.02, color.concat())
            })
            .collect()
        };
        tap(&mut play, "escape");
        lines
    };
    assert_eq!(
        about(0, 0),
        [
            "Blade 0.025 F0E0D0",
            "Two-handed/One-handed 0.021 C0B0E0",
            "Sell price: 50 0.024 CCBB33",
            "Weight: 2.2 0.022 FFFFFF",
            "Swing: 37c 0.024 FFB0A0",
            "Thrust: 26p 0.024 FFB0A0",
            "Speed rating: 98 0.024 FFFFFF",
            "Weapon reach: 101 0.024 FFFFFF",
            "Requires strength: 9 0.024 EE4444",
        ]
    );
    // It can be held in another way, which is the next item, and one of the four is gone.
    assert_eq!(
        about(1, 3),
        [
            "Axes 0.025 F0E0D0",
            "Thrown/One-handed 0.021 E0B0E0",
            "(3 / 4) 0.024 FFFFFF",
            "Sell price: 50 0.024 CCBB33",
            "Weight: 5.0 0.022 FFFFFF",
            "Ranged: 35c 0.024 FFB0A0",
            "Speed rating: 99 0.024 FFFFFF",
            "One-handed 0.021 C0B0E0",
            "Swing: 32c 0.024 FFB0A0",
            "Speed rating: 97 0.024 FFFFFF",
            "Bonus against shields 0.024 BBFF22",
        ]
    );
    let rest = |lines: Vec<String>| lines[1..].join(", ").replace(" 0.024 FFFFFF", "");
    let price = "Sell price: 50 0.024 CCBB33";
    assert_eq!(
        rest(about(3, 120)),
        format!(
            "(120 / 290), {price}, Weight: 4.5 0.022 FFFFFF, Resistance: 18, Size: 86x123, Speed rating: 86, Cannot be used on horseback 0.024 FF6600"
        )
    );
    assert_eq!(
        rest(about(4, 0)),
        format!("(200 / 200), {price}, Resistance: 12, Size: 120, Speed rating: 90")
    );
    assert_eq!(
        rest(about(5, 7)),
        "(7 / 30), Sell price: 50 0.024 CCBB33, Weight: 30.0 0.022 FFFFFF, +1.0 to party morale 0.024 A0F0B0"
    );
    assert_eq!(
        rest(about(6, 0)),
        format!(
            "{price}, Armor: 10 0.024 DDDDFF, Speed: 41, Maneuver: 44, Charge: 18, Hit Points: 100/100, Requires Some: 2 0.024 EE4444"
        )
    );
    assert_eq!(
        rest(about(7, 0)),
        format!(
            "{price}, Weight: 3.0 0.022 FFFFFF, Damage: 49p 0.024 FFB0A0, Accuracy: 100 0.024 EEBBFE, Speed rating: 43, Cannot be used on horseback 0.024 FF6600, Unbalanced 0.024 EE8800"
        )
    );
    assert_eq!(
        rest(about(8, 0)),
        format!("(29 / 29), {price}, Weight: 2.2 0.022 FFFFFF, Damage: 2p 0.024 FFB0A0")
    );
    // A gun with a blade at its end.
    assert_eq!(
        rest(about(10, 0)),
        format!(
            "{price}, Ranged: 60p 0.024 FFB0A0, Accuracy: 80 0.024 EEBBFE, Speed rating: 40, Polearm 0.021 C0B0E0, Thrust: 30p 0.024 FFB0A0, Speed rating: 85"
        )
    );
    // A script has a line of its own for it, in blue.
    assert_eq!(
        rest(about(9, 0)),
        format!(
            "{price}, Weight: 1.0 0.022 FFFFFF, +8 to head armor, +1 to leg armor, Worn 0.024 0000FF"
        )
    );
}

/// What the page of the party is given in a window of this kind, once the first row of a list has been pressed: the
/// headings of the other side, and for that row the button and the line about what it costs.
#[track_caller]
fn party_says(play: &mut Play, kind: PeopleKind, list: usize) -> String {
    {
        let mut world = play.plugins.world_mut();
        let machine = &mut world.module.as_mut().unwrap().machine;
        let stack = |troop, count| Stack { troop, count, wounded: 0, experience: 0 };
        let parties = &mut machine.state.campaign.parties;
        for (party, leader) in [(0, 0), (1, 1)] {
            parties[party].members = vec![stack(3, 5), stack(leader, 1)];
            parties[party].prisoners = vec![stack(2, 5)];
        }
        machine.open_people(kind, 1).unwrap();
        // Somebody has been sent away or sold already.
        machine.state.campaign.parties[1].prisoners = vec![stack(2, 5)];
    }
    steps(play, 3);
    click(play, [80.0 + 200.0 * list as f64, 680.0]);
    let world = play.plugins.world();
    let screens = world.module.as_ref().unwrap().machine.screens.screens();
    let parts = screens.last().unwrap().parts().iter();
    let said = parts.map(|part| part.text.clone()).find(|text| text.contains('|'));
    drop(world);
    tap(play, "escape");
    said.expect("the page of the party is open")
}

#[test]
fn each_window_of_the_party_has_the_headings_and_the_buttons_of_the_original() {
    use PeopleKind::*;
    let folder = Folder::new("screens-party-words");
    let list = |(at, name): (usize, &str)| {
        format!(
            "{{ \"box\", name = \"{name}\", at = {{ {}, 300 }}, size = {{ 190, 400 }}, step = 40, flow = \"down\", scroll = true,
               each = {{ \"button\", style = \"tab\", turn = {{ chosen = \"{{key}}\" }} }} }},",
            60 + 200 * at
        )
    };
    let lists = ["members", "prisoners", "theirs", "their_prisoners"];
    let lists = lists.into_iter().enumerate().map(list).collect::<String>();
    let said = "{ \"text\", text = \"{has_other}|{their_name}|{their_prisoners_name}|{go_text}|{wage}\" },";
    let page = presses(&(lists + said), &[]).replacen(
        "return {",
        "return { start = { chosen = \"\" },",
        1,
    );
    folder.write("modules/Small/screens/party.lua", &page);
    let scripts = module()
        .script("game_get_join_cost", "set_trigger_result 20")
        .script("game_get_troop_wage", "set_trigger_result 3")
        .script("game_get_prisoner_price", "set_trigger_result 50");
    let mut play = game_of(scripts, &folder, None);
    play.plugins.refresh();
    click(&mut play, line(1));
    // The lists, one after the other: the player's members and prisoners, and theirs. While people are sent away, there
    // are none on the other side.
    let wage = "Weekly wage: 3 denars";
    let hire = "Joining cost: 20, Weekly wage: 3";
    let changes = [
        format!("1|far Party||Give|{wage}"),
        "1|far Party||Give|".to_owned(),
        format!("1|far Party||Take|{wage}"),
        "1|far Party||Take|".to_owned(),
    ];
    let battle = "1|Rescued Prisoners|Captured Enemies";
    for (kind, wanted) in [
        (Own, vec![format!("0|||Disband|{wage}"), "0|||Disband|".to_owned()]),
        (OwnInScene, vec![format!("0|||Disband|{wage}"), "0|||Disband|".to_owned()]),
        (Exchange, changes.to_vec()),
        (ExchangeLeaders, changes.to_vec()),
        (Give, changes.to_vec()),
        (SellPrisoners, vec![format!("1|||Sell|{wage}"), "1|||Sell|Price: 50".to_owned()]),
        (
            Hire,
            vec![format!("1|||Hire|{wage}"), "1|||Hire|".to_owned(), format!("1|||Hire|{hire}")],
        ),
        (
            ExchangeWithParty,
            vec![
                format!("{battle}|Release|{wage}"),
                format!("{battle}|Release|"),
                format!("{battle}|Hire|{wage}"),
                format!("{battle}|Capture|"),
            ],
        ),
    ] {
        for (list, wanted) in wanted.iter().enumerate() {
            assert_eq!(party_says(&mut play, kind, list), *wanted, "{kind:?}, list {list}");
        }
    }
    // What was sold has its price as well.
    assert_eq!(party_says(&mut play, SellPrisoners, 3), "1|||Sell|Price: 50");
}

#[test]
fn morale_has_nine_levels_and_the_one_in_the_middle_is_twice_as_wide() {
    let folder = Folder::new("screens-morale");
    let page = presses("{ \"text\", text = \"{party_morale}|\" },", &[]);
    folder.write("modules/Small/screens/party.lua", &page);
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    for (morale, wanted) in [
        (9.0, "Terrible|"),
        (10.0, "Very low|"),
        (20.0, "Low|"),
        (39.0, "Below average|"),
        (40.0, "Average|"),
        (59.0, "Average|"),
        (60.0, "Above average|"),
        (70.0, "High|"),
        (89.0, "Very high|"),
        (90.0, "Excellent|"),
    ] {
        {
            let mut world = play.plugins.world_mut();
            let campaign = &mut world.module.as_mut().unwrap().machine.state.campaign;
            campaign.parties[0].morale = morale;
        }
        assert_eq!(party_says(&mut play, PeopleKind::Own, 0), wanted, "{morale}");
    }
}

#[test]
fn soldiers_are_sent_away_and_come_back_with_reset() {
    let folder = Folder::new("screens-party");
    let list = "{ \"box\", name = \"members\", at = { 100, 300 }, size = { 0, 400 }, step = 40,
        each = { \"button\", style = \"tab\", turn = { chosen = \"{key}\" } } },";
    let page = presses(list, &["go_over{no_go}", "move_up{no_up}", "reset", "done"]);
    folder.write("modules/Small/screens/party.lua", &page);
    let mut play = game(&folder);
    play.plugins.refresh();
    click(&mut play, line(1));
    let stack = |troop, count| Stack { troop, count, wounded: 0, experience: 0 };
    {
        let mut world = play.plugins.world_mut();
        let campaign = &mut world.module.as_mut().unwrap().machine.state.campaign;
        let main = campaign.main_party as usize;
        campaign.parties[main].members = vec![stack(0, 1), stack(2, 3), stack(3, 15)];
    }
    let now = |play: &Play| -> Vec<(i64, i64)> {
        let world = play.plugins.world();
        let campaign = &world.module.as_ref().unwrap().machine.state.campaign;
        let party = &campaign.parties[campaign.main_party as usize];
        party.members.iter().map(|stack| (stack.troop, stack.count)).collect()
    };
    tap(&mut play, "p");
    // The third stack goes up, and is still the one that is chosen.
    click(&mut play, [80.0, 600.0]);
    click(&mut play, press(1));
    assert_eq!(now(&play), [(0, 1), (3, 15), (2, 3)]);
    click(&mut play, press(0));
    assert_eq!(now(&play), [(0, 1), (3, 14), (2, 3)]);
    // It cannot stand before the player.
    click(&mut play, press(1));
    assert_eq!(now(&play), [(0, 1), (3, 14), (2, 3)]);
    let hold = |play: &mut Play, name: &str| {
        play.input.press(key(name), play.clock().now());
        click(play, press(0));
        play.input.release(key(name), play.clock().now());
    };
    hold(&mut play, "left_shift");
    assert_eq!(now(&play), [(0, 1), (3, 4), (2, 3)]);
    hold(&mut play, "left_ctrl");
    assert_eq!(now(&play), [(0, 1), (2, 3)]);
    // Those behind them have come to their place, and are not sent away by another press.
    click(&mut play, press(0));
    assert_eq!(now(&play), [(0, 1), (2, 3)]);
    click(&mut play, press(2));
    click(&mut play, press(3));
    assert_eq!(now(&play), [(0, 1), (2, 3), (3, 15)]);
}
