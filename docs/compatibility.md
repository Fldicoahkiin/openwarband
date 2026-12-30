# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 454 | 220 | 76 |
| Prophesy of Pendor | 769 | 468 | 227 | 74 |
| Viking Conquest | 867 | 515 | 258 | 94 |

Missing ones that modules use most: `prop_instance_get_position`, `scene_prop_get_instance`, `prop_instance_animate_to_position`, `scene_prop_get_num_instances`, `prop_instance_set_position`, `play_sound_at_position`, `agent_deliver_damage_to_agent`, `add_visitors_to_current_scene`, `spawn_scene_prop`, `cur_tableau_add_override_item`, `agent_play_sound`, `cur_tableau_add_mesh`, `cur_tableau_set_camera_parameters`, `mission_tpl_entry_add_override_item`, `prop_instance_stop_animating`, `replace_scene_props`, `scene_prop_set_hit_points`, `prop_instance_get_starting_position`, `mission_tpl_entry_set_override_flags`, `cur_tableau_set_background_color`, `cur_map_icon_set_tableau_material`, `prop_instance_enable_physics`, `position_set_z_to_ground_level`, `num_active_teams_le`, `scene_prop_set_visibility`, `agent_set_attack_action`, `cur_tableau_set_ambient_light`, `scene_prop_has_agent_on_it`, `set_spawn_effector_scene_prop_kind`, `add_reinforcements_to_entry`, `position_get_distance_to_terrain`, `scene_spawned_item_get_instance`, `store_normalized_team_count`, `cur_tableau_add_troop`, `cur_tableau_add_tableau_mesh`, `position_get_distance_to_ground_level`, `prop_instance_is_animating`, `prop_instance_get_scene_prop_kind`, `prop_instance_get_animation_target_position`, `scene_prop_get_hit_points`.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-script --example coverage -- "My module" <folder of the module>
```
