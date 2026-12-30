# 模组兼容情况

[README](../../README.zh-CN.md) · [模组](modules.md) · **模组兼容情况** · [English](../compatibility.md)

每个模组的脚本、触发器、菜单、对话、mission template 和 presentation 里用到多少种操作，OpenWarband 能跑多少种。还没有的操作会跳过，脚本接着执行下一条。

<!-- written by the engine -->

| 模组 | 用到的操作 | 能跑 | 只记下，还没有画面或声音 | 还没有 |
|---|---|---|---|---|
| Native | 750 | 277 | 203 | 270 |
| Prophesy of Pendor | 769 | 290 | 209 | 270 |
| Viking Conquest | 867 | 314 | 226 | 327 |

还没有的里面，模组用得最多的：`game_key_is_down`、`prop_instance_get_position`、`multiplayer_is_server`、`scene_prop_get_instance`、`player_is_active`、`game_key_clicked`、`get_max_players`、`prop_instance_animate_to_position`、`omit_key_once`、`multiplayer_send_int_to_player`、`scene_prop_get_num_instances`、`prop_instance_set_position`、`mission_cam_animate_to_screen_color`、`particle_system_burst`、`player_get_team_no`、`multiplayer_get_my_player`、`play_sound_at_position`、`multiplayer_send_2_int_to_player`、`agent_deliver_damage_to_agent`、`str_store_item_name`、`mission_cam_set_mode`、`store_time_of_day`、`player_get_agent_id`、`add_visitors_to_current_scene`、`multiplayer_is_dedicated_server`、`multiplayer_send_int_to_server`、`mission_cam_animate_to_position`、`spawn_scene_prop`、`agent_get_player_id`、`troop_remove_item`、`cur_tableau_add_override_item`、`agent_play_sound`、`store_partner_quest`、`troop_set_type`、`player_is_admin`、`mission_cam_set_screen_color`、`particle_system_add_new`、`team_get_faction`、`team_get_score`、`store_party_size_wo_prisoners`。

<!-- end -->

想知道自己的模组有多少，在仓库里运行下面这条命令，它会重写上面的表。

```sh
cargo run --release -p openwarband-script --example coverage -- "我的模组" <模组的文件夹>
```
