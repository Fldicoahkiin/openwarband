# 模组兼容情况

[README](../../README.zh-CN.md) · [模组](modules.md) · **模组兼容情况** · [English](../compatibility.md)

每个模组的脚本、触发器、菜单、对话、mission template 和 presentation 里用到多少种操作，OpenWarband 能跑多少种。还没有的操作会跳过，脚本接着执行下一条。

<!-- written by the engine -->

| 模组 | 用到的操作 | 能跑 | 只记下，还没有画面或声音 | 还没有 |
|---|---|---|---|---|
| Native | 750 | 273 | 69 | 408 |
| Prophesy of Pendor | 769 | 286 | 69 | 414 |
| Viking Conquest | 867 | 304 | 74 | 489 |

还没有的里面，模组用得最多的：`agent_is_alive`、`agent_is_human`、`jump_to_menu`、`get_player_agent_no`、`try_for_agents`、`agent_get_troop_id`、`agent_is_active`、`agent_get_position`、`main_hero_fallen`、`game_key_is_down`、`prop_instance_get_position`、`multiplayer_is_server`、`scene_prop_get_instance`、`store_mission_timer_a`、`set_background_mesh`、`player_is_active`、`agent_get_team`、`agent_is_ally`、`entry_point_get_position`、`game_key_clicked`、`finish_mission`、`store_current_scene`、`agent_get_wielded_item`、`agent_set_hit_points`、`agent_get_horse`、`get_max_players`、`prop_instance_animate_to_position`、`omit_key_once`、`team_give_order`、`agent_is_non_player`、`multiplayer_send_int_to_player`、`store_agent_hit_points`、`scene_prop_get_num_instances`、`agent_get_item_slot`、`prop_instance_set_position`、`agent_set_scripted_destination`、`agent_set_wielded_item`、`mission_cam_animate_to_screen_color`、`particle_system_burst`、`player_get_team_no`。

<!-- end -->

想知道自己的模组有多少，在仓库里运行下面这条命令，它会重写上面的表。

```sh
cargo run --release -p openwarband-script --example coverage -- "我的模组" <模组的文件夹>
```
