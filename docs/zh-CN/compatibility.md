# 模组兼容情况

[README](../../README.zh-CN.md) · [模组](modules.md) · **模组兼容情况** · [English](../compatibility.md)

每个模组的脚本、触发器、菜单、对话、mission template 和 presentation 里用到多少种操作，OpenWarband 能跑多少种。还没有的操作会跳过，脚本接着执行下一条。

<!-- written by the engine -->

| 模组 | 用到的操作 | 能跑 | 只记下，还没有画面或声音 | 还没有 |
|---|---|---|---|---|
| Native | 750 | 454 | 205 | 91 |
| Prophesy of Pendor | 769 | 468 | 211 | 90 |
| Viking Conquest | 867 | 515 | 228 | 124 |

还没有的里面，模组用得最多的：`prop_instance_get_position`、`scene_prop_get_instance`、`prop_instance_animate_to_position`、`scene_prop_get_num_instances`、`prop_instance_set_position`、`mission_cam_animate_to_screen_color`、`particle_system_burst`、`play_sound_at_position`、`agent_deliver_damage_to_agent`、`mission_cam_set_mode`、`add_visitors_to_current_scene`、`mission_cam_animate_to_position`、`spawn_scene_prop`、`cur_tableau_add_override_item`、`agent_play_sound`、`mission_cam_set_screen_color`、`particle_system_add_new`、`cur_tableau_add_mesh`、`cur_tableau_set_camera_parameters`、`mission_tpl_entry_add_override_item`、`prop_instance_stop_animating`、`replace_scene_props`、`scene_prop_set_hit_points`、`prop_instance_get_starting_position`、`mission_tpl_entry_set_override_flags`、`set_position_delta`、`cur_tableau_set_background_color`、`cur_map_icon_set_tableau_material`、`prop_instance_enable_physics`、`position_set_z_to_ground_level`、`num_active_teams_le`、`scene_prop_set_visibility`、`agent_set_attack_action`、`mission_cam_set_position`、`cur_tableau_set_ambient_light`、`scene_prop_has_agent_on_it`、`set_spawn_effector_scene_prop_kind`、`add_reinforcements_to_entry`、`position_get_distance_to_terrain`、`scene_spawned_item_get_instance`。

<!-- end -->

想知道自己的模组有多少，在仓库里运行下面这条命令，它会重写上面的表。

```sh
cargo run --release -p openwarband-script --example coverage -- "我的模组" <模组的文件夹>
```
