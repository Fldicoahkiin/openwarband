//! What whoever shows the game asks the module about, and what he tells it. All of these are scripts that begin
//! with `game_`. A module does not have to have them, and then there is a usual answer.

use crate::{
    campaign::About,
    machine::Machine,
    state::Position,
    text::{MOST_TEXT, REGISTERS, within},
};

/// Lines of the page with statistics, texts about one item, and options of a mission that are asked for.
const MOST_LINES: i64 = 64;
const ITEM_TEXTS: i64 = 8;
const MOST_OPTIONS: i64 = 64;

/// The player meets this party when he wants to camp, and a script turns that into a menu.
pub const CAMP: i64 = 2;

/// The party of the player gets its name from his, so it has a limit as well.
const LONGEST_NAME: usize = 256;

/// Something about a mission that the server can set, as the module describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionOption {
    pub number: i64,
    pub value: i64,
    pub text: String,
}

impl Machine {
    /// Runs one of these scripts. False if the module does not have it.
    pub(crate) fn tell_module(&mut self, script: &str, values: &[i64]) -> bool {
        let part = self.program().named(script);
        part.is_some_and(|part| {
            self.run(part, values);
            true
        })
    }

    /// The text that a script leaves behind with `set_result_string`, and its result if it sets one.
    fn result_of(&mut self, script: &str, values: &[i64]) -> (Option<String>, Option<i64>) {
        (self.result_text, self.result) = (None, None);
        self.tell_module(script, values);
        (self.result_text.take(), self.result.take())
    }

    /// The text that a script leaves behind in the first register.
    fn text_of(&mut self, script: &str, values: &[i64]) -> Option<String> {
        self.state.strings[0].clear();
        self.tell_module(script, values).then(|| self.state.strings[0].clone())
    }

    /// Somebody has written something: to all, or to his team. The module may give other words for it, or keep it from
    /// everybody, and then there is no answer. It is asked on the server, and wherever it would be shown.
    pub fn hear_chat(&mut self, from: i64, text: &str, is_for_team: bool) -> Option<String> {
        const SCRIPT: &str = "wse_chat_message_received";
        if self.program().named(SCRIPT).is_none() {
            return Some(text.to_owned());
        }
        self.state.strings[0] = text.to_owned();
        let (other, result) = self.result_of(SCRIPT, &[from, is_for_team.into()]);
        let text = other.unwrap_or_else(|| text.to_owned());
        (result.unwrap_or(0) == 0).then(|| within(&text, MOST_TEXT).to_owned())
    }

    /// A server was given a line that is no command of its own. The answer is what the module says about it, or nothing
    /// if the module does not know it either.
    pub fn hear_command(&mut self, line: &str) -> Option<String> {
        self.state.strings[0] = within(line, MOST_TEXT).to_owned();
        // It was written where the server runs, and nobody has taken it apart.
        let (text, result) = self.result_of("wse_console_command_received", &[0, 0]);
        let text = text.filter(|text| !text.is_empty());
        (result.unwrap_or(0) != 0)
            .then(|| text.unwrap_or_else(|| "Module command executed".to_owned()))
    }

    /// The game was saved, or should have been, or goes on from where it was saved. The number is that of the place.
    pub fn tell_saved(&mut self, number: i64) {
        self.tell_module("wse_game_saved", &[number]);
    }

    pub fn tell_loaded(&mut self, number: i64) {
        self.tell_module("wse_savegame_loaded", &[number]);
        self.settle();
    }

    /// A window is about to open, by the number that scripts have for it, its kind, and the troop that it is about. If
    /// the module wants to show a presentation instead, that is asked for, and the answer is false.
    pub fn may_open(&mut self, window: i64, kind: i64, troop: i64) -> bool {
        let (_, result) = self.result_of("wse_window_opened", &[window, kind, troop]);
        let other = result.and_then(|other| usize::try_from(other).ok());
        let other = other.filter(|other| *other < self.data().presentations.len());
        other.is_none_or(|other| {
            if let Err(why) = self.screens.ask(other as i64) {
                self.complain(why);
            }
            false
        })
    }

    /// How an amount of money is written.
    pub fn money_text(&mut self, amount: i64) -> String {
        let (text, _) = self.result_of("game_get_money_text", &[amount]);
        text.unwrap_or_else(|| amount.to_string())
    }

    /// The present day as the module writes it. Scripts that write into the log do not expect their registers to
    /// change, so they get them back.
    pub fn date_text(&mut self) -> String {
        if self.program().named("game_get_date_text").is_none() {
            return String::new();
        }
        self.spend(self.state.strings.iter().map(String::len).sum());
        let kept = (self.state.registers.clone(), self.state.strings.clone());
        let result = self.result.take();
        let hours = self.state.campaign.hours as i64;
        let (text, _) = self.result_of("game_get_date_text", &[hours / 24, hours]);
        (self.state.registers, self.state.strings) = kept;
        self.result = result;
        within(&text.unwrap_or_default(), LONGEST_NAME).to_owned()
    }

    /// What stands below the numbers of an item: a text and its colour, which is 0 for the usual one.
    pub fn item_texts(&mut self, item: i64, modifier: i64) -> Vec<(String, i64)> {
        let line = |number| {
            let values = [item, number, modifier];
            let (text, color) = self.result_of("game_get_item_extra_text", &values);
            Some((text?, color.unwrap_or(0)))
        };
        (0..ITEM_TEXTS).filter_map(line).collect()
    }

    /// The page with statistics, line by line.
    pub fn statistics(&mut self) -> Vec<String> {
        let line = |number| self.result_of("game_get_statistics_line", &[number]).0;
        (0..MOST_LINES).map_while(line).collect()
    }

