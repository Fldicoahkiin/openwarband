# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 273 | 69 | 408 |
| Prophesy of Pendor | 769 | 286 | 69 | 414 |
| Viking Conquest | 867 | 304 | 74 | 489 |

Missing ones that modules use most: `agent_is_alive`, `agent_is_human`, `jump_to_menu`, `get_player_agent_no`, `try_for_agents`, `agent_get_troop_id`, `agent_is_active`, `agent_get_position`, `main_hero_fallen`, `game_key_is_down`, `prop_instance_get_position`, `multiplayer_is_server`, `scene_prop_get_instance`, `store_mission_timer_a`, `set_background_mesh`, `player_is_active`, `agent_get_team`, `agent_is_ally`, `entry_point_get_position`, `game_key_clicked`, `finish_mission`, `store_current_scene`, `agent_get_wielded_item`, `agent_set_hit_points`, `agent_get_horse`, `get_max_players`, `prop_instance_animate_to_position`, `omit_key_once`, `team_give_order`, `agent_is_non_player`, `multiplayer_send_int_to_player`, `store_agent_hit_points`, `scene_prop_get_num_instances`, `agent_get_item_slot`, `prop_instance_set_position`, `agent_set_scripted_destination`, `agent_set_wielded_item`, `mission_cam_animate_to_screen_color`, `particle_system_burst`, `player_get_team_no`.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-script --example coverage -- "My module" <folder of the module>
```
