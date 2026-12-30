# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 454 | 205 | 91 |
| Prophesy of Pendor | 769 | 468 | 211 | 90 |
| Viking Conquest | 867 | 515 | 228 | 124 |

Missing ones that modules use most: `prop_instance_get_position`, `scene_prop_get_instance`, `prop_instance_animate_to_position`, `scene_prop_get_num_instances`, `prop_instance_set_position`, `mission_cam_animate_to_screen_color`, `particle_system_burst`, `play_sound_at_position`, `agent_deliver_damage_to_agent`, `mission_cam_set_mode`, `add_visitors_to_current_scene`, `mission_cam_animate_to_position`, `spawn_scene_prop`, `cur_tableau_add_override_item`, `agent_play_sound`, `mission_cam_set_screen_color`, `particle_system_add_new`, `cur_tableau_add_mesh`, `cur_tableau_set_camera_parameters`, `mission_tpl_entry_add_override_item`, `prop_instance_stop_animating`, `replace_scene_props`, `scene_prop_set_hit_points`, `prop_instance_get_starting_position`, `mission_tpl_entry_set_override_flags`, `set_position_delta`, `cur_tableau_set_background_color`, `cur_map_icon_set_tableau_material`, `prop_instance_enable_physics`, `position_set_z_to_ground_level`, `num_active_teams_le`, `scene_prop_set_visibility`, `agent_set_attack_action`, `mission_cam_set_position`, `cur_tableau_set_ambient_light`, `scene_prop_has_agent_on_it`, `set_spawn_effector_scene_prop_kind`, `add_reinforcements_to_entry`, `position_get_distance_to_terrain`, `scene_spawned_item_get_instance`.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-script --example coverage -- "My module" <folder of the module>
```
