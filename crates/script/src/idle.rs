//! Operations of the original that are taken and do nothing in WSE2. A condition among them holds, and what one of them
//! would write stays as it was.

/// In every program but for a dedicated server, which has a log of its own.
pub(crate) const FOR_PLAYERS: [&str; 1] = ["server_add_message_to_log"];

/// In every program.
pub(crate) const EVERYWHERE: [&str; 5] = [
    "add_gold_to_party",
    "display_debug_message",
    "encounter_attack",
    "server_set_anti_cheat",
    "set_merchandise_max_value",
];

/// On a server that nobody plays at: it has no picture, no sound and no player of its own.
pub(crate) const ON_SERVERS: [&str; 154] = [
    "add_point_light",
    "add_point_light_to_entity",
    "agent_stop_sound",
    "allow_ironman",
    "auto_save",
    "change_screen_buy_mercenaries",
    "change_screen_controls",
    "change_screen_equip_other",
    "change_screen_exchange_members",
    "change_screen_exchange_with_party",
    "change_screen_give_members",
    "change_screen_loot",
    "change_screen_map",
    "change_screen_map_conversation",
    "change_screen_mission",
    "change_screen_notes",
    "change_screen_options",
    "change_screen_quit",
    "change_screen_return",
    "change_screen_trade",
    "change_screen_trade_prisoners",
    "change_screen_training",
    "change_screen_view_character",
    "clear_omitted_keys",
    "close_item_details",
    "close_order_menu",
    "conversation_screen_is_active",
    "create_button_overlay",
    "create_check_box_overlay",
    "create_combo_button_overlay",
    "create_combo_label_overlay",
    "create_game_button_overlay",
    "create_image_button_overlay",
    "create_image_button_overlay_with_tableau_material",
    "create_in_game_button_overlay",
    "create_listbox_overlay",
    "create_mesh_overlay",
    "create_mesh_overlay_with_item_id",
    "create_mesh_overlay_with_tableau_material",
    "create_number_box_overlay",
    "create_progress_overlay",
    "create_simple_text_box_overlay",
    "create_slider_overlay",
    "create_text_box_overlay",
    "create_text_overlay",
    "cur_agent_set_banner_tableau_material",
    "cur_item_add_mesh",
    "cur_item_set_material",
    "cur_item_set_tableau_material",
    "cur_map_icon_set_tableau_material",
    "cur_scene_prop_set_tableau_material",
    "cur_tableau_add_horse",
    "cur_tableau_add_map_icon",
    "cur_tableau_add_mesh",
    "cur_tableau_add_mesh_with_scale_and_vertex_color",
    "cur_tableau_add_mesh_with_vertex_color",
    "cur_tableau_add_override_item",
    "cur_tableau_add_point_light",
    "cur_tableau_add_sun_light",
    "cur_tableau_add_tableau_mesh",
    "cur_tableau_add_troop",
    "cur_tableau_clear_override_items",
    "cur_tableau_render_as_alpha_mask",
    "cur_tableau_set_ambient_light",
    "cur_tableau_set_background_color",
    "cur_tableau_set_camera_parameters",
    "cur_tableau_set_camera_position",
    "cur_tableau_set_override_flags",
    "display_log_message",
    "game_key_get_mapped_key_name",
    "get_startup_ambient_light",
    "get_startup_ground_ambient_light",
    "get_startup_sun_light",
    "is_presentation_active",
    "jump_to_menu",
    "mouse_get_position",
    "mouse_get_world_projection",
    "music_set_culture",
    "music_set_situation",
    "omit_key_once",
    "overlay_add_item",
    "overlay_animate_to_alpha",
    "overlay_animate_to_color",
    "overlay_animate_to_highlight_alpha",
    "overlay_animate_to_highlight_color",
    "overlay_animate_to_position",
    "overlay_animate_to_size",
    "overlay_get_position",
    "overlay_obtain_focus",
    "overlay_set_additional_render_height",
    "overlay_set_alpha",
    "overlay_set_area_size",
    "overlay_set_boundaries",
    "overlay_set_color",
    "overlay_set_container_overlay",
    "overlay_set_display",
    "overlay_set_hilight_alpha",
    "overlay_set_hilight_color",
    "overlay_set_material",
    "overlay_set_mesh_rotation",
    "overlay_set_position",
    "overlay_set_size",
    "overlay_set_text",
    "overlay_set_tooltip",
    "overlay_set_val",
    "particle_system_add_new",
    "particle_system_burst_no_sync",
    "particle_system_emit",
    "play_sound",
    "play_sound_at_position",
    "position_get_screen_projection",
    "presentation_set_duration",
    "prop_instance_add_particle_system",
    "prop_instance_clear_attached_missiles",
    "prop_instance_deform_in_cycle_loop",
    "prop_instance_deform_in_range",
    "prop_instance_deform_to_time",
    "prop_instance_get_current_deform_frame",
    "prop_instance_get_current_deform_progress",
    "prop_instance_set_material",
    "prop_instance_stop_all_particle_systems",
    "prop_instance_stop_sound",
    "question_box",
    "rebuild_shadow_map",
    "scene_prop_fade_in",
    "scene_prop_fade_out",
    "set_achievement_stat",
    "set_background_mesh",
    "set_camera_in_first_person",
    "set_container_overlay",
    "set_game_menu_tableau_mesh",
    "set_postfx",
    "set_river_shader_to_mud",
    "set_shader_param_float",
    "set_shader_param_float4",
    "set_shader_param_float4x4",
    "set_shader_param_int",
    "set_show_messages",
    "show_item_details",
    "show_item_details_with_modifier",
    "show_object_details_overlay",
    "show_troop_details",
    "start_background_presentation",
    "start_presentation",
    "stop_all_sounds",
    "stop_sound_channel",
    "store_last_sound_channel",
    "tutorial_box",
    "tutorial_message",
    "tutorial_message_set_background",
    "tutorial_message_set_center_justify",
    "tutorial_message_set_position",
    "tutorial_message_set_size",
    "unlock_achievement",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Handed, Machine, Program, State, Texts, named};

    /// No thing has this number, so whatever did anything would complain or write another one.
    const NOTHING: i64 = -77;

    #[test]
    fn a_server_that_nobody_plays_at_takes_all_of_them_and_does_nothing() {
        let mut machine = Machine::new(Program::default(), Texts::default(), State::default());
        machine.host(None);
        let before = machine.save();
        for name in EVERYWHERE.iter().chain(&ON_SERVERS) {
            let takes = &named(name).unwrap_or_else(|| panic!("there is no `{name}`")).takes;
            let values = vec![Handed::Number(NOTHING); takes.len()];
            let called = machine.call(name, &values).unwrap_or_else(|why| panic!("{name}: {why}"));
            assert!(called.holds, "{name}");
            assert!(called.values.iter().all(|value| *value == NOTHING), "{name}: {called:?}");
            assert!(machine.take_events().is_empty() && machine.question().is_none(), "{name}");
            assert_eq!(machine.mistakes().count(), 0, "{name}");
        }
        assert!(machine.save() == before);
    }
}
