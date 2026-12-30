# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 454 | 259 | 37 |
| Prophesy of Pendor | 769 | 468 | 265 | 36 |
| Viking Conquest | 867 | 515 | 304 | 48 |

Missing ones that modules use most: `agent_deliver_damage_to_agent`, `add_visitors_to_current_scene`, `cur_tableau_add_override_item`, `cur_tableau_add_mesh`, `cur_tableau_set_camera_parameters`, `mission_tpl_entry_add_override_item`, `mission_tpl_entry_set_override_flags`, `cur_tableau_set_background_color`, `cur_map_icon_set_tableau_material`, `num_active_teams_le`, `agent_set_attack_action`, `cur_tableau_set_ambient_light`, `set_spawn_effector_scene_prop_kind`, `add_reinforcements_to_entry`, `store_normalized_team_count`, `cur_tableau_add_troop`, `cur_tableau_add_tableau_mesh`, `cur_tableau_set_camera_position`, `cur_tableau_add_sun_light`, `agent_set_defend_action`, `cur_tableau_set_override_flags`, `mission_tpl_entry_clear_override_items`, `cur_tableau_render_as_alpha_mask`, `cur_tableau_clear_override_items`, `cur_tableau_add_mesh_with_vertex_color`, `agent_check_offer_from_agent`, `agent_add_offer_with_timeout`, `cur_tableau_add_horse`, `cur_tableau_add_point_light`, `cur_item_set_tableau_material`, `cur_agent_set_banner_tableau_material`, `cur_tableau_add_map_icon`, `scene_allows_mounted_units`, `cur_tableau_add_mesh_with_scale_and_vertex_color`, `set_spawn_effector_scene_prop_id`, `cur_scene_prop_set_tableau_material`, `mission_tpl_are_all_agents_spawned`, `agent_get_bone_position`, `prop_instance_deform_in_cycle_loop`, `prop_instance_deform_in_range`.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-script --example coverage -- "My module" <folder of the module>
```
