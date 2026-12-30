# 模组能跑到哪一步

[README](../../README.zh-CN.md) · [模组](modules.md) · **模组能跑到哪一步** · [路线图](roadmap.md#operations) · [English](../compatibility.md)

引擎按 WSE2 1.1.5.9 的规则执行模组的脚本。下面的表说明真实的模组能跑到哪一步，由引擎根据模组的文件和比较的结果写出来。

<!-- written by the engine -->

| 模组 | 用到的操作种数 | 引擎已有 | 开一局新游戏 | 和 WSE2 1.1.5.9 比较 |
|---|---|---|---|---|
| Native | 750 | 333 | 跑完，没有跳过 | 22 个时刻都相同，848,448 条记录 |
| Prophesy of Pendor | 769 | 346 | 还没试 |  |
| Viking Conquest | 867 | 368 | 还没试 |  |

这些模组用到、引擎还没有的操作一共 517 种。用得最多的是 `agent_is_alive`、`agent_is_human`、`jump_to_menu`、`get_player_agent_no`、`store_trigger_param_1`、`try_for_agents`、`agent_get_troop_id`、`agent_is_active`、`agent_get_position`、`main_hero_fallen`、`game_key_is_down`、`prop_instance_get_position`、`multiplayer_is_server`、`scene_prop_get_instance`、`store_mission_timer_a`、`set_background_mesh`、`player_is_active`、`agent_get_team`、`agent_is_ally`、`entry_point_get_position`、`game_key_clicked`、`finish_mission`、`store_current_scene`、`store_trigger_param_2`、`agent_get_wielded_item`、`agent_set_hit_points`、`agent_get_horse`、`get_max_players`、`prop_instance_animate_to_position`、`omit_key_once`、`team_give_order`、`agent_is_non_player`、`multiplayer_send_int_to_player`、`store_agent_hit_points`、`scene_prop_get_num_instances`、`agent_get_item_slot`、`prop_instance_set_position`、`agent_set_scripted_destination`、`agent_set_wielded_item`、`mission_cam_animate_to_screen_color`。

<!-- end -->

**操作种数**：模组的脚本、触发器、菜单、对话、战场和界面里用到的操作，每种只算一次。引擎自己执行的，或者交给显示游戏的那一方去做的，都算“已有”。没有的会跳过，脚本继续往下跑。

**开一局新游戏**：执行模组的 `game_start`。比较时用一份会记录的模组副本，在 WSE2 和这里各跑一遍，途中多次写下全部状态：全局变量、槽、兵种和随身物品、队伍和成员、势力关系。第一个脚本以前的状态，以及引擎随机决定的部分，取自 WSE2 的记录，见[执行脚本](modules.md#scripts)。

- [ ] 菜单、对话、大地图和战斗也这样比较。

## 试你自己的模组

1. 做一份会记录的副本。里面只有改过的文件，把它们盖到模组的一份复制上。

   ```sh
   cargo run -p openwarband-module --example measured -- <模组的文件夹> <放改过的文件的文件夹>
   ```

2. 在 WSE2 里用它开一局新游戏。每条记录，副本都会调用一次 Lua 函数 `dump`。把参数写进文件，一次调用一行。
3. 比较，并写出这一页的表：

   ```sh
   cargo run --release -p openwarband-script --example coverage -- \
       --module "我的模组" <模组的文件夹> --start <副本的文件夹> <记录文件> 1
   ```

   最后的数是当时 WSE2 选项里的战役 AI：0 好，1 一般，2 差。不写 `--start` 时只数操作。
