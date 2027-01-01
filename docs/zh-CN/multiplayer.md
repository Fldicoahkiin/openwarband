# 和别人一起玩

[README](../../README.zh-CN.md) · [模组](modules.md) · [改模组的插件](plugins.md) · **联机** · [English](../multiplayer.md)

一台电脑开服务器，最多 250 人在上面玩一个联机模组。每个人在哪、谁打中了谁、掉多少血，都由服务器决定。OpenWarband 用自己的协议，战团和 WSE2 的玩家进不来。

- [进服务器](#join)
- [开服务器](#host)
- [命令](#commands)
- [两边要一样](#same)
- [给作者](#authors)
- [还没做的](#today)

<a id="join"></a>
## 进服务器

向开服务器的人要地址，然后这样进去：

```sh
openwarband-window --game "/path/to/MountBlade Warband" --module Native --connect 192.168.1.20 --name Ada
```

- [ ] 主菜单的“多人”列出同一个网络里的服务器和去过的服务器。

端口不是 7340 时，用冒号写在地址后面，例如 `192.168.1.20:7341`。有密码就加上 `--password`。

断线以后，游戏会在一分钟内反复尝试连回去。连上后，位置、队伍和得分都和原来一样。

不需要账号。第一次联机时，游戏会生成一把密钥，存在 `openwarband/online` 文件夹的 `player.key` 里。服务器靠它认人，所以不要给别人。换电脑时把它带过去，在服务器上就还是同一个人。

<a id="host"></a>
## 开服务器

`openwarband-server` 没有窗口，也不需要显卡。把开始时的命令写进一个文件，例如 `duel.txt`：

```text
set_server_name The Yard
set_max_players 32
set_mission multiplayer_dm
set_map multi_scene_1
add_map multi_scene_2
set_factions kingdom_1 kingdom_2
set_num_bots_in_team 1 4
set_num_bots_in_team 2 4
set_map_time_limit 20
start
```

```sh
openwarband-server --game "/path/to/MountBlade Warband" --module Native --commands duel.txt
```

玩家连接 UDP 端口 7340，防火墙要放行。网络外面的人要进来，还要在路由器上转发这个端口。想用别的端口，用 `--port`，或者在文件里写 `set_port`。

服务器要记住的东西在 `server` 文件夹里，也可以用 `--folder` 换一个：

| 文件 | |
|---|---|
| `server.key` | 这台服务器的身份。同一个地址换了密钥，来过的玩家就进不去了，所以搬服务器时要带上它 |
| `players.txt` | 来过的每个人，和脚本拿到的编号 |
| `admins.txt` | 管理员的密钥，一行一个 |
| `bans.txt` | 不许进来的人的密钥 |

每个人进来时，服务器会显示他的密钥。只有 `admins.txt` 里的密钥才算管理员，玩家自己说的不算。

<a id="commands"></a>
## 命令

服务器运行时直接输入。`help` 列出全部命令。

| 命令 | |
|---|---|
| `set_mission`、`set_map`、`add_map`、`set_factions`、`start` | 玩什么、按顺序用哪些地图、两队是谁。`start` 按这些设置开局 |
| `list` | 列出在场的人和编号 |
| `kick_player`、`ban_player` | 按编号请人离开，或者永久禁止他进来 |
| `add_admin`、`remove_admin` | 让人管理服务器，或者取消 |
| `say` | 对所有人说话 |
| `get_…`、`set_…` | 服务器或模组的一个数，例如 `set_respawn_period 5`。服务器不认识的，交给脚本 `game_get_console_command` |
| `quit` | 关闭服务器 |

<a id="same"></a>
## 两边要一样

模组和插件两边要一样，插件的顺序也要一样。不一样时，载入之前就会告诉你：模组的哪些文件不同，缺哪些插件，多了哪些，哪些版本不对。声音、模型和贴图可以不同。

服务器和窗口一样，按[配置](plugins.md)选插件：

```sh
openwarband-server --game "/path/to/MountBlade Warband" --module Native --setup tournament --commands duel.txt
```

<a id="authors"></a>
## 给作者

联机模组不用改。`multiplayer_is_server`、`player_…` 和 `try_for_players` 的意思和模组系统里一样，脚本之间的消息由 `game_receive_network_message` 收到。用 [WSE2](compatibility.md) 的 `multiplayer_message_put_…` 拼成的消息由 `wse_multiplayer_message_received` 收到，参数是发送者的玩家编号和消息类型。一条消息最多 4,095 位，坐标以 1 厘米为一步。

下面这些由引擎送到每个人那里：人物的位置、动作、武器和生命值，打击和射击，脚本放上、移动、换材质或抛出的物件，玩家和队伍的得分。消息在路上的时间也由引擎补上：玩家出手时，按他当时看到的位置判断打中了谁，最多回看 0.3 秒。

玩家发来的消息会原样交给你的脚本。把它当成陌生人的话来检查：他现在能不能这样做，这个编号存不存在。

<a id="today"></a>
## 还没做的

- [ ] 从主菜单开服务器，自己也在上面玩。
- [ ] 玩家选的脸、旗帜和性别。
- [ ] 作者在 Lua 和动态库里说明自己的哪些数据告诉谁、多久一次。
- [ ] 只有服务器上的脚本设置的粒子、灯和骨骼转动。
- [ ] 《持久王国》从头玩到尾。
