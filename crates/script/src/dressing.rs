//! What people in a scene have on them when the player looks at his things there, and what a mission leaves of the things
//! that people brought.

use crate::{
    battle::{BATTLE_MODE, Record},
    campaign::{AT_HAND, SPENT, Thing},
    dealing::{Goods, GoodsKind},
    machine::{Event, Machine},
    online::Role,
    troops::HORSE,
};
use openwarband_mission::{AgentId, Gear, Item, ItemKind, ItemType, Kind, WEAPON_SLOTS, itp};

/// `mtf_arena_fight` and `mtf_synch_inventory` in `header_mission_templates.py`.
const ARENA_FIGHT: i64 = 1;
const SYNCH_INVENTORY: i64 = 0x1_0000;

/// Types of items by `itp_type_`: what the player gets back behind each mission, what is thrown, and what others get back.
const REFILLED: [i64; 3] = [5, 6, 7];
const THROWN: i64 = 10;
const USED_UP: [i64; 5] = [5, 6, 7, THROWN, 18];

/// `imod_cracked`, `imod_battered`, `imod_lame` and `imod_swaybacked` in `header_item_modifiers.py`.
const CRACKED: i32 = 1;
const BATTERED: i32 = 5;
const LAME: i64 = 30;
const SWAYBACKED: i64 = 31;

/// How often a horse that has died under the player stays lame or is lost, and how often he hears what has become of a
/// shield that broke.
const SUFFERS: f64 = 0.2;

/// What the player came into a scene with.
#[derive(Clone, Debug, Default)]
pub(crate) struct Brought {
    horse: Option<AgentId>,
    /// He sat on it in the last step.
    rides: bool,
    shields: Vec<(u32, i32)>,
}

/// How many of these items are left, and how many there can be: shots, or points of a shield.
fn left_of(item: &Item, kinds: &[ItemKind]) -> [i32; 2] {
    match item.of(kinds).map_or(ItemType::None, |kind| kind.what) {
        ItemType::Shield => [item.hit_points, item.most_hit_points(kinds)],
        what if what.is_ammo() => [item.ammo, item.most_ammo(kinds)],
        _ => [0; 2],
    }
}

fn thing_of(item: Item, kinds: &[ItemKind]) -> Thing {
    let amount = match left_of(&item, kinds) {
        [left, most] if left >= most => 0,
        [left, _] if left <= 0 => SPENT,
        [left, _] => left.into(),
    };
    Thing { item: item.kind.into(), modifier: item.modifier.into(), amount }
}

fn item_of(thing: Thing, kinds: &[ItemKind]) -> Option<Item> {
    let mut item = Item::new(kinds, u32::try_from(thing.item).ok()?, thing.modifier as i32);
    if thing.amount != 0 {
        let left = i32::try_from(thing.amount.max(0)).unwrap_or(i32::MAX);
        match item.of(kinds)?.what {
            ItemType::Shield => item.hit_points = item.hit_points.min(left),
            what if what.is_ammo() => item.ammo = item.ammo.min(left),
            _ => {}
        }
    }
    Some(item)
}

/// What somebody has on him who has these things, of which the first ones are at hand.
pub(crate) fn gear_of(things: &[Option<Thing>], kinds: &[ItemKind]) -> Gear {
    let mut gear = Gear::default();
    for (place, thing) in gear.items.iter_mut().zip(things) {
        *place = thing.and_then(|thing| item_of(thing, kinds));
    }
    gear
}

impl Record {
    /// Changes what somebody brings who comes in by it.
    pub(crate) fn dress(&self, gear: &mut Gear, kinds: &[ItemKind]) {
        let items = self.items.iter().filter_map(|item| u32::try_from(*item).ok());
        gear.replace(kinds, self.leaves, &items.collect::<Vec<_>>());
    }
}

impl Machine {
    /// The agent of the player while he stands in a scene.
    fn stands_there(&self) -> Option<AgentId> {
        let mission = self.mission.as_ref()?;
        let id = mission.player.filter(|id| mission.agents.is_alive(*id))?;
        let is_he = mission.agents.origins[id].troop == self.state.campaign.player_troop;
        is_he.then_some(id)
    }

    /// The flags of the template of the mission that goes on.
    fn mission_flags(&self) -> i64 {
        let template = self.mission.as_ref().map(|mission| mission.template as usize);
        template.and_then(|at| self.data().missions.get(at)).map_or(0, |template| template.flags)
    }

    /// Before the player looks at his things, his places take what he has on him, in the missions that want it. His horse
    /// and his food are not on him.
    pub(crate) fn take_from_scene(&mut self) {
        let Some(id) = self.stands_there() else { return };
        let Some(mission) = self.mission.as_ref() else { return };
        if self.mission_flags() & SYNCH_INVENTORY == 0 {
            return;
        }
        let (gear, rules) = (mission.agents.gear[id], mission.rules.clone());
        let player = self.state.campaign.player_troop;
        let Some(troop) = self.state.campaign.troop_mut(player) else { return };
        troop.things.resize(troop.things.len().max(AT_HAND), None);
        for (thing, item) in troop.things.iter_mut().zip(gear.items).take(HORSE) {
            *thing = item.map(|item| thing_of(item, &rules.items));
        }
    }