    /// A note as the player reads it. The module can say something else than what has been noted.
    pub fn note(&mut self, about: About, which: i64, number: i64) -> Option<String> {
        let script = match about {
            About::Troop => "game_get_troop_note",
            About::Party => "game_get_center_note",
            About::Faction => "game_get_faction_note",
            About::Quest => "game_get_quest_note",
            About::Info => "game_get_info_page_note",
        };
        let (_, says) = self.result_of(script, &[which, number]);
        if says.is_some_and(|says| says != 0) {
            return Some(self.state.strings[0].clone());
        }
        self.state.campaign.notes.get(about, which, number).map(|note| note.text.clone())
    }

    /// What the player reads before he uses something in a scene.
    pub fn use_text(&mut self, prop: i64) -> Option<String> {
        self.text_of("game_get_use_string", &[prop])
    }

    pub fn scene_name(&mut self, scene: i64) -> Option<String> {
        self.text_of("game_get_scene_name", &[scene])
    }

    pub fn mission_name(&mut self, template: i64) -> Option<String> {
        self.text_of("game_get_mission_template_name", &[template])
    }

    /// Whether the player may cheat.
    pub fn may_cheat(&mut self) -> bool {
        self.options.cheat_mode != 0
            || self.consult("game_get_cheat_mode", &[]).is_some_and(|mode| mode != 0)
    }

    /// The player has asked for the menu of cheats.
    pub fn show_cheats(&mut self) {
        self.tell_module("game_enable_cheat_menu", &[]);
        self.settle();
    }

    /// The player wants to camp. The module can do that by itself, and says so with a result that is not 0.
    pub fn camp(&mut self) {
        let own = self.state.campaign.main_party;
        let (_, result) = self.result_of("wse_camp_button_clicked", &[own]);
        if result.unwrap_or(0) == 0 {
            self.state.campaign.shown.encounter(CAMP, false);
        }
        self.settle();
    }

    /// Hands a command of a server without a player to the module, as a number with its values. The answer is what
    /// it says about that.
    pub fn command(&mut self, command: i64, values: [i64; 2]) -> Option<String> {
        self.text_of("game_get_console_command", &[command, values[0], values[1]])
    }

    /// The player has chosen a name.
    pub fn name_player(&mut self, name: &str) {
        let name = within(name, LONGEST_NAME).to_owned();
        let player = self.state.campaign.player_troop;
        if let Some(player) = self.state.campaign.troop_mut(player) {
            (player.name, player.plural) = (name.clone(), name);
        }
        self.tell_module("game_reset_player_party_name", &[]);
    }

    /// The first kind of game that several people can play, and how many there are.
    pub fn game_types(&mut self) -> std::ops::Range<i64> {
        self.state.registers[1] = 0;
        let first = self.tell_module("game_get_multiplayer_game_type_enum", &[]);
        let [first_type, count] = [self.state.registers[0], self.state.registers[1]];
        if first { first_type..first_type.saturating_add(count.clamp(0, MOST_LINES)) } else { 0..0 }
    }

    /// The mission template of such a kind of game.
    pub fn mission_of_type(&mut self, game_type: i64) -> Option<i64> {
        let mission = self.consult("game_multiplayer_get_game_type_mission_template", &[game_type]);
        mission.filter(|mission| *mission >= 0)
    }

    /// What the server can set for a mission.
    pub fn mission_options(&mut self, template: i64) -> Vec<MissionOption> {
        let option = |number| {
            let values = [template, number];
            let asks = "game_get_multiplayer_server_option_for_mission_template";
            let (_, is_there) = self.result_of(asks, &values);
            is_there.filter(|is_there| *is_there != 0)?;
            let value = self.state.registers[0];
            let says = "game_multiplayer_server_option_for_mission_template_to_string";
            let text = self.text_of(says, &[template, number, value]).unwrap_or_default();
            Some(MissionOption { number, value, text })
        };
        (0..MOST_OPTIONS).filter_map(option).collect()
    }

    /// The server somewhere else has ended the mission.
    pub fn mission_ended_there(&mut self) {
        self.tell_module("game_set_multiplayer_mission_end", &[]);
    }

    /// The player offers somebody a duel.
    pub fn offer_duel(&mut self, agent: i64) {
        self.tell_module("game_multiplayer_event_duel_offered", &[agent]);
    }

    /// The answer to a request of `send_message_to_url`, such as `12|Player|100`.
    pub fn url_response(&mut self, answer: &str) {
        let counts = self.split_answer(answer);
        self.tell_module("game_receive_url_response", &counts);
    }

    /// Puts the numbers of an answer into the registers for numbers, and everything else into those for texts.
    /// It says how many there were of each.
    pub(crate) fn split_answer(&mut self, answer: &str) -> [i64; 2] {
        let (mut numbers, mut texts) = (0, 0);
        for part in answer.split('|') {
            // Nothing between two bars is 0.
            let number = if part.is_empty() { Ok(0) } else { part.trim().parse::<i64>() };
            // They have 32 bits.
            if let Ok(number) = number.map(|number| i64::from(number as i32)) {
                if numbers < REGISTERS {
                    self.state.registers[numbers] = number;
                    numbers += 1;
                }
            } else if texts < REGISTERS {
                self.state.strings[texts] = within(part, MOST_TEXT).to_owned();
                texts += 1;
            }
        }
        [numbers as i64, texts as i64]
    }

    /// The ship of the player has reached the shore, next to this place on land.
    pub(crate) fn disembark(&mut self, land: [f32; 2]) {
        let place = self.data().map.stand(land);
        self.state.positions[0] = Position { place, ..Position::default() };
        self.tell_module("game_on_disembark", &[]);
    }
}
