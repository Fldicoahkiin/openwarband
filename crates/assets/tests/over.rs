//! The files that lie over a module of the game in `OPENWARBAND_GAME`.

use openwarband_assets::Library;
use openwarband_module::{File, Folder, Settings, Value};
use std::path::PathBuf;

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn files_over_a_module_count_instead_of_its_own() {
    let game = PathBuf::from(std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME"));
    let bare = Folder::new(game.join("Modules/Native"));
    let own = Library::open_module(&game, &bare).unwrap();
    // The same mesh from another archive, a texture under the name of another one, and a scene.
    let resource = |name: &str| game.join("CommonRes").join(name);
    let mut over = bare.clone();
    over.put("Resource/moon.brf", File::There(resource("weapon_meshes1.brf")));
    let mut ini = Settings::read(&bare.read("module.ini").unwrap());
    ini.insert(&["load_resource"], "load_mod_resource", "moon");
    over.put("module.ini", File::Here(ini.write().into()));
    let texture = own.texture("font").unwrap().to_owned();
    over.put("Textures/moon.dds", File::There(texture.clone()));
    let scene = own.scene_path("scn_village_1").unwrap().to_owned();
    over.put("SceneObj/scn_moon.sco", File::There(scene.clone()));
    let mut troops = bare.table("troops.txt").unwrap();
    let new = troops.rows("troops")[1].clone();
    let at = troops.append("troops", new).unwrap();
    *troops.row_mut("troops", at).unwrap().get_mut("id").unwrap() = Value::Text("trp_moon".into());
    over.put("troops.txt", File::Here(troops.write().unwrap().into()));

    let library = Library::open_module(&game, &over).unwrap();
    assert_eq!(library.warnings, own.warnings);
    // The archive has the meshes of another one again, and each of them takes the place of its namesake.
    let parts = |library: &Library| library.meshes("steel_pick").unwrap().len();
    assert_eq!(parts(&library), parts(&own));
    assert_eq!(library.texture("moon").unwrap(), texture);
    assert!(own.texture("moon").is_err());
    assert_eq!(library.scene_path("scn_moon").unwrap(), scene);
    assert_eq!(library.troops.len(), own.troops.len() + 1);
    assert_eq!(library.troops.last().unwrap().id, "trp_moon");
    assert_eq!(library.items, own.items);
}
