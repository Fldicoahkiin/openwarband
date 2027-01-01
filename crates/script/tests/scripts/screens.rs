//! What scripts do to screens.

use crate::{campaign::open, support::Module};
use openwarband_screens::{Data, Flags, Kind, Opened};

pub(crate) fn opened(presentation: i64) -> Opened {
    Opened { presentation, flags: 0, background: 0 }
}

#[test]
fn a_script_makes_parts_and_changes_them() {
    let mut ready = Module::default()
        .script(
            "load",
            "set_fixed_point_multiplier 1000
             position_set_x pos1 250
             position_set_y pos1 600
             position_set_x pos2 1500
             position_set_y pos2 750
             create_text_overlay $title \"A title\" 16
             overlay_set_position $title pos1
             overlay_set_size $title pos2
             overlay_set_color $title 16744448
             overlay_set_alpha $title 51
             create_text_overlay $list \"\" 8192
             overlay_set_area_size $list pos1
             set_container_overlay $list
             create_check_box_overlay $check 5 6
             overlay_set_val $check 1
             set_container_overlay -1
             create_slider_overlay $slider 10 90
             create_combo_button_overlay $combo
             overlay_add_item $combo \"First\"
             overlay_add_item $combo \"Second\"
             overlay_item_set_text $combo 1 \"Last\"
             overlay_set_display $combo 0
             overlay_get_position pos3 $title
             position_get_y reg1 pos3
             overlay_get_val reg2 $check
             str_store_overlay_text s1 $title
             presentation_set_duration 200",
        )
        .machine();
    ready.machine.screens.open(opened(3)).unwrap();
    assert!(ready.run("load"));
    let names = ["$title", "$list", "$check", "$slider", "$combo"];
    assert_eq!(names.map(|name| ready.global(name)), [0, 1, 2, 3, 4]);
    let state = &ready.machine.state;
    // What is on or off has no value.
    assert_eq!((state.registers[1], state.registers[2]), (600, -1));
    assert_eq!(state.strings[1], "A title");

    let screen = ready.machine.screens.active().unwrap();
    let [title, list, check, slider, combo] = [0, 1, 2, 3, 4].map(|n| screen.part(n).unwrap());
    assert_eq!(
        (title.kind, title.at, title.scale),
        (Kind::Text(Flags(16)), [250.0, 600.0], [1.5, 0.75])
    );
    // 16744448 is 0xFF8000, and 51 a fifth of 255.
    let [red, green, blue, _] = title.color.unwrap();
    assert!(red == 1.0 && (green - 0.502).abs() < 0.001 && blue == 0.0 && title.alpha == 0.2);
    assert_eq!(list.size, Some([250.0, 600.0]));
    assert_eq!(
        (check.kind, check.inside, check.value),
        (Kind::CheckBox { off: 5, on: 6 }, Some(1), 1.0)
    );
    assert_eq!((slider.inside, slider.least, slider.most, slider.value), (None, 10.0, 90.0, 10.0));
    assert_eq!(
        (&combo.items[..], combo.shown),
        (&["First".to_owned(), "Last".to_owned()][..], false)
    );

    ready.machine.screens.advance(1999.0);
    assert!(ready.machine.screens.is_open(3));
    ready.machine.screens.advance(1.0);
    assert!(!ready.machine.screens.is_open(3));
}

#[test]
fn a_screen_is_opened_when_the_script_is_through() {
    let mut ready = Module::default()
        .script("start", "start_presentation 8\nneg|is_presentation_active 8\nassign $after 1")
        .script("part", "create_mesh_overlay $part 1\noverlay_set_val 77 1\noverlay_set_val -5 1")
        .machine();
    assert!(ready.run("start"));
    assert_eq!(ready.global("$after"), 1);
    ready.machine.settle();
    assert_eq!(ready.machine.screens.take_asked(), [8]);
    // Without a screen there is nothing to put a part on, and no harm in trying.
    assert!(ready.run("part"));
    assert_eq!(ready.global("$part"), -1);
}

#[test]
fn a_module_moves_the_main_menu_with_its_variables() {
    let variables = "initial_quit_button_position_x = 0.75 # to the right\n\
        initial_quit_button_highlight_text_color = 0xFF0000FF\ninitial_game_logo_size_x = none\n";
    let module = Module::default().file("game_variables.txt", |_| variables.into());
    let (mut machine, _) = open("screen-variables", module);
    machine.show_screen("main_menu", Some(&Data::new()));
    let parts = machine.screens.screens()[0].parts();
    let of = |press: &str| parts.iter().find(|part| part.text == press).unwrap();
    // Only the last line has moved: its middle is half of 0.185 to the right of its place.
    let [quit, credits] = [of("Exit"), of("Credits")];
    assert_eq!([quit.at[0], credits.at[0]], [842.5, 142.5]);
    assert_eq!(quit.hover, Some([0.0, 0.0, 1.0, 1.0]));
    // What is no number counts as if it were not there.
    assert_eq!(of("warrider_logo").fit, Some([200.0, 70.0]));
}
