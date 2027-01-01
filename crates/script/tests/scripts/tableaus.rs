//! Tableaus: what a script puts on them, and what wears them.

use crate::{campaign::open, support::Module};
use openwarband_screens::{Action, Lamp, Lens, Painted, Painting, Stand};
use openwarband_script::Place;

/// A module with one tableau that this script draws, on which 7 stands for its value.
fn drawn(script: &str) -> Module {
    let script = format!("store_script_param :value 1\nset_fixed_point_multiplier 100\n{script}");
    Module::default().script("draws", &script).file("tableau_materials.txt", |module| {
        format!("1\ntab_face 0 sample 512 256 0 10 300 160 {}\n", module.operations("draws"))
    })
}

#[test]
fn a_tableau_has_its_camera_its_lights_and_its_meshes() {
    let script = "cur_tableau_set_background_color 4286611584\ncur_tableau_set_ambient_light 10 20 30\n\
        cur_tableau_set_camera_parameters 1 6 8 10 10000\ninit_position 1\nposition_set_z 1 150\n\
        cur_tableau_set_camera_position 1\ncur_tableau_add_sun_light 1 175 150 125\n\
        cur_tableau_add_mesh :value 1 0 0\n\
        cur_tableau_add_mesh_with_vertex_color 3 1 200 50 16744448";
    let painting = open("tableau", drawn(script)).0.paint(0, 7).unwrap();
    assert_eq!((painting.size, &*painting.material), ([512, 256], "sample"));
    assert_eq!(painting.corners, [[0.0, 10.0], [300.0, 160.0]]);
    // 0xFF808080
    assert_eq!(painting.background, [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]);
    assert_eq!(painting.ambient, [0.1, 0.2, 0.3]);
    let stand = Stand { at: [0.0, 0.0, 1.5], ..Stand::default() };
    let lens = Lens { stand, perspective: true, sees: [0.06, 0.08], near: 0.1, far: 100.0 };
    assert_eq!(painting.lens, lens);
    assert_eq!(painting.lamps, [Lamp { stand, color: [1.75, 1.5, 1.25], sun: true }]);
    let mesh = |mesh, scale: f32, alpha, color| Painted::Mesh {
        mesh,
        stand,
        scale: [scale; 3],
        alpha,
        color,
    };
    let things = [mesh(7, 1.0, 1.0, None), mesh(3, 2.0, 0.5, Some([255, 128, 0]))];
    assert_eq!(painting.things, things);
}

#[test]
fn a_troop_leaves_out_what_the_script_says_and_puts_on_more() {
    // The second troop wears a dress and a cap, and has other dresses. 16 leaves out what is on the head.
    let script = "init_position 1\ncur_tableau_set_override_flags 16\ncur_tableau_add_troop trp_1 1 5 0\n\
        cur_tableau_set_override_flags 0\ncur_tableau_add_override_item 6\n\
        cur_tableau_add_troop trp_1 1 5 0\ncur_tableau_clear_override_items\n\
        cur_tableau_add_troop trp_1 1 5 0";
    let (mut machine, _) = open("tableau-troop", drawn(script));
    let in_baggage = machine.paint(0, 0).unwrap();
    machine.manage("wear_best", &[1]).unwrap();
    let painting = machine.paint(0, 0).unwrap();
    let items = |thing: &Painted| match thing {
        Painted::Person { items, action: Action::Number(5), .. } => {
            items.iter().map(|worn| worn.item.as_str()).collect::<Vec<_>>().join(" ")
        }
        other => panic!("{other:?}"),
    };
    let seen = |painting: &Painting| painting.things.iter().map(items).collect::<Vec<_>>();
    let all = "itm_cap itm_dear_dress";
    assert_eq!(seen(&painting), ["itm_dear_dress", &format!("itm_club {all}"), all]);
    // Nothing is taken out of the baggage for the picture.
    assert_eq!(seen(&in_baggage), ["", "itm_club", ""]);
}

#[test]
fn tableaus_on_a_screen_are_painted_with_those_that_are_on_them() {
    let module = Module::default()
        .script("draws", "store_script_param :value 1\ncur_tableau_add_tableau_mesh 1 :value 1")
        .script("inner", "cur_tableau_render_as_alpha_mask")
        .script("load", "create_mesh_overlay_with_tableau_material $part -1 0 9")
        .file("tableau_materials.txt", |module| {
            let [draws, inner] = ["draws", "inner"].map(|name| module.operations(name));
            format!("2\ntab_a 0 a 8 8 0 0 0 0 {draws}\ntab_b 0 b 8 8 0 0 0 0 {inner}\n")
        })
        .file("presentations.txt", |module| {
            let load = module.operations("load");
            format!("presentationsfile version 1\n 1\nprsnt_a 0 0 1\n-60.000000 {load}\n\n")
        });
    let mut machine = open("tableau-screen", module).0;
    machine.screens.ask(0).unwrap();
    machine.step(16.0);
    let paintings = &machine.screens.paintings;
    assert_eq!(paintings.keys().collect::<Vec<_>>(), [&(0, 9), &(1, 9)]);
    assert!(paintings[&(1, 9)].mask);
}

#[test]
fn a_thing_says_which_tableau_it_wears_when_it_is_made() {
    let module = Module::default()
        .script("made", "store_trigger_param_1 :party\ncur_map_icon_set_tableau_material 4 :party")
        .file("map_icons.txt", |module| {
            let made = module.operations("made");
            format!("map_icons_file version 1\n1\nbanner 0 flag 1.000000 0 0.0 0.0 0.0 1\n-70.000000 {made}\n\n")
        });
    let mut machine = open("tableau-icon", module).0;
    assert_eq!(machine.tableau_of(Place::Icon(0), &[12]), Some((4, 12)));
    assert_eq!(machine.tableau_of(Place::Icon(1), &[12]), None);
}
