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
    /// From 0 to 1000.
    pub battle_size: i64,
    /// Every loss in a battle is told.
    pub verbose_casualties: i64,
    pub cheat_mode: i64,
    /// A hit on the head counts as in life.
    pub realistic_headshots: i64,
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
        }
    }
}

/// The keys of the player, by the numbers of `header_triggers.py`. Whoever reads the keyboard fills this in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub down: BTreeSet<i64>,
    /// Those that have gone down since the last time triggers ran.
    pub clicked: BTreeSet<i64>,
    pub released: BTreeSet<i64>,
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

/// What the three choices for damage mean, in hundredths.
const TO_PLAYER: [i64; 3] = [25, 50, 100];
const TO_FRIENDS: [i64; 3] = [50, 75, 100];

/// The present choice, or hundredths if they are asked for.
fn damage(m: &mut Machine, v: Given, which: Choice, choices: [i64; 3]) -> bool {
    let hundredths = *which(&mut m.options);
    let choice = choices.iter().position(|choice| hundredths <= *choice).unwrap_or(2) as i64;
    m.put(v, 0, if m.get(v, 1) != 0 { hundredths } else { choice });
    true
}

fn choose_damage(m: &mut Machine, v: Given, which: Choice, choices: [i64; 3]) -> bool {
    let value = m.get(v, 0);
    let in_hundredths = m.get(v, 1) != 0;
    *which(&mut m.options) =
        if in_hundredths { value.clamp(0, 100) } else { choices[value.clamp(0, 2) as usize] };
    true
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("key_is_down", |m, v| m.keys.down.contains(&m.get(v, 0))),
    ("key_clicked", |m, v| m.keys.clicked.contains(&m.get(v, 0))),
    ("key_released", |m, v| m.keys.released.contains(&m.get(v, 0))),
    ("options_get_damage_to_player", |m, v| damage(m, v, |o| &mut o.damage_to_player, TO_PLAYER)),
    ("options_set_damage_to_player", |m, v| {
        choose_damage(m, v, |o| &mut o.damage_to_player, TO_PLAYER)
    }),
    ("options_get_damage_to_friends", |m, v| {
        damage(m, v, |o| &mut o.damage_to_friends, TO_FRIENDS)
    }),
    ("options_set_damage_to_friends", |m, v| {
        choose_damage(m, v, |o| &mut o.damage_to_friends, TO_FRIENDS)
    }),
    ("options_get_combat_ai", |m, v| choice(m, v, |o| &mut o.combat_ai)),
    ("options_set_combat_ai", |m, v| choose(m, v, |o| &mut o.combat_ai, 2)),
    ("options_get_campaign_ai", |m, v| choice(m, v, |o| &mut o.campaign_ai)),
    ("options_set_campaign_ai", |m, v| choose(m, v, |o| &mut o.campaign_ai, 2)),
    ("game_get_reduce_campaign_ai", |m, v| choice(m, v, |o| &mut o.campaign_ai)),
    ("options_get_combat_speed", |m, v| choice(m, v, |o| &mut o.combat_speed)),
    ("options_set_combat_speed", |m, v| choose(m, v, |o| &mut o.combat_speed, 4)),
    ("options_get_battle_size", |m, v| choice(m, v, |o| &mut o.battle_size)),
    ("options_set_battle_size", |m, v| choose(m, v, |o| &mut o.battle_size, 1000)),
    ("options_get_verbose_casualties", |m, v| choice(m, v, |o| &mut o.verbose_casualties)),
    ("options_set_verbose_casualties", |m, v| choose(m, v, |o| &mut o.verbose_casualties, 1)),
    ("options_get_cheat_mode", |m, v| choice(m, v, |o| &mut o.cheat_mode)),
    ("options_set_cheat_mode", |m, v| choose(m, v, |o| &mut o.cheat_mode, 1)),
    ("options_get_realistic_headshots", |m, v| choice(m, v, |o| &mut o.realistic_headshots)),
    ("options_set_realistic_headshots", |m, v| choose(m, v, |o| &mut o.realistic_headshots, 1)),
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
    "music_set_culture",
    "music_set_situation",
    "play_cue_track",
    "play_sound",
    "play_track",
    "question_box",
    "set_shader_param_float",
    "set_shader_param_float4",
    "set_shader_param_int",
    "show_item_details",
    "show_item_details_with_modifier",
    "show_troop_details",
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
];
