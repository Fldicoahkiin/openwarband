//! The commands of a server, in the file that it reads at the beginning and in its console. Those of the original
//! have their names from there.

use crate::{key::Identity, server::Server};
use openwarband_script::{Machine, Setting};
use openwarband_words::{Words, say};
use std::time::Instant;

/// What a server is told before it begins.
#[derive(Clone, Debug, Default)]
pub struct Console {
    /// The kind of game and the scene that `start` begins with, and the two factions.
    mission: Option<i64>,
    scene: Option<i64>,
    factions: Option<[i64; 2]>,
    pub port: Option<u16>,
    /// It is to end.
    pub quits: bool,
}

/// Commands that change a number of the server.
const SETTINGS: [(&str, Setting); 11] = [
    ("combat_speed", Setting::CombatSpeed),
    ("friendly_fire", Setting::FriendlyFire),
    ("melee_friendly_fire", Setting::MeleeFriendlyFire),
    ("friendly_fire_damage_self_ratio", Setting::DamageToSelf),
    ("friendly_fire_damage_friend_ratio", Setting::DamageToFriend),
    ("ghost_mode", Setting::Ghosts),
    ("control_block_direction", Setting::BlockDirection),
    ("add_to_game_servers_list", Setting::Listed),
    ("anti_cheat", Setting::AntiCheat),
    ("horse_friendly_fire", Setting::HorseFriendlyFire),
    ("show_crosshair", Setting::Crosshair),
];

/// Commands that the script `game_get_console_command` answers, by the number that asks. The next one sets it.
const OF_MODULE: [(&str, i64); 23] = [
    ("num_bots_in_team", 1),
    ("round_max_seconds", 3),
    ("respawn_period", 5),
    ("num_bots_voteable", 7),
    ("maps_voteable", 9),
    ("factions_voteable", 11),
    ("player_respawn_as_bot", 13),
    ("kick_voteable", 15),
    ("ban_voteable", 17),
    ("valid_vote_ratio", 19),
    ("auto_team_balance_limit", 21),
    ("starting_gold", 23),
    ("combat_gold_bonus", 25),
    ("round_gold_bonus", 27),
    ("player_banners_allowed", 29),
    ("force_default_armor", 31),
    ("points_gained_from_flags", 33),
    ("points_gained_from_capturing_flag", 35),
    ("map_time_limit", 37),
    ("team_points_limit", 39),
    ("defender_spawn_count", 41),
    ("disallow_ranged_weapons", 43),
    ("ccoop_difficulty", 83),
];

const HELP: [(&str, &str, &str); 17] = [
    ("set_server_name <name>", "the name that others see", "别人看到的名字"),
    ("set_welcome_message <text>", "what a guest reads first", "玩家进来先看到的话"),
    ("set_pass <password>", "what guests have to know to come in", "玩家进来要输的密码"),
    ("set_max_players <count>", "250 at most", "最多 250"),
    (
        "set_mission <template>",
        "the kind of game, such as multiplayer_dm",
        "玩法，例如 multiplayer_dm",
    ),
    ("set_map <scene>", "the first scene", "第一张地图"),
    ("add_map <scene>", "a scene that follows", "后面轮换的地图"),
    ("set_factions <first> <second>", "who the teams are", "两队的阵营"),
    ("start", "begins with that", "按上面的设置开局"),
    ("list", "who is there", "列出在场的玩家"),
    ("kick_player <number>", "throws somebody out", "请玩家离开"),
    ("ban_player <number>", "throws him out for ever", "永久禁止玩家进入"),
    ("add_admin <number or key>", "lets somebody lead the server", "让玩家管理服务器"),
    ("remove_admin <key>", "takes that back", "取消管理权"),
    ("say <text>", "everybody reads it", "对所有人说话"),
    ("get_… , set_…", "a number of the server or of the module", "看或改服务器和模组的一个数"),
    ("quit", "ends the server", "关闭服务器"),
];

/// The number of a name in a table. The start of the name, such as `scn_`, may be left out.
fn find<'a>(names: impl Iterator<Item = &'a String>, wanted: &str) -> Option<i64> {
    let is_it = |name: &&String| {
        let short = name.split_once('_').map(|(_, short)| short);
        **name == wanted || short == Some(wanted)
    };
    names.zip(0..).find(|(name, _)| is_it(name)).map(|(_, number)| number)
}

