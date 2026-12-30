//! Opens a module with what lies over it, and goes on with a saved game, without drawing anything.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;

use openwarband_play::{Module, Places, Translation};
use openwarband_window::over::Over;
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

    let over = Over::open(places.clone(), None).unwrap();
    assert_eq!(open(&over).machine.data().names.troops.len(), troops.len() - 1);
    assert!(Over::open(places, Some("second")).is_err());
}
