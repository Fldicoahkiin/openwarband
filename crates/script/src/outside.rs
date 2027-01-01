//! What scripts have to do with the world outside: the options and keys of the player, and what is asked of
//! whoever shows the game.

use crate::machine::{Does, Given, Machine};
use std::collections::BTreeSet;

/// What the player has chosen. It belongs to the player, so it is not part of a saved game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Hundredths of the damage that are left.
    pub damage_to_player: i64,
    pub damage_to_friends: i64,
    /// 0 is good, 1 is average, and 2 is poor.
    pub combat_ai: i64,
    pub campaign_ai: i64,
    /// From 0, the slowest, to 4.
    pub combat_speed: i64,
    /// From 0 to 10000. 1000 is what the slider of the original goes up to.
    pub battle_size: i64,
    /// Every loss in a battle is told.
    pub verbose_casualties: i64,
    pub cheat_mode: i64,
    /// A hit on the head counts as in life.
    pub realistic_headshots: i64,
    /// The player changes scenes, and sees messages for that.
    pub edit_mode: i64,
    /// The banner of the player where several people play.
    pub banner: i64,
    /// What he is there: 0 is a man and 1 a woman in Native.
    pub skin: i64,
}

/// An option by its name, with its least and its most value.
type Named = (&'static str, fn(&mut Options) -> &mut i64, [i64; 2]);

/// Thousandths of the slider for the size of battles, at most.
const MOST_BATTLE: i64 = 10_000;

/// What the player can choose on the screen of the options.
const NAMED: [Named; 10] = [
    ("damage_to_player", |o| &mut o.damage_to_player, [0, 100]),
    ("damage_to_friends", |o| &mut o.damage_to_friends, [0, 100]),
    ("combat_ai", |o| &mut o.combat_ai, [0, 2]),
    ("campaign_ai", |o| &mut o.campaign_ai, [0, 2]),
    ("combat_speed", |o| &mut o.combat_speed, [0, 4]),
    ("battle_size", |o| &mut o.battle_size, [0, MOST_BATTLE]),
    ("verbose_casualties", |o| &mut o.verbose_casualties, [0, 1]),
    ("cheat_mode", |o| &mut o.cheat_mode, [0, 1]),
    ("realistic_headshots", |o| &mut o.realistic_headshots, [0, 1]),
    ("edit_mode", |o| &mut o.edit_mode, [0, 1]),
];

impl Options {
    /// All that the player can choose, by name.
    pub fn all(&mut self) -> Vec<(&'static str, i64)> {
        NAMED.iter().map(|(name, which, _)| (*name, *which(self))).collect()
    }

    /// Chooses something by its name. False if there is nothing of this name.
    pub fn choose(&mut self, name: &str, value: f64) -> bool {
        let Some((_, which, [least, most])) = NAMED.iter().find(|(known, ..)| *known == name)
        else {
            return false;
        };
        // What is no number counts as the least.
        *which(self) = (value.round() as i64).clamp(*least, *most);
        true
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            damage_to_player: 50,
            damage_to_friends: 75,
            combat_ai: 1,
            campaign_ai: 1,
            combat_speed: 2,
            battle_size: 500,
            verbose_casualties: 0,
            cheat_mode: 0,
            realistic_headshots: 0,
            edit_mode: 0,
            banner: 0,
            skin: 0,
        }
    }
}

/// The keys of the player, by the numbers of `header_triggers.py`. Whoever reads the keyboard fills this in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    pub down: BTreeSet<i64>,
    /// Those that have gone down since the last time triggers ran.
    pub clicked: BTreeSet<i64>,
    pub released: BTreeSet<i64>,
    /// The two keys for each thing that the player can do, by `gk_` in `header_triggers.py`. 0 is none.
    pub mapped: [[i64; 2]; GAME_KEYS],
    /// Up to two keys that have to be held together with each of them. 0 is none.
    pub modifiers: [[i64; 2]; GAME_KEYS],
    /// Things to do that scripts have taken over, and those that they let pass once.
    pub disabled: BTreeSet<i64>,
    pub omitted: BTreeSet<i64>,
}

/// How many `gk_` WSE2 has. The original has the first 52 of them.
const GAME_KEYS: usize = 95;

/// How many keys there are.
const KEYS: i64 = 256;

impl Default for Keys {
    fn default() -> Self {
        let none = BTreeSet::new;
        let mut mapped = [[0; 2]; GAME_KEYS];
        for (at, key) in USUAL {
            mapped[at][0] = key;
        }
        let (down, clicked, released) = (none(), none(), none());
        let modifiers = [[0; 2]; GAME_KEYS];
        Self { down, clicked, released, mapped, modifiers, disabled: none(), omitted: none() }
    }
}