fn unknown(what: &str) -> Words {
    say!("the module has no `{what}`", "模组里没有 `{what}`")
}

fn number(text: &str) -> Result<i64, Words> {
    text.parse().map_err(|_| say!("`{text}` is not a number", "`{text}` 不是数字"))
}

impl Console {
    /// Runs one line. The answer is what to show to whoever has written it.
    pub fn run(
        &mut self,
        now: Instant,
        line: &str,
        server: &mut Server,
        machine: &mut Machine,
    ) -> Result<Words, Words> {
        let (name, rest, words) = parts(line);
        let first = words.first().copied().unwrap_or_default();
        let names = &machine.data().names;
        if name.is_empty() || name.starts_with('#') {
            return Ok(Words::default());
        }
        match name {
            "help" => {
                let line = |(usage, en, zh): &(&str, &str, &str)| {
                    (format!("{usage}: {en}\n"), format!("{usage}：{zh}\n"))
                };
                let (en, zh): (String, String) = HELP.iter().map(line).unzip();
                return Ok(Words { en: en.trim_end().into(), zh: zh.trim_end().into() });
            }
            "set_pass_admin" => {
                return Err(say!(
                    "a password does not make anybody an administrator here; use `add_admin` with his number or his key",
                    "这里不能凭密码当管理员，请用 `add_admin` 加上玩家的编号或密钥"
                ));
            }
            "set_port" => {
                let port = u16::try_from(number(first)?).ok();
                self.port =
                    Some(port.ok_or_else(|| say!("a port is at most 65535", "端口最大是 65535"))?);
            }
            "set_mission" => {
                let missions = machine.data().missions.iter().map(|mission| &mission.id);
                self.mission = Some(find(missions, first).ok_or_else(|| unknown(first))?);
            }
            "set_map" => {
                let scene = find(names.scenes.iter(), first).ok_or_else(|| unknown(first))?;
                self.scene = Some(scene);
                machine.online.hosting.rotation.push(scene);
            }
            "set_factions" | "add_factions" => {
                let faction = |at: usize| {
                    let name = words.get(at).copied().unwrap_or_default();
                    find(names.factions.iter(), name).ok_or_else(|| unknown(name))
                };
                self.factions = Some([faction(0)?, faction(1)?]);
            }
            "start" => return self.start(machine),
            "quit" => self.quits = true,
            "list" => return Ok(list(server, machine)),
            "kick_player" | "ban_player" => {
                let who = number(first)?;
                if machine.online.player(who).is_none() {
                    return Err(say!("there is no player {who}", "没有玩家 {who}"));
                }
                match name {
                    "kick_player" => machine.drop_player(who),
                    _ => machine.ban(who, false, None, None),
                }
            }
            "add_admin" | "remove_admin" => {
                let identity = match first.parse::<Identity>() {
                    Ok(identity) => identity,
                    Err(()) => {
                        let number = number(first)?;
                        let known = server.identity_of(number);
                        known.ok_or_else(|| {
                            say!("there is no player {number}", "没有玩家 {number}")
                        })?
                    }
                };
                let kept = server.lead(identity, name == "add_admin", machine);
                kept.map_err(|error| {
                    say!("it could not be written down: {error}", "写不进文件：{error}")
                })?;
            }
            "say" => server.announce(now, rest),
            _ => {
                let known = about_the_game(line, machine);
                // What nobody knows is for the module, which has commands of its own.
                return known.or_else(|why| {
                    let said = machine.hear_command(line.trim());
                    said.map(|said| Words { en: said.clone(), zh: said }).ok_or(why)
                });
            }
        }
        Ok(done())
    }

