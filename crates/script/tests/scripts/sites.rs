//! `scene_set_…`, by the comments of `header_operations_addon.py` of WSE2.

use crate::{campaign::open, shown::call, support::Module};
use openwarband_assets::Code;

/// Three scenes, of which the second one has a ground that is made from a code.
pub(crate) fn scenes(module: Module) -> Module {
    module.file("scenes.txt", |_| {
        let scene = |name: &str| {
            format!("scn_{name} {name} 256 none none 0.0 0.0 100.0 100.0 -0.5 0x0000000030081763000589620000338e00004f2c00005cfb \n  0 \n  0 \n outer_terrain_plain \n")
        };
        format!("scenesfile version 1\n 3\n{}{}{}", scene("a"), scene("b"), scene("c"))
    })
}

#[test]
fn scripts_change_what_a_scene_is_made_from() {
    let module = scenes(Module::default()).script(
        "test",
        "set_fixed_point_multiplier 100\nscene_set_flags 1 257\nscene_set_water_level 1 250\nscene_set_bounds 1 -1000 -2000 3000 4050\nscene_set_outer_terrain 1 \"outer_terrain_desert_a\"\nscene_set_outer_terrain 2 \"0\"\nscene_set_terrain_seed 1 7\nscene_set_river_seed 1 8\nscene_set_flora_seed 1 9\nscene_set_deep_water 1 1\nscene_set_place_river 1 1\nscene_set_disable_grass 1 1\nscene_set_valley_size 1 10\nscene_set_hill_height 1 11\nscene_set_ruggedness 1 12\nscene_set_vegetation 1 500\nscene_set_size 1 300 5000\nscene_set_region_type 1 5\nscene_set_region_detail 1 3",
    );
    let (mut machine, _) = open("sites", module);
    call(&mut machine, "test");
    let own = machine.scene_change(1);
    assert_eq!((own.flags, own.water), (Some(257), Some(2.5)));
    assert_eq!(own.limits, Some([[-10.0, -20.0], [30.0, 40.5]]));
    assert_eq!(own.surroundings.as_deref(), Some("outer_terrain_desert_a"));
    let code: Code = own.terrain.unwrap().parse().unwrap();
    assert_eq!([code.seed(), code.river_seed(), code.plant_seed()], [7, 8, 9]);
    assert_eq!([code.deep_water(), code.river(), code.bare()], [1, 1, 1]);
    // What is too large becomes the most that there is room for.
    let hills = [code.valley(), code.hill_height(), code.ruggedness(), code.vegetation()];
    assert_eq!(hills, [10, 11, 12, 99]);
    assert_eq!([code.width(), code.length()], [300, 1023]);
    assert_eq!([code.region(), code.coarseness()], [5, 3]);
    // What nobody has changed is as in the file.
    let other = machine.scene_change(2);
    assert_eq!((other.flags, other.terrain, other.surroundings), (None, None, Some(String::new())));
    assert_eq!(machine.scene_change(0), Default::default());
}

#[test]
fn a_part_that_is_changed_leaves_the_others_and_a_scene_that_is_not_there_is_told() {
    let module = scenes(Module::default())
        .script("test", "scene_set_hill_height 1 50\nscene_set_hill_height 9 50");
    let (mut machine, _) = open("sites-one", module);
    call(&mut machine, "test");
    let code: Code = machine.scene_change(1).terrain.unwrap().parse().unwrap();
    assert_eq!((code.hill_height(), code.valley(), code.seed()), (50, 99, 0x5cfb));
    let why: Vec<_> = machine.mistakes().map(|own| own.why.en.clone()).collect();
    assert_eq!(why, ["there is no scene 9"]);
}