/// The keys that a player has who has changed nothing: moving, acting, weapons, looking, orders, groups, talk
/// and windows.
#[rustfmt::skip]
const USUAL: [(usize, i64); 44] = [
    (0, 0x11), (1, 0x1f), (2, 0x1e), (3, 0x20), (4, 0x21), (5, 0x39), (6, 0xe0), (7, 0xe1), (8, 0x12),
    (9, 0x2d), (14, 0xee), (15, 0xef), (16, 0x22), (18, 0x0f), (19, 0x2a), (20, 0x29), (21, 0x13),
    (22, 0x0e), (23, 0x3b), (24, 0x3c), (25, 0x3d), (26, 0x3e), (27, 0x3f), (28, 0x40), (29, 0x0b),
    (30, 0x02), (31, 0x03), (32, 0x04), (33, 0x05), (34, 0x06), (35, 0x07), (36, 0x08), (37, 0x09),
    (38, 0x0a), (41, 0x14), (42, 0x15), (43, 0x2e), (44, 0x17), (45, 0x19), (46, 0x10), (47, 0x26),
    (49, 0x2c), (50, 0x41), (51, 0x42),
];

impl Keys {
    /// Whether one of the keys for something to do is among these, while those are held that belong to it.
    fn has(&self, game_key: i64, keys: &BTreeSet<i64>) -> bool {
        let Some(at) = usize::try_from(game_key).ok().filter(|at| *at < GAME_KEYS) else {
            return false;
        };
        let is_held = |key: &i64| *key == 0 || self.down.contains(key);
        self.mapped[at].iter().any(|key| *key != 0 && keys.contains(key))
            && self.modifiers[at].iter().all(is_held)
    }

    /// The same for a script that asks. It holds for something to do that is not there.
    fn says(&self, game_key: i64, keys: &BTreeSet<i64>) -> bool {
        !is_game_key(game_key) || self.has(game_key, keys)
    }

    /// Whether the game itself does this now. Scripts can take that over.
    pub fn acts(&self, game_key: i64) -> bool {
        !self.disabled.contains(&game_key)
            && !self.omitted.contains(&game_key)
            && self.has(game_key, &self.down)
    }

    /// Whether the player has just asked the game itself for this.
    pub fn clicks(&self, game_key: i64) -> bool {
        !self.disabled.contains(&game_key)
            && !self.omitted.contains(&game_key)
            && self.has(game_key, &self.clicked)
    }

    /// The key for something to do: the first or the second one, or those that have to be held with it.
    fn asked(&self, game_key: i64, other: i64, modifier: i64) -> Option<i64> {
        let at = usize::try_from(game_key).ok().filter(|at| *at < GAME_KEYS)?;
        let other = usize::try_from(other).ok().filter(|other| *other < 2)?;
        match usize::try_from(modifier).ok()?.checked_sub(1) {
            None => Some(self.mapped[at][other]),
            Some(modifier) => self.modifiers[at].get(modifier).copied(),
        }
    }

    fn key(&self, game_key: i64, other: bool) -> i64 {
        let mapped = usize::try_from(game_key).ok().and_then(|at| self.mapped.get(at));
        mapped.map_or(0, |two| two[usize::from(other)])
    }
}

impl Keys {
    /// What the first or the other key for something is called, or nothing if there is none.
    pub fn name(&self, game_key: i64, other: bool) -> String {
        let key = self.key(game_key, other);
        if key == 0 { String::new() } else { name_of(key) }
    }
}

fn is_game_key(number: i64) -> bool {
    (0..GAME_KEYS as i64).contains(&number)
}

/// What a key is called, for the player.
fn name_of(key: i64) -> String {
    const LETTERS: [(i64, &str); 4] =
        [(0x02, "1234567890"), (0x10, "QWERTYUIOP"), (0x1e, "ASDFGHJKL"), (0x2c, "ZXCVBNM")];
    let letter = LETTERS.iter().find_map(|(first, row)| {
        row.chars().nth(usize::try_from(key - first).ok()?).map(String::from)
    });
    letter.unwrap_or_else(|| {
        match key {
            0 => "",
            0x0e => "Backspace",
            0x0f => "Tab",
            0x1c => "Enter",
            0x1d | 0x9d => "Ctrl",
            0x29 => "`",
            0x2a | 0x36 => "Shift",
            0x38 | 0xb8 => "Alt",
            0x39 => "Space",
            0x3b..=0x44 => return format!("F{}", key - 0x3a),
            0x57 | 0x58 => return format!("F{}", key - 0x4c),
            0xc8 => "Up",
            0xcb => "Left",
            0xcd => "Right",
            0xd0 => "Down",
            0xe0 => "Left Mouse Button",
            0xe1 => "Right Mouse Button",
            0xe2 => "Middle Mouse Button",
            0xee => "Mouse Scroll Up",
            0xef => "Mouse Scroll Down",
            _ => return format!("Key {key}"),
        }
        .into()
    })
}

