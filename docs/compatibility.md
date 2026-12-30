# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 277 | 203 | 270 |
| Prophesy of Pendor | 769 | 290 | 209 | 270 |
| Viking Conquest | 867 | 314 | 226 | 327 |

Missing ones that modules use most: `game_key_is_down`, `prop_instance_get_position`, `multiplayer_is_server`, `scene_prop_get_instance`, `player_is_active`, `game_key_clicked`, `get_max_players`, `prop_instance_animate_to_position`, `omit_key_once`, `multiplayer_send_int_to_player`, `scene_prop_get_num_instances`, `prop_instance_set_position`, `mission_cam_animate_to_screen_color`, `particle_system_burst`, `player_get_team_no`, `multiplayer_get_my_player`, `play_sound_at_position`, `multiplayer_send_2_int_to_player`, `agent_deliver_damage_to_agent`, `str_store_item_name`, `mission_cam_set_mode`, `store_time_of_day`, `player_get_agent_id`, `add_visitors_to_current_scene`, `multiplayer_is_dedicated_server`, `multiplayer_send_int_to_server`, `mission_cam_animate_to_position`, `spawn_scene_prop`, `agent_get_player_id`, `troop_remove_item`, `cur_tableau_add_override_item`, `agent_play_sound`, `store_partner_quest`, `troop_set_type`, `player_is_admin`, `mission_cam_set_screen_color`, `particle_system_add_new`, `team_get_faction`, `team_get_score`, `store_party_size_wo_prisoners`.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-script --example coverage -- "My module" <folder of the module>
```
