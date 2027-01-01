# Playing with others

[README](../README.md) · [Modules](modules.md) · [Plugins that change a module](plugins.md) · **Multiplayer** · [中文](zh-CN/multiplayer.md)

One computer runs a server, and up to 250 people play a multiplayer module on it. The server decides where everybody is, who strikes whom and what it costs him. Players of Warband and of WSE2 cannot come in, because OpenWarband has a protocol of its own.

- [Joining a server](#join)
- [Running a server](#host)
- [Commands](#commands)
- [Everybody needs the same](#same)
- [For authors](#authors)
- [Still to do](#today)

<a id="join"></a>
## Joining a server

Ask whoever runs the server for its address, and go there:

```sh
openwarband-window --game "/path/to/MountBlade Warband" --module Native --connect 192.168.1.20 --name Ada
```

- [ ] Multiplayer in the main menu lists the servers in your network and those that you have been to.

Write the port behind the address if it is not 7340, as in `192.168.1.20:7341`, and `--password` if there is one.

If the connection is lost, the game tries for a minute to come back. You find your place, your team and your points as they were.

You have no account. The first time, the game makes a key and puts it into `player.key` in the folder `openwarband/online`. Servers know you by that file, so keep it to yourself, and take it along to another computer if you want to stay the same person there.

<a id="host"></a>
## Running a server

`openwarband-server` has no window and needs no graphics card. Write the commands for the beginning into a file, for example `duel.txt`:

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

Players reach it at UDP port 7340, which has to be open in the firewall, and forwarded in the router for people outside your network. `--port` or `set_port` in the file takes another one.

The folder `server`, or the one after `--folder`, holds what the server has to remember:

| File | |
|---|---|
| `server.key` | Who the server is. If its address has another key one day, the games of those who know it do not go there, so take it along when you move the server |
| `players.txt` | Everybody who has been there, with the number that scripts get for him |
| `admins.txt` | The keys of those who lead the server, one in each line |
| `bans.txt` | The keys of those who may not come in |

Whoever comes in is shown with his key. Only a key in `admins.txt` makes somebody an administrator; what a player says about himself does not count.

<a id="commands"></a>
## Commands

You type them into the server while it runs. `help` lists them all.

| Command | |
|---|---|
| `set_mission`, `set_map`, `add_map`, `set_factions`, `start` | What is played, on which scenes one after the other, and who the two teams are. `start` begins with that |
| `list` | Who is there, with his number |
| `kick_player`, `ban_player` | Throw somebody out by his number, for now or for ever |
| `add_admin`, `remove_admin` | Let somebody lead the server, or not any more |
| `say` | Everybody reads it |
| `get_…`, `set_…` | A number of the server or of the module, such as `set_respawn_period 5`. Those that the server does not know go to the script `game_get_console_command` |
| `quit` | Ends the server |

<a id="same"></a>
## Everybody needs the same

Module and plugins have to be the same on both sides, in the same order. If they are not, you hear it before anything is loaded: which files of the module differ, which plugins you lack, and which you have too many or in another version. Sounds, models and textures may differ.

The server chooses its plugins like the window, by [setup](plugins.md):

```sh
openwarband-server --game "/path/to/MountBlade Warband" --module Native --setup tournament --commands duel.txt
```

<a id="authors"></a>
## For authors

Multiplayer modules work as they are. `multiplayer_is_server`, `player_…` and `try_for_players` mean what they do in the module system, and messages between scripts arrive in `game_receive_network_message`. A message that is put together with `multiplayer_message_put_…` of [WSE2](compatibility.md) arrives in `wse_multiplayer_message_received`, with the number of the player who has sent it and the kind of message. It has room for 4,095 bits, and coordinates come in steps of a centimetre.

The engine itself brings to everybody: people with their places, movements, weapons and hit points, blows and shots, things that scripts put up, move, paint or throw, and the points of players and teams. It also makes up for the way that messages take: a strike meets the others where the player has seen them, up to 0.3 seconds back.

What a player sends reaches your scripts unchanged. Look at it as you would at a stranger's word: whether he may do that now, and whether the number exists.

<a id="today"></a>
## Still to do

- [ ] Opening a server from the main menu and playing on it yourself.
- [ ] Faces, banners and gender that players have chosen.
- [ ] Authors say which data of their own is told to whom and how often, in Lua and in native libraries.
- [ ] Particles, lamps and turned bones that only the server's scripts set up.
- [ ] Persistent Kingdoms from beginning to end.
