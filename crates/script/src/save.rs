//! Writes the state of a game into a file, and reads it again.
//!
//! The file is JSON, and every value has its name. A field that an older file does not have gets its usual
//! value, and one that nobody knows any more is passed over, so that fields can come and go without a new
//! version. The version goes up when a field gets another meaning.
//!
//! Scripts know troops, items and so on only by their numbers. A file therefore holds the names in their
//! order. A module may get more of them behind the others, and its saved games go on. If something was put in
//! between or taken away, the numbers would mean something else, and the file is refused.

use crate::{
    campaign::{MOST_PARTIES, Names},
    clock::Twister,
    machine::Machine,
    state::{Kind, State},
    steps::FASTEST_REST,
    text::{MOST_TEXT, REGISTERS, within},
};
use openwarband_module::{Layers, Problem};
use openwarband_words::{Words, say};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const VERSION: u32 = 1;

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    /// Which engine has written it. For people.
    engine: &'a str,
    /// What lay over the module.
    layers: &'a Layers,
    names: &'a Names,
    state: &'a State,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

#[derive(Deserialize)]
struct Over {
    #[serde(default)]
    layers: Layers,
}

/// What lay over the module when a game was saved, and which numbers it had. A module has to be laid in the same
/// way for the game to go on.
pub fn layers_of(file: &[u8]) -> Result<Layers, Problem> {
    serde_json::from_slice(file).map(|over: Over| over.layers).map_err(broken)
}

fn broken(error: serde_json::Error) -> Problem {
    let what = say!(
        "this is no saved game, or it is damaged: {error}",
        "这不是存档，或者已经损坏：{error}"
    );
    Problem::new(error.line() as u32, what)
}

/// Tells the player that a saved game has other plugins, and how it goes on with them all the same. Nothing if they
/// are the same.
fn other_plugins(saved: &Layers, now: &Layers) -> Option<Problem> {
    let (gone, new) = (saved.lacking_in(now).join(", "), now.lacking_in(saved).join(", "));
    let what = match (gone.is_empty(), new.is_empty()) {
        (true, true) if saved.added == now.added => return None,
        (true, true) => say!(
            "This game was saved with the same plugins, but their order or what they bring has changed since then",
            "存这个档时插件是一样的，但它们的次序或内容后来变了"
        ),
        (false, true) => say!(
            "This game was saved with plugins that are missing now: {gone}",
            "存这个档时开着的插件，现在没有：{gone}"
        ),
        (true, false) => say!(
            "This game was saved without plugins that are on now: {new}",
            "现在开着的插件，存这个档时还没有：{new}"
        ),
        (false, false) => say!(
            "This game was saved with other plugins. Missing now: {gone}. New since then: {new}",
            "存这个档时用的插件和现在不一样。现在没有：{gone}。现在多了：{new}"
        ),
    };
    Some(Problem::new(0, what).hint(say!(
        "Leave the game and start it with `--load` and the name of this saved game, and it goes on.",
        "退出游戏，启动时加上 `--load` 和这个存档的名称，就能接着玩。"
    )))
}

#[derive(Deserialize)]
struct Found {
    names: Names,
    state: State,
}

fn wrong(what: Words) -> Problem {
    Problem::new(0, what)
}

/// The names have to begin with those of the file.
fn fits(what: &Words, known: &[String], saved: &[String], more: bool) -> Result<(), Problem> {
    if let Some(at) = (0..saved.len()).find(|at| known.get(*at) != Some(&saved[*at])) {
        let (was, is) = (&saved[at], known.get(at).map_or("-", String::as_str));
        let (en, zh) = (&what.en, &what.zh);
        return Err(wrong(say!(
            "the module has changed: number {at} of the {en} was `{was}` when the game was saved, and is `{is}` now",
            "模组改过了：存档时第 {at} 个{zh}是 `{was}`，现在是 `{is}`"
        ))
        .hint(say!(
            "New ones have to come behind the others for saved games to go on.",
            "新增的要排在最后，旧存档才能继续。"
        )));
    }
    if !more && known.len() != saved.len() {
        let (en, zh) = (&what.en, &what.zh);
        let (was, is) = (saved.len(), known.len());
        return Err(wrong(say!(
            "the module has changed: it had {was} {en} when the game was saved, and has {is} now",
            "模组改过了：存档时有 {was} 个{zh}，现在有 {is} 个"
        )));
    }
    Ok(())
}