/// The version of the game that WSE2 is made of, 1.174. Viking Conquest does not begin with less than 1.170.
const VERSION: i64 = 1174;

type Choice = fn(&mut Options) -> &mut i64;

fn choice(m: &mut Machine, v: Given, which: Choice) -> bool {
    let value = *which(&mut m.options);
    m.put(v, 0, value);
    true
}

fn choose(m: &mut Machine, v: Given, which: Choice, most: i64) -> bool {
    *which(&mut m.options) = m.get(v, 0).clamp(0, most);
    true
}

/// Turns something on or off.
fn switch(m: &mut Machine, v: Given, which: Choice) -> bool {
    *which(&mut m.options) = i64::from(m.get(v, 0) != 0);
    true
}

/// What the three choices for damage mean, in hundredths. They are the same for the player and his friends.
const DAMAGE: [i64; 3] = [25, 50, 100];

/// The present choice, or hundredths if they are asked for.
fn damage(m: &mut Machine, v: Given, which: Choice) -> bool {
    let hundredths = *which(&mut m.options);
    let choice = [50, 75].iter().filter(|least| hundredths >= **least).count() as i64;
    m.put(v, 0, if m.get(v, 1) != 0 { hundredths } else { choice });
    true
}

impl Options {
    /// How hard the fight is for the player: 0 is the easiest, and 2 is as in life.
    pub(crate) fn difficulty(&self) -> i64 {
        DAMAGE.iter().position(|choice| self.damage_to_player <= *choice).unwrap_or(2) as i64
    }
}

/// A choice that is not there changes nothing.
fn choose_damage(m: &mut Machine, v: Given, which: Choice) -> bool {
    let value = m.get(v, 0);
    let chosen = match m.get(v, 1) != 0 {
        true => Some(value).filter(|value| (0..=100).contains(value)),
        false => usize::try_from(value).ok().and_then(|at| DAMAGE.get(at).copied()),
    };
    chosen.into_iter().for_each(|chosen| *which(&mut m.options) = chosen);
    true
}