    /// Begins the first mission.
    fn start(&mut self, machine: &mut Machine) -> Result<Words, Words> {
        let Some(mission) = self.mission else {
            return Err(say!(
                "`set_mission` has to come before `start`",
                "`start` 前面要有 `set_mission`"
            ));
        };
        let hosting = &mut machine.online.hosting;
        let Some(scene) = self.scene.or(hosting.rotation.first().copied()) else {
            return Err(say!("`set_map` has to come before `start`", "`start` 前面要有 `set_map`"));
        };
        hosting.rotation_at = hosting.rotation.iter().position(|own| *own == scene).unwrap_or(0);
        if let Some(factions) = self.factions {
            for (team, faction) in machine.online.tallies.iter_mut().zip(factions) {
                team.faction = faction;
            }
        }
        machine.go_to_mission(mission, scene);
        Ok(say!("it begins", "开始了"))
    }
}

fn done() -> Words {
    say!("done", "好了")
}

/// The name of a command, what stands behind it, and the words of that.
fn parts(line: &str) -> (&str, &str, Vec<&str>) {
    let (name, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    (name, rest.trim(), rest.split_whitespace().collect())
}

/// Runs a line for a script. It can do what concerns the game on the server. Who may lead the server, who has to go and
/// whether it ends is for those who run it.
pub fn for_scripts(machine: &mut Machine, line: &str) -> String {
    about_the_game(line, machine).unwrap_or_else(|why| why).en
}

/// Settings of the server and of the module.
fn about_the_game(line: &str, machine: &mut Machine) -> Result<Words, Words> {
    let (name, rest, words) = parts(line);
    let first = words.first().copied().unwrap_or_default();
    match name {
        "set_server_name" => machine.online.hosting.name = rest.to_owned(),
        "set_welcome_message" => machine.online.hosting.welcome = rest.to_owned(),
        "set_pass" => machine.online.hosting.password = rest.to_owned(),
        "set_max_players" => {
            let most = number(first)?.clamp(1, 249);
            machine.online.hosting.most_players = most + 1;
        }
        "add_map" => {
            let scenes = &machine.data().names.scenes;
            let scene = find(scenes.iter(), first).ok_or_else(|| unknown(first))?;
            machine.online.hosting.rotation.push(scene);
        }
        _ => return setting(name, &words, machine),
    }
    Ok(done())
}

/// Reads or changes a number.
fn setting(name: &str, words: &[&str], machine: &mut Machine) -> Result<Words, Words> {
    let unknown = || {
        say!(
            "there is no command `{name}`; `help` lists them",
            "没有命令 `{name}`，用 `help` 看有哪些"
        )
    };
    let (does, what) = name.split_once('_').ok_or_else(unknown)?;
    let is_set = match does {
        "set" => true,
        "get" => false,
        _ => return Err(unknown()),
    };
    let values = words.iter().map(|word| number(word)).collect::<Result<Vec<_>, _>>()?;
    if is_set && values.is_empty() {
        return Err(say!("`{name}` needs a number behind it", "`{name}` 后面要写一个数"));
    }
    if let Some((_, setting)) = SETTINGS.iter().find(|(own, _)| *own == what) {
        if is_set {
            machine.online.hosting.set(*setting, values[0]);
        }
        let value = machine.online.hosting.setting(*setting);
        return Ok(say!("{what} is {value}", "{what} 是 {value}"));
    }
    let (_, asks) = OF_MODULE.iter().find(|(own, _)| *own == what).ok_or_else(unknown)?;
    let value = |at: usize| values.get(at).copied().unwrap_or(0);
    let answer = machine.command(asks + i64::from(is_set), [value(0), value(1)]);
    let answer = answer.unwrap_or_default();
    Ok(Words { en: answer.clone(), zh: answer })
}

fn list(server: &Server, machine: &Machine) -> Words {
    let mut lines = vec![];
    let mut next = machine.online.player_from(0);
    while let Some(number) = next {
        if let Some(player) = machine.online.player(number) {
            let identity = server.identity_of(number);
            let identity = identity.map_or_else(String::new, |identity| identity.to_string());
            let admin = if player.about.is_admin { " admin" } else { "" };
            let (name, ping) = (&player.about.name, player.ping);
            lines.push(format!("{number} {name} {ping} ms{admin} {identity}"));
        }
        next = machine.online.player_from(number + 1);
    }
    if lines.is_empty() {
        return say!("nobody is here", "没有人在");
    }
    let lines = lines.join("\n");
    Words { en: lines.clone(), zh: lines }
}