impl Names {
    fn go_on_from(&self, saved: &Self) -> Result<(), Problem> {
        for (what, known, saved, more) in [
            (say!("troops", "兵种"), &self.troops, &saved.troops, true),
            (say!("items", "物品"), &self.items, &saved.items, true),
            (say!("factions", "势力"), &self.factions, &saved.factions, true),
            (say!("quests", "任务"), &self.quests, &saved.quests, true),
            (say!("scenes", "场景"), &self.scenes, &saved.scenes, true),
            (say!("party templates", "队伍模板"), &self.templates, &saved.templates, true),
            (say!("global variables", "全局变量"), &self.globals, &saved.globals, true),
            // Behind those of the module come the ones that were made in the game.
            (say!("parties", "队伍"), &self.parties, &saved.parties, false),
        ] {
            fits(&what, known, saved, more)?;
        }
        Ok(())
    }
}

impl State {
    /// Whatever a file says, there are as many registers and so on as scripts can count on.
    fn repair(&mut self, module: &Self) {
        self.registers.resize(REGISTERS, 0);
        self.strings.resize(REGISTERS, String::new());
        for text in &mut self.strings {
            text.truncate(within(text, MOST_TEXT).len());
        }
        self.positions.resize_with(REGISTERS, Default::default);
        self.floats.resize(REGISTERS, 0.0);
        self.returned.truncate(16);
        self.timers.resize(REGISTERS, 0.0);
        self.twister = self.twister.take().filter(Twister::is_whole);
        self.objects.repair();
        self.multiplier = if self.multiplier == 0 { 100 } else { self.multiplier };
        // Without a number to begin with there would be no others.
        self.random = self.random.max(1);
        self.globals.resize(self.globals.len().max(module.globals.len()), 0);
        let (campaign, known) = (&mut self.campaign, &module.campaign);
        fn fill<T: Clone>(list: &mut Vec<T>, known: &[T]) {
            list.truncate(known.len());
            list.extend_from_slice(&known[list.len()..]);
        }
        fill(&mut campaign.troops, &known.troops);
        fill(&mut campaign.factions, &known.factions);
        for (faction, known) in campaign.factions.iter_mut().zip(&known.factions) {
            fill(&mut faction.relations, &known.relations);
        }
        fill(&mut campaign.quests, &known.quests);
        fill(&mut campaign.offered, &known.offered);
        if let Some(rest) = &mut campaign.rest {
            rest.speed = rest.speed.clamp(1, FASTEST_REST);
        }
        campaign.parties.truncate(MOST_PARTIES);
        campaign.own_parties = known.own_parties;
        if campaign.parties.len() < known.own_parties {
            campaign.parties.extend_from_slice(&known.parties[campaign.parties.len()..]);
        }
        let parties = campaign.parties.len();
        self.slots.resize_with(Kind::COUNT, Default::default);
        for (at, slots) in self.slots.iter_mut().enumerate() {
            let count = module.slots[at].things();
            slots.room(if at == Kind::Party as usize { parties } else { count });
        }
    }
}

impl Machine {
    /// What lies over the module.
    pub fn layers(&self) -> Arc<Layers> {
        self.folder.as_ref().map(|folder| folder.layers.clone()).unwrap_or_default()
    }

    /// The state of the game, for a file.
    pub fn save(&self) -> Vec<u8> {
        let (names, engine) = (&self.data().names, env!("CARGO_PKG_VERSION"));
        let layers = &*self.layers();
        let written = Written { version: VERSION, engine, layers, names, state: &self.state };
        serde_json::to_vec(&written).expect("a state is made of numbers, texts and lists only")
    }

    /// Goes on from a file. The module has to be opened already. If something is wrong, all stays as it is.
    pub fn load(&mut self, file: &[u8]) -> Result<(), Problem> {
        let Version { version } = serde_json::from_slice(file).map_err(broken)?;
        if version > VERSION {
            return Err(wrong(say!(
                "a newer engine has written it (version {version}, this one knows {VERSION})",
                "它由更新的引擎写成（版本 {version}，这个引擎只认识 {VERSION}）"
            )));
        }
        let mut found: Found = serde_json::from_slice(file).map_err(broken)?;
        let (saved, now) = (layers_of(file)?, self.layers());
        let same = self.data().names.go_on_from(&found.names);
        same.map_err(|problem| other_plugins(&saved, &now).unwrap_or(problem))?;
        // Texts, scripts, menus and so on are not among those names.
        if !now.numbers_as(&saved)
            && let Some(problem) = other_plugins(&saved, &now)
        {
            return Err(problem);
        }
        found.state.repair(&self.begun);
        found.state.campaign.shown.take_made(&mut self.state.campaign.shown);
        self.state = found.state;
        self.forget_windows();
        // It may have been saved in a scene, and goes on without that.
        self.undo_scene();
        for number in 0..self.state.campaign.troops.len() {
            if !self.state.campaign.troops[number].is_hero() {
                self.equip(number as i64);
            }
        }
        Ok(())
    }
}
