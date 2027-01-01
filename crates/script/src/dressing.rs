//! What people in a scene have on them when the player looks at his things there. What he has now goes into his places
//! before the window opens, and people get what is in theirs when it closes.

use crate::{
    battle::{BATTLE_MODE, Record},
    campaign::{AT_HAND, SPENT, Thing},
    dealing::{Goods, GoodsKind},
    machine::Machine,
    troops::HORSE,
};
use openwarband_mission::{AgentId, Gear, Item, ItemKind, ItemType, Kind, WEAPON_SLOTS};
use serde::{Deserialize, Serialize};

/// `mtf_arena_fight` and `mtf_synch_inventory` in `header_mission_templates.py`.
const ARENA_FIGHT: i64 = 1;
const SYNCH_INVENTORY: i64 = 0x1_0000;

/// Kinds of items that a fight uses up: arrows, bolts, shields, what is thrown, and bullets.
const USED_UP: [i64; 5] = [5, 6, 7, 10, 18];

/// What a scene has done to the things of the player. It is undone when the scene is over: he has his arrows again, and
/// what he had put down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Astray {
    /// Something was written into his places.
    is_used: bool,
    /// With the places where they were.
    lost: Vec<(usize, Thing)>,
    found: Vec<Thing>,
}

fn is_same(one: &Thing, other: &Thing) -> bool {
    (one.item, one.modifier) == (other.item, other.modifier)
}

impl Astray {
    /// Notes that something else than before is in a place.
    fn change(&mut self, place: usize, had: Option<Thing>, has: Option<Thing>) {
        // What he has put down in one place and taken up in another is neither lost nor found.
        if let Some(had) = had {
            match self.found.iter().position(|own| is_same(own, &had)) {
                Some(at) => drop(self.found.swap_remove(at)),
                None => self.lost.push((place, had)),
            }
        }
        if let Some(has) = has {
            match self.lost.iter().position(|(_, own)| is_same(own, &has)) {
                Some(at) => drop(self.lost.swap_remove(at)),
                None => self.found.push(has),
            }
        }
    }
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

impl Record {
    /// Changes what somebody brings who comes in by it.
    pub(crate) fn dress(&self, gear: &mut Gear, kinds: &[ItemKind]) {
        gear.leave(self.leaves);
        for kind in self.items.iter().filter_map(|item| u32::try_from(*item).ok()) {
            gear.put_on(kinds, Item::new(kinds, kind, 0));
        }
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
    /// and his food are not on him, and what the mission has given him is not his.
    pub(crate) fn take_from_scene(&mut self) {
        let Some(id) = self.stands_there() else { return };
        let Some(mission) = self.mission.as_ref() else { return };
        if self.mission_flags() & SYNCH_INVENTORY == 0 {
            return;
        }
        let (gear, rules) = (mission.agents.gear[id], mission.rules.clone());
        let leaves = self.record_of(id).map_or(0, |record| record.leaves);
        let campaign = &mut self.state.campaign;
        let (player, astray) = (usize::try_from(campaign.player_troop), &mut campaign.astray);
        let Some(troop) = player.ok().and_then(|at| campaign.troops.get_mut(at)) else { return };
        troop.things.resize(troop.things.len().max(AT_HAND), None);
        astray.is_used = true;
        for (at, item) in gear.items.iter().enumerate().take(HORSE) {
            if leaves >> at & 1 != 0 {
                continue;
            }
            let has = item.map(|item| thing_of(item, &rules.items));
            let had = std::mem::replace(&mut troop.things[at], has);
            if !had.zip(has).is_some_and(|(had, has)| is_same(&had, &has)) {
                astray.change(at, had, has);
            }
        }
    }

    /// Gives the player back what a scene has done to his things.
    pub(crate) fn undo_scene(&mut self) {
        let Astray { is_used, lost, found } = std::mem::take(&mut self.state.campaign.astray);
        let player = self.state.campaign.player_troop;
        let (data, rules) = (self.data.clone(), self.rules);
        let Some(troop) = self.state.campaign.troop_mut(player).filter(|_| is_used) else { return };
        for thing in found {
            let is_it = |own: &&mut Option<Thing>| own.is_some_and(|own| is_same(&own, &thing));
            troop.things.iter_mut().find(is_it).into_iter().for_each(|place| *place = None);
        }
        for (at, thing) in lost {
            if let Some(place @ None) = troop.things.get_mut(at) {
                *place = Some(thing);
            } else if !troop.pack(thing, &rules) {
                troop.things.push(Some(thing));
            }
        }
        for thing in troop.things.iter_mut().flatten() {
            let item = usize::try_from(thing.item).ok().and_then(|at| data.items.get(at));
            if item.is_some_and(|item| USED_UP.contains(&item.kind())) {
                thing.amount = 0;
            }
        }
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
        let mut gear = Gear::default();
        for (place, thing) in gear.items.iter_mut().zip(&troop.things) {
            *place = thing.and_then(|thing| item_of(thing, &rules.items));
        }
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