/// Whether a key is among these. It holds for one that is not there.
fn holds(key: i64, keys: &BTreeSet<i64>) -> bool {
    !(0..KEYS).contains(&key) || keys.contains(&key)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("key_is_down", |m, v| holds(m.get(v, 0), &m.keys.down)),
    ("key_clicked", |m, v| holds(m.get(v, 0), &m.keys.clicked)),
    ("key_released", |m, v| holds(m.get(v, 0), &m.keys.released)),
    ("game_key_is_down", |m, v| m.keys.says(m.get(v, 0), &m.keys.down)),
    ("game_key_clicked", |m, v| m.keys.says(m.get(v, 0), &m.keys.clicked)),
    ("game_key_released", |m, v| m.keys.says(m.get(v, 0), &m.keys.released)),
    ("game_key_get_key", |m, v| {
        let key = m.keys.asked(m.get(v, 1), m.get(v, 2), m.get(v, 3));
        key.into_iter().for_each(|key| m.put(v, 0, key));
        true
    }),
    ("game_key_get_mapped_key_name", |m, v| {
        let key = m.keys.asked(m.get(v, 1), m.get(v, 2), 0);
        key.into_iter().for_each(|key| m.put_text(v, 0, name_of(key)));
        true
    }),
    ("game_key_set_disabled", |m, v| {
        let key = m.get(v, 0);
        if is_game_key(key) {
            let (off, disabled) = (m.get(v, 1) != 0, &mut m.keys.disabled);
            _ = if off { disabled.insert(key) } else { disabled.remove(&key) };
        }
        true
    }),
    ("game_key_is_disabled", |m, v| m.keys.disabled.contains(&m.get(v, 0))),
    ("omit_key_once", |m, v| {
        let key = m.get(v, 0).clamp(0, GAME_KEYS as i64);
        m.keys.omitted.insert(key);
        true
    }),
    ("clear_omitted_keys", |m, _| {
        m.keys.omitted.clear();
        true
    }),
    ("options_get_damage_to_player", |m, v| damage(m, v, |o| &mut o.damage_to_player)),
    ("options_set_damage_to_player", |m, v| choose_damage(m, v, |o| &mut o.damage_to_player)),
    ("options_get_damage_to_friends", |m, v| damage(m, v, |o| &mut o.damage_to_friends)),
    ("options_set_damage_to_friends", |m, v| choose_damage(m, v, |o| &mut o.damage_to_friends)),
    ("options_get_combat_ai", |m, v| choice(m, v, |o| &mut o.combat_ai)),
    ("options_set_combat_ai", |m, v| choose(m, v, |o| &mut o.combat_ai, 2)),
    ("options_get_campaign_ai", |m, v| choice(m, v, |o| &mut o.campaign_ai)),
    ("options_set_campaign_ai", |m, v| choose(m, v, |o| &mut o.campaign_ai, 2)),
    ("game_get_reduce_campaign_ai", |m, v| choice(m, v, |o| &mut o.campaign_ai)),
    ("options_get_combat_speed", |m, v| choice(m, v, |o| &mut o.combat_speed)),
    ("options_set_combat_speed", |m, v| choose(m, v, |o| &mut o.combat_speed, 4)),
    ("options_get_battle_size", |m, v| choice(m, v, |o| &mut o.battle_size)),
    ("options_set_battle_size", |m, v| {
        let size = m.get(v, 0);
        if (0..=MOST_BATTLE).contains(&size) {
            m.options.battle_size = size;
        }
        true
    }),
    ("options_get_verbose_casualties", |m, v| choice(m, v, |o| &mut o.verbose_casualties)),
    ("options_set_verbose_casualties", |m, v| switch(m, v, |o| &mut o.verbose_casualties)),
    ("options_get_cheat_mode", |m, v| choice(m, v, |o| &mut o.cheat_mode)),
    ("options_set_cheat_mode", |m, v| switch(m, v, |o| &mut o.cheat_mode)),
    ("options_get_realistic_headshots", |m, v| choice(m, v, |o| &mut o.realistic_headshots)),
    ("options_set_realistic_headshots", |m, v| switch(m, v, |o| &mut o.realistic_headshots)),
    ("game_in_multiplayer_mode", |_, _| false),
    ("get_operation_set_version", |m, v| {
        m.put(v, 0, VERSION);
        true
    }),
    ("set_show_messages", |m, v| {
        m.state.show_messages = m.get(v, 0) != 0;
        true
    }),
];

/// These change nothing that a script can see. They are told to whoever shows the game, with their values.
pub(crate) const ASKED: &[&str] = &[
    "ai_mesh_face_group_show_hide",
    "ai_mesh_face_group_translate",
    "auto_save",
    "change_screen_buy_mercenaries",
    "change_screen_controls",
    "change_screen_equip_other",
    "change_screen_exchange_members",
    "change_screen_exchange_with_party",
    "change_screen_give_members",
    "change_screen_loot",
    "change_screen_notes",
    "change_screen_options",
    "change_screen_quit",
    "change_screen_trade",
    "change_screen_trade_prisoners",
    "change_screen_training",
    "change_screen_view_character",
    "close_item_details",
    "conversation_screen_auto_update_choice",
    "encounter_attack",
    "end_current_battle",
    "execute_server_console_command",
    "item_set_horse_skeleton_model",
    "make_screenshot",
    "music_set_culture",
    "music_set_situation",
    "play_bink_file",
    "play_cue_track",
    "play_sound",
    "play_track",
    "player_anticheat_report",
    "rebuild_shadow_map",
    "send_message_to_url",
    "server_add_message_to_log",
    "set_camera_follow_party",
    "set_forced_lod",
    "set_physics_delta_time",
    "set_postfx",
    "set_river_shader_to_mud",
    "set_shader_param_float",
    "set_shader_param_float4",
    "set_shader_param_float4x4",
    "set_shader_param_int",
    "set_show_crosshair",
    "set_show_use_tooltip",
    "shell_open_url",
    "show_hud",
    "show_item_details",
    "show_item_details_with_modifier",
    "show_troop_details",
    "skeleton_model_clean_body_sections",
    "skeleton_model_set_bone_body_section",
    "skin_set_blood_color",
    "stop_all_sounds",
    "stop_sound_channel",
    "talk_info_set_line",
    "talk_info_set_relation_bar",
    "talk_info_show",
    "tutorial_box",
    "tutorial_message",
    "tutorial_message_set_background",
    "tutorial_message_set_center_justify",
    "tutorial_message_set_position",
    "tutorial_message_set_size",
    "update_material",
];