    /// Keeps the things of the player, if the mission that begins wants them back as they are.
    pub(crate) fn keep_things(&mut self) {
        if self.online.role == Role::Alone && self.mission_flags() & SYNCH_INVENTORY != 0 {
            let player = self.state.campaign.troop(self.state.campaign.player_troop);
            self.state.campaign.kept = player.map(|troop| troop.things.clone());
        }
    }

    /// Gives the player back what was kept for him.
    pub(crate) fn give_back(&mut self) {
        let player = self.state.campaign.player_troop;
        if let Some(things) = self.state.campaign.kept.take()
            && let Some(troop) = self.state.campaign.troop_mut(player)
        {
            troop.things = things;
        }
    }

    /// Behind each mission, everybody has his arrows again, and shields are whole. Of the player's things, bullets stay as
    /// they are, and so does what is gone for good when it is used.
    pub(crate) fn refill(&mut self) {
        let data = self.data.clone();
        let player = usize::try_from(self.state.campaign.player_troop);
        for (number, troop) in self.state.campaign.troops.iter_mut().enumerate() {
            let is_player = player == Ok(number);
            for thing in troop.things.iter_mut().flatten().filter(|thing| thing.amount != 0) {
                let item = usize::try_from(thing.item).ok().and_then(|at| data.items.get(at));
                let Some(item) = item else { continue };
                let is_whole = match is_player {
                    true if item.kind() == THROWN => item.flags as u64 & itp::REMOVE_ON_USE == 0,
                    true => REFILLED.contains(&item.kind()),
                    false => USED_UP.contains(&item.kind()),
                };
                thing.amount = if is_whole { 0 } else { thing.amount };
            }
        }
    }

    /// Whether a campaign goes on, and not only a battle that the player has put together, or one with others.
    fn is_campaign(&self) -> bool {
        self.online.role == Role::Alone && !self.state.campaign.shown.is_custom
    }

    /// Notes what the player has come with.
    pub(crate) fn note_brought(&mut self) {
        let Some(mission) = &self.mission else { return };
        let Some(player) = mission.player else { return };
        let (agents, kinds) = (&mission.agents, &mission.rules.items);
        let is_shield =
            |item: &&Item| item.of(kinds).is_some_and(|kind| kind.what == ItemType::Shield);
        let shields = agents.gear[player].items.iter().flatten().filter(is_shield);
        let shields = shields.map(|item| (item.kind, item.modifier)).collect();
        let horse = agents.riding[player].horse;
        self.scene.brought = Brought { horse, rides: horse.is_some(), shields };
    }

    /// The things of a troop that stay when a mission is over.
    fn lasting(&mut self, troop: i64) -> Option<&mut Vec<Option<Thing>>> {
        let campaign = &mut self.state.campaign;
        match &mut campaign.kept {
            Some(kept) if troop == campaign.player_troop => Some(kept),
            _ => campaign.troops.get_mut(usize::try_from(troop).ok()?).map(|own| &mut own.things),
        }
    }

    /// Somebody has thrown something that is gone for good. For heroes of the player's party that lasts.
    pub(crate) fn use_up(&mut self, by: AgentId, item: Item) {
        let Some(mission) = &self.mission else { return };
        let number = mission.agents.origins[by].troop;
        let campaign = &self.state.campaign;
        let is_hero = campaign.troop(number).is_some_and(|troop| troop.is_hero());
        let goes_along = number == campaign.player_troop
            || campaign.main().is_some_and(|own| own.members.iter().any(|own| own.troop == number));
        if !is_hero || !goes_along || !self.is_campaign() {
            return;
        }
        let used = Thing { item: item.kind.into(), modifier: item.modifier.into(), amount: 0 };
        let whole = self.whole(used);
        let Some(things) = self.lasting(number) else { return };
        let is_it = |own: &&mut Option<Thing>| {
            own.is_some_and(|own| (own.item, own.modifier) == (used.item, used.modifier))
        };
        if let Some(place) = things.iter_mut().find(is_it) {
            let left = place.map_or(0, |own| if own.amount == 0 { whole } else { own.amount }) - 1;
            *place = (left > 0).then_some(Thing { amount: left, ..used });
        }
    }

    /// Says something to the player in the words of the game.
    fn say_in_words(&mut self, (name, usual): (&str, &str), color: u32) {
        let text = self.words.text(name).unwrap_or(usual).to_owned();
        let bytes = text.len();
        if self.state.show_messages {
            self.tell(Event::Message { text, color: Some(color), logged: false }, bytes);
        }
    }

