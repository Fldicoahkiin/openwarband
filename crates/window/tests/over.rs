//! Opens a module with what lies over it, and goes on with a saved game, without drawing anything.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;

use openwarband_agent::{Access, Opening};
use openwarband_layers::Who;
use openwarband_play::{Folder, Module, Places, Recording, Translation};
use openwarband_window::{
    over::{Left, Over},
    session::{Campaign, Setup},
};
use small::Module as Small;
use std::path::PathBuf;

struct Game(PathBuf);

impl Drop for Game {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_saved_game_goes_on_after_a_plugin_has_gone() {
    let game = Game(std::env::temp_dir().join(format!("openwarband-over-{}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = game.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    Small::default().script("game_start", "assign $begun 41").write(&game.0.join("Modules/Small"));
    write("Modules/Small/module.ini", "");
    write("plugins/moon/changes.lua", "return { trp_guard = { like = \"trp_recruit\" } }");
    let places = Places {
        game: game.0.clone(),
        module: "Small".into(),
        plugins: vec![game.0.join("plugins")],
        setups: Some(game.0.join("setups")),
        ..Places::default()
    };
    let open = |over: &Over| Module::open_translated(&over.folder, Translation::default()).unwrap();

    let over = Over::open(places.clone(), None).unwrap();
    assert!(over.saved.is_none());
    let mut module = open(&over);
    module.machine.begin();
    let troops = module.machine.data().names.troops.clone();
    assert_eq!(troops.last().unwrap(), "trp_guard");
    let file = [b"{}\n".as_slice(), &module.machine.save()].concat();
    over.desk.setup().unwrap().write_save("first", &file).unwrap();

    std::fs::remove_dir_all(game.0.join("plugins/moon")).unwrap();
    let over = Over::open(places.clone(), Some("first")).unwrap();
    let mut module = open(&over);
    module.go_on(over.saved.as_ref().unwrap()).unwrap();
    assert_eq!(module.machine.data().names.troops, troops);
    assert_eq!(module.machine.state.globals[0], 41);

    // From the menu, the same comes of it.
    let bare = Over::open(places.clone(), None).unwrap();
    let mut module = open(&bare);
    (module.saves, module.reopens) = (Some(bare.desk.setup().unwrap().saves_folder()), true);
    let told = module.load_game("first").unwrap_err().to_string();
    assert!(told.contains("missing: moon."), "{told}");
    assert_eq!(module.reopen, None);
    module.load_all_the_same("first").unwrap();
    let anew = bare.goes_on(&module.reopen.take().unwrap()).unwrap();
    assert_eq!(open(&anew).machine.data().names.troops, troops);
    // Whoever cannot open it anew says what to do instead.
    module.reopens = false;
    let told = module.load_all_the_same("first").unwrap_err().to_string();
    assert!(told.contains("missing now: moon") && told.contains("--load"), "{told}");
    assert!(bare.goes_on("second").is_err());

    let over = Over::open(places.clone(), None).unwrap();
    assert_eq!(open(&over).machine.data().names.troops.len(), troops.len() - 1);
    assert!(Over::open(places, Some("second")).is_err());
}

#[test]
fn games_from_before_there_were_setups_come_along() {
    let game = Game(std::env::temp_dir().join(format!("openwarband-old-{}", std::process::id())));
    Small::default().write(&game.0.join("Modules/Small"));
    std::fs::write(game.0.join("Modules/Small/module.ini"), "").unwrap();
    let old = game.0.join("saves/Small");
    std::fs::create_dir_all(&old).unwrap();
    for name in ["one.save", "two.save", "notes.txt"] {
        std::fs::write(old.join(name), "old").unwrap();
    }
    let places = Places {
        game: game.0.clone(),
        module: "Small".into(),
        setups: Some(game.0.join("setups")),
        ..Places::default()
    };
    let over = Over::open(places, None).unwrap();
    let setup = over.desk.setup().unwrap().clone();
    setup.write_save("two", b"new").unwrap();
    let mut campaign = Campaign {
        module: Folder::of(&game.0, "Small"),
        files: game.0.join("files"),
        saves: None,
        language: "en".into(),
        first_menu: true,
        online: None,
        join: None,
    };
    let settings = over.keep(&mut campaign, Some(&old)).unwrap();
    assert_eq!(settings, Some(setup.settings_file()));
    assert_eq!(campaign.saves, Some(setup.saves_folder()));
    assert_eq!(setup.saves(), ["one", "two"]);
    // Nothing is written over, and what is left stays.
    assert_eq!(setup.read_save("two").unwrap(), b"new");
    assert!(old.join("two.save").is_file() && old.join("notes.txt").is_file());
}

#[test]
fn a_start_that_failed_is_told_at_the_next_one() {
    let game = Game(std::env::temp_dir().join(format!("openwarband-fail-{}", std::process::id())));
    Small::default().write(&game.0.join("Modules/Small"));
    std::fs::write(game.0.join("Modules/Small/module.ini"), "").unwrap();
    let setups = Some(game.0.join("setups"));
    let places =
        Places { game: game.0.clone(), module: "Small".into(), setups, ..Places::default() };
    let told = |over: &Over| over.notice.iter().map(ToString::to_string).collect::<Vec<_>>();
    // A picture or a test is no start, and the player has left the second game himself.
    Over::open(places.clone(), None).unwrap();
    let mut over = Over::play(places.clone(), None).unwrap();
    assert!(told(&over).is_empty());
    over.got_going().unwrap();
    assert!(told(&Over::play(places.clone(), None).unwrap()).is_empty());
    assert_eq!(told(&Over::play(places, None).unwrap()).len(), 1);
}

#[test]
fn the_next_session_keeps_what_the_player_has_changed_in_this_one() {
    let game = Game(std::env::temp_dir().join(format!("openwarband-next-{}", std::process::id())));
    Small::default().write(&game.0.join("Modules/Small"));
    std::fs::write(game.0.join("Modules/Small/module.ini"), "").unwrap();
    let places = Places { game: game.0.clone(), module: "Small".into(), ..Places::default() };
    let over = Over::open(places, None).unwrap();
    let opening = Opening {
        access: Access::Test,
        key_file: game.0.join("agent.json"),
        files: game.0.join("files"),
        language: Default::default(),
    };
    let setup = Setup {
        plugins: vec![],
        only: vec![],
        language: Default::default(),
        settings: None,
        campaign: None,
        visit: None,
        over: None,
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: Some(Recording::default()),
        record: Some(game.0.join("record.json")),
        device: Default::default(),
        visuals: None,
        remaster: vec![],
        size: [320, 180],
        listening: Default::default(),
        performance: None,
        agent: Some(opening),
    };
    let left = |agent| Some(Left { agent, pack_off: true, ..Left::default() });
    let next = setup.clone().next(Over { left: left(true), ..over.clone() });
    assert!(next.agent.is_some());
    // The first recording is written already, and another one would lie over it.
    assert!(next.replay.is_none() && next.record.is_none());
    assert!(next.over.unwrap().left.unwrap().pack_off);
    // The player has taken the game back, and has to let agents in himself.
    assert!(setup.next(Over { left: left(false), ..over }).agent.is_none());
}

#[test]
fn numbers_that_only_plugins_have_are_kept_as_well() {
    let game = Game(std::env::temp_dir().join(format!("openwarband-turn-{}", std::process::id())));
    Small::default().write(&game.0.join("Modules/Small"));
    std::fs::write(game.0.join("Modules/Small/module.ini"), "").unwrap();
    // No troop and no item comes with these, only texts, whose numbers no saved game has by itself.
    for id in ["moon", "sun"] {
        let folder = game.0.join("plugins").join(id);
        std::fs::create_dir_all(&folder).unwrap();
        let changes = format!("return {{ str_{id} = {{ new = true, text = \"{id}\" }} }}");
        std::fs::write(folder.join("changes.lua"), changes).unwrap();
    }
    let places = Places {
        game: game.0.clone(),
        module: "Small".into(),
        plugins: vec![game.0.join("plugins")],
        setups: Some(game.0.join("setups")),
        ..Places::default()
    };
    let open = |over: &Over| Module::open_translated(&over.folder, Translation::default()).unwrap();
    let mut over = Over::open(places.clone(), None).unwrap();
    let saves = over.desk.setup().unwrap().saves_folder();
    let mut module = open(&over);
    module.saves = Some(saves.clone());
    module.machine.begin();
    module.save_game("first", "First").unwrap();
    over.desk.ask("before sun moon", &Who::Player).unwrap();
    let turned = Over::open(places, None).unwrap();
    let mut module = open(&turned);
    (module.saves, module.reopens) = (Some(saves), true);
    module.load_game("first").unwrap();
    assert_eq!(module.reopen.take().as_deref(), Some("first"));
    let anew = open(&turned.goes_on("first").unwrap());
    assert_eq!(anew.machine.layers().added["strings.txt"], ["str_moon", "str_sun"]);
    // Whoever cannot open it anew refuses it, and reads nothing wrong.
    module.reopens = false;
    let told = module.load_game("first").unwrap_err().to_string();
    assert!(told.contains("--load"), "{told}");
}
