# How far modules run

[README](../README.md) · [Modules](modules.md) · **How far modules run** · [Roadmap](roadmap.md#operations) · [中文](zh-CN/compatibility.md)

The engine runs the scripts of a module as WSE2 1.1.5.9 does. The table says how far that goes for real modules. The engine writes it, from their files and from comparisons.

<!-- written by the engine -->

| Module | Kinds of operations in it | The engine has | Beginning a game | Compared with WSE2 1.1.5.9 |
|---|---|---|---|---|
| Native | 750 | 333 | runs, nothing skipped | the same at 22 points, 848,448 records |
| Prophesy of Pendor | 769 | 346 | not tried yet |  |
| Viking Conquest | 867 | 368 | not tried yet |  |

Together, these modules use 517 kinds of operations that the engine does not have. Most often they need `agent_is_alive`, `agent_is_human`, `jump_to_menu`, `get_player_agent_no`, `store_trigger_param_1`, `try_for_agents`, `agent_get_troop_id`, `agent_is_active`, `agent_get_position`, `main_hero_fallen`, `game_key_is_down`, `prop_instance_get_position`, `multiplayer_is_server`, `scene_prop_get_instance`, `store_mission_timer_a`, `set_background_mesh`, `player_is_active`, `agent_get_team`, `agent_is_ally`, `entry_point_get_position`, `game_key_clicked`, `finish_mission`, `store_current_scene`, `store_trigger_param_2`, `agent_get_wielded_item`, `agent_set_hit_points`, `agent_get_horse`, `get_max_players`, `prop_instance_animate_to_position`, `omit_key_once`, `team_give_order`, `agent_is_non_player`, `multiplayer_send_int_to_player`, `store_agent_hit_points`, `scene_prop_get_num_instances`, `agent_get_item_slot`, `prop_instance_set_position`, `agent_set_scripted_destination`, `agent_set_wielded_item`, `mission_cam_animate_to_screen_color`.

<!-- end -->

**Kinds of operations** are those in the scripts, triggers, menus, dialogs, battles and presentations of the module, each counted once. The engine has an operation if it carries it out, or hands it to whoever shows the game. One that it does not have is skipped, and the script goes on.

**Beginning a game** runs `game_start` of the module. For the comparison, a copy of the module writes down its whole state at many points on the way, in WSE2 and here: global variables, slots, troops and their things, parties and their members, relations. The state before the first script and what the engine decides at random are taken from the record of WSE2, see [Running the scripts](modules.md#scripts).

- [ ] Menus, dialogs, the map and battles are compared as well.

## Trying your own module

1. Make the copy that writes down its state. It holds only the files that differ, so put them over a copy of the module.

   ```sh
   cargo run -p openwarband-module --example measured -- <folder of the module> <folder for the changed files>
   ```

2. Begin a new game with it in WSE2. The copy calls the Lua function `dump` for every record. Write its arguments to a file, one call on a line.
3. Compare, and write the tables of this page:

   ```sh
   cargo run --release -p openwarband-script --example coverage -- \
       --module "My module" <folder of the module> --start <folder of the copy> <file with the records> 1
   ```

   The number at the end is the campaign AI chosen in the options of WSE2: 0 is good, 1 average, 2 poor. Without `--start`, only the operations are counted.