    /// The horse of the player may suffer if it dies under him in a battle of the campaign.
    pub(crate) fn watch_horse(&mut self) {
        let brought = &mut self.scene.brought;
        let (Some(horse), Some(mission)) = (brought.horse, &self.mission) else { return };
        if mission.agents.is_alive(horse) {
            let rider = mission.agents.riding[horse].rider;
            brought.rides = rider.is_some() && rider == mission.player;
            return;
        }
        brought.horse = None;
        let (rides, flags) = (brought.rides, self.mission_flags());
        let player = self.state.campaign.player_troop;
        let own = self.lasting(player).and_then(|things| *things.get(HORSE)?);
        let is_spared = own.is_none_or(|own| {
            self.item(own.item).is_none_or(|item| item.flags as u64 & itp::UNIQUE != 0)
        });
        let counts = rides && flags & BATTLE_MODE != 0 && self.is_campaign() && !is_spared;
        if !counts || self.state.dice() >= SUFFERS {
            return;
        }
        let is_weak = own.is_some_and(|own| [LAME, SWAYBACKED].contains(&own.modifier));
        // As in WSE2, it is only said where nothing is kept.
        let is_lost = is_weak && flags & SYNCH_INVENTORY != 0;
        if let Some(place) = self.lasting(player).and_then(|things| things.get_mut(HORSE)) {
            match is_weak {
                true => *place = place.filter(|_| !is_lost),
                false => place.iter_mut().for_each(|own| own.modifier = LAME),
            }
        }
        match is_weak {
            true => self.say_in_words(("ui_horse_fell_dead", "Horse fell dead..."), 0xdd_6655),
            false => self.say_in_words(("ui_horse_crippled", "Horse crippled..."), 0xee_bbbb),
        }
    }

    /// A shield has broken. The player may hear what has become of one that he came with, and has it again behind the
    /// mission all the same.
    pub(crate) fn lose_shield(&mut self, id: AgentId, shield: Item) {
        let is_his = self.mission.as_ref().is_some_and(|mission| mission.player == Some(id));
        let is_his = is_his && self.scene.brought.shields.contains(&(shield.kind, shield.modifier));
        if !is_his || !self.is_campaign() || self.state.dice() >= SUFFERS {
            return;
        }
        let words = match shield.modifier {
            CRACKED => ("ui_shield_broken", "Shield broken."),
            BATTERED => ("ui_shield_cracked", "Shield cracked."),
            _ => ("ui_shield_deformed", "Shield deformed."),
        };
        self.say_in_words(words, 0xdd_bbbb);
    }

    /// The record by which somebody has come in.
    fn record_of(&self, id: AgentId) -> Option<Record> {
        let mission = self.mission.as_ref()?;
        let line = usize::try_from(mission.agents.origins[id].entry).ok()?;
        self.records(mission.template.into()).get(line).cloned()
    }

    /// Once the player has looked at things, he has on him what is in his places. So has everybody in the scene of the
    /// troop whose equipment he has looked at while he talked to somebody.
    pub(crate) fn dress_scene(&mut self, goods: &Goods) {
        let Some(mission) = &self.mission else { return };
        let (agents, player) = (&mission.agents, self.stands_there());
        let is_shared =
            goods.kind == GoodsKind::Companion && self.state.campaign.shown.talk.is_some();
        let is_meant = |id: &AgentId| {
            agents.kinds[*id] == Kind::Human
                && agents.is_alive(*id)
                && agents.origins[*id].troop == goods.other
                && is_shared
        };
        let all: Vec<AgentId> = agents.iter().filter(is_meant).chain(player).collect();
        for id in all {
            self.dress_anew(id);
        }
        let fights = self.mission_flags() & (ARENA_FIGHT | BATTLE_MODE) != 0;
        let Some((mission, id)) = self.mission.as_mut().zip(player.filter(|_| fights)) else {
            return;
        };
        let (gear, rules) = (mission.agents.gear[id], mission.rules.clone());
        let first = |is_it: fn(ItemType) -> bool| {
            let is_it = |place: &usize| {
                gear.kind_at(&rules.items, *place).is_some_and(|kind| is_it(kind.what))
            };
            (0..WEAPON_SLOTS).find(is_it)
        };
        // A shield comes along with a weapon that leaves a hand for it.
        let held = first(ItemType::is_weapon).or_else(|| first(|what| what == ItemType::Shield));
        mission.hold(id, held);
    }

    /// Gives somebody what is in the places of his troop, and nothing into his hands. The horse that he came with stays.
    fn dress_anew(&mut self, id: AgentId) {
        let record = self.record_of(id);
        let Some(mission) = &mut self.mission else { return };
        let rules = mission.rules.clone();
        let Some(troop) = self.state.campaign.troop(mission.agents.origins[id].troop) else {
            return;
        };
        let mut gear = gear_of(&troop.things, &rules.items);
        if let Some(record) = record {
            record.dress(&mut gear, &rules.items);
        }
        gear.items[HORSE] = None;
        mission.hold(id, None);
        mission.agents.doing[id].puts_away = None;
        mission.agents.gear[id] = gear;
        self.dresses.retain(|(own, _), _| *own != id);
        for place in 0..gear.items.len() {
            self.tell_item(id, place);
        }
    }
}
