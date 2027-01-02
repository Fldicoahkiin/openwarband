//! What somebody takes into his hands, puts away, drops and picks up. The movements and how long they take
//! come from `actions.txt`, and which of them belongs to an item from the way that it is carried.

use crate::{
    Actions, Attack, Item, ItemKind, ItemType, Mission, Sort, Start, ThingId, WEAPON_SLOTS,
    agents::{AgentId, Frame, Gear, Kind},
    itp,
    step::{Ground, those},
    things::PICKS_UP,
};
use glam::{Quat, Vec3};

/// Seconds for which somebody still wants what he could not do at once.
const WANTS: f64 = 0.5;
/// Metres in front of somebody at which he lets something fall.
const FALLS: f32 = 0.6;
/// Items that lie there because one person has dropped them, and those of all.
const MOST_DROPPED: usize = 8;
/// Items near somebody of which he sees whether something is in the way.
pub(crate) const MOST_SEEN: usize = 16;
/// What waits for scripts to hear of it, at most.
const MOST_HANDLED: usize = 1 << 14;

/// What somebody wants to do with what he carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    /// Take what is in this place of his weapons.
    Take(u8),
    /// Take the next weapon.
    Next,
    /// Take a shield, the next one, or put the last one away.
    Shield,
    /// Have nothing in his hands any more.
    Sheathe,
    /// Use his weapon the other way, if it has one.
    Turn,
    Drop,
    /// Take the item that lies in front of him.
    PickUp,
    /// Get on the horse in front of him, or off his own.
    Mount,
}

/// What has become of an item, for the triggers. It is named by its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    /// What he takes into a hand or out of it, and its place among his things.
    Wielded(u32, u8),
    PutAway(u32, u8),
    Dropped(u32, ThingId),
    PickedUp(u32, ThingId),
    /// He has got on a horse, or off it.
    Mounted(AgentId),
    Dismounted(AgentId),
    /// He begins to load his weapon, or has ended that.
    Reloads(bool),
    /// He has fled from the field.
    Routed,
    /// His shield could take no more.
    Broken(Item),
    /// He has thrown one of these, which nobody gets back: `itp_remove_item_on_use`.
    Spent(Item),
}

/// Something in his hands that he is putting away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PutsAway {
    /// What was in his hands before.
    pub held: [Option<u8>; 2],
    with: u16,
    then: Option<u16>,
}

/// `itcf_carry_` in `header_items.py`, and the name behind `equip_` and `unequip_`.
const CARRIES: [(u64, &str); 21] = [
    (0x01, "sword"),
    (0x02, "axe_left_hip"),
    (0x03, "dagger_front_left"),
    (0x04, "dagger_front_right"),
    (0x09, "revolver_right"),
    (0x0a, "pistol_front_left"),
    (0x0b, "bow_left_hip"),
    (0x0c, "axe_left_hip"),
    (0x10, "axe_back"),
    (0x11, "greatsword"),
    (0x12, "shield"),
    (0x13, "shield"),
    (0x14, "shield"),
    (0x15, "crossbow"),
    (0x16, "bow_back"),
    (0x17, "spear"),
    (0x18, "shield"),
    (0x21, "katana"),
    (0x22, "wakizashi"),
    // Items that are not carried anywhere, and all others.
    (0x00, "default"),
    (0xff, "default"),
];

/// The movements for taking something and for putting it away, by [`CARRIES`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Draws([[Option<u16>; 2]; CARRIES.len()]);

impl Draws {
    pub fn new(actions: &Actions) -> Self {
        let find =
            |name: &str| ["equip", "unequip"].map(|does| actions.find(&format!("{does}_{name}")));
        Self(CARRIES.map(|(_, name)| find(name)))
    }

    fn of(&self, kind: &ItemKind) -> [Option<u16>; 2] {
        let carried = kind.capabilities >> 28 & 0x7f;
        let place = CARRIES.iter().position(|(own, _)| *own == carried);
        self.0[place.unwrap_or(CARRIES.len() - 1)]
    }

    fn has(&self, action: Option<u16>) -> bool {
        action.is_some() && self.0.as_flattened().contains(&action)
    }
}

impl Gear {
    /// The kind of what is in one of the places for weapons, the way that it is used now.
    pub fn kind_at<'a>(&self, kinds: &'a [ItemKind], place: usize) -> Option<&'a ItemKind> {
        self.used(kinds, place)?.of(kinds)
    }

    /// The same as an item: the other way to use a weapon is the next kind.
    pub fn used(&self, kinds: &[ItemKind], place: usize) -> Option<Item> {
        let item = (*self.items.get(place)?)?;
        let turned = self.other_way.get(place).copied().unwrap_or(false);
        let turned = turned && item.of(kinds)?.has(itp::NEXT_ITEM_AS_MELEE);
        Some(Item { kind: item.kind + u32::from(turned), ..item })
    }
}

impl Mission {
    /// What is seen in the hands of somebody, by its places: what he puts away stays there until he has done it.
    pub fn seen_in_hands(&self, id: AgentId) -> [Option<u8>; 2] {
        let puts = self.agents.doing[id].puts_away;
        puts.map_or(self.agents.gear[id].held, |puts| puts.held)
    }

    pub(crate) fn note(&mut self, id: AgentId, what: Handled) {
        if self.handled.len() < MOST_HANDLED && !self.replays {
            self.handled.push((id, what));
        }
    }

    /// Notes who has begun to load his weapon, and who has ended it or was kept from it.
    pub(crate) fn note_loading(&mut self, who: &[AgentId]) {
        let loads = |id: AgentId| self.agents.doing[id].attack == Attack::Reloading;
        let changed = those(who, |id| loads(id) != self.agents.doing[id].loads);
        for id in changed {
            let doing = &mut self.agents.doing[id];
            doing.loads = !doing.loads;
            let loads = doing.loads;
            self.note(id, Handled::Reloads(loads));
        }
    }

    /// What people have taken, put away, dropped and picked up since the last call.
    pub fn take_handled(&mut self) -> Vec<(AgentId, Handled)> {
        std::mem::take(&mut self.handled)
    }

    /// Lets somebody take what is in one of his places, or put everything away, with the movements for that. It
    /// counts as held at once, but he cannot strike with it before he is done.
    pub fn wield(&mut self, id: AgentId, place: Option<usize>) {
        let before = self.agents.gear[id].held;
        self.hold(id, place);
        self.change_hands(id, before);
    }

    /// Gives somebody his first weapon into his hand, and his first shield if that leaves a hand for it.
    pub fn take_up_arms(&mut self, id: AgentId) {
        let (gear, kinds) = (&self.agents.gear[id], &self.rules.items);
        let first = |is_it: fn(ItemType) -> bool| {
            let is_it =
                |place: &usize| gear.kind_at(kinds, *place).is_some_and(|own| is_it(own.what));
            (0..WEAPON_SLOTS).find(is_it)
        };
        let held = first(ItemType::is_weapon).or_else(|| first(|what| what == ItemType::Shield));
        self.hold(id, held);
    }

    /// Lets somebody take a shield into his left hand, or none.
    fn wield_left(&mut self, id: AgentId, place: Option<usize>) {
        let before = self.agents.gear[id].held;
        self.agents.gear[id].held[1] = place.map(|place| place as u8);
        self.change_hands(id, before);
    }

    fn change_hands(&mut self, id: AgentId, before: [Option<u8>; 2]) {
        let rules = self.rules.clone();
        let gear = self.agents.gear[id];
        if gear.held == before || self.agents.kinds[id] != Kind::Human {
            return;
        }
        let kind = |place: Option<u8>| gear.kind_at(&rules.items, place?.into());
        let number = |place: Option<u8>| Some(gear.items[usize::from(place?)]?.kind);
        for hand in [0, 1].into_iter().filter(|hand| gear.held[*hand] != before[*hand]) {
            for (place, what) in [
                (before[hand], Handled::PutAway as fn(u32, u8) -> Handled),
                (gear.held[hand], Handled::Wielded),
            ] {
                if let Some((kind, place)) = number(place).zip(place) {
                    self.note(id, what(kind, place));
                }
            }
        }
        // The right hand comes first. A shield alone is taken and put away by itself.
        let hand = usize::from(gear.held[0] == before[0]);
        let puts = kind(before[hand]).and_then(|kind| rules.draws.of(kind)[1]);
        let takes = kind(gear.held[hand]).and_then(|kind| rules.draws.of(kind)[0]);
        let start = Start {
            choice: self.agents.origins[id].dna,
            blend: self.walking.blend,
            ..Start::default()
        };
        let doing = &mut self.agents.doing[id];
        (doing.attack, doing.strikes) = (Attack::None, None);
        doing.end_guard();
        doing.channels[1].stop();
        doing.puts_away = None;
        let begins = |doing: &mut crate::Doing, action: Option<u16>| {
            action.filter(|action| doing.channels[1].start(&rules.actions, *action, &start))
        };
        if let Some(with) = begins(doing, puts) {
            doing.puts_away = Some(PutsAway { held: before, with, then: takes });
        } else {
            begins(doing, takes);
        }
    }

    /// Whether somebody is taking something or putting it away.
    fn is_drawing(&self, id: AgentId) -> bool {
        let doing = &self.agents.doing[id];
        doing.puts_away.is_some() || self.rules.draws.has(doing.channels[1].action())
    }

    /// Whether somebody puts something away or wants to take something.
    pub(crate) fn handles(&self, id: AgentId) -> bool {
        let (agents, doing) = (&self.agents, &self.agents.doing[id]);
        agents.there[id]
            && agents.kinds[id] == Kind::Human
            && (doing.puts_away.is_some()
                || doing.wants.is_some()
                || agents.controls[id].carries.is_some())
    }

    /// Lets those do something with their things who want to, and those go on who are at it.
    pub(crate) fn handle(&mut self, who: &[AgentId], ground: &dyn Ground) {
        for &id in who {
            let doing = &mut self.agents.doing[id];
            // Once it is away, the next one comes. A blow ends both.
            if let Some(puts) = doing.puts_away
                && doing.channels[1].action() != Some(puts.with)
            {
                doing.puts_away = None;
                let start = Start { blend: self.walking.blend, ..Start::default() };
                if let Some(then) = puts.then.filter(|_| doing.channels[1].action().is_none()) {
                    doing.channels[1].start(&self.rules.actions, then, &start);
                }
            }
            if let Some(carry) = self.agents.controls[id].carries.take() {
                self.agents.doing[id].wants = Some((carry, self.time + WANTS));
            }
            let Some((carry, until)) = self.agents.doing[id].wants else { continue };
            let attack = self.agents.doing[id].attack;
            let is_free = matches!(attack, Attack::None | Attack::Readying | Attack::Reloading);
            if self.time > until || !self.agents.is_alive(id) {
                self.agents.doing[id].wants = None;
            } else if is_free && !self.is_drawing(id) {
                self.agents.doing[id].wants = None;
                self.carry(id, carry, ground);
            }
        }
    }

    fn carry(&mut self, id: AgentId, carry: Carry, ground: &dyn Ground) {
        let rules = self.rules.clone();
        let gear = self.agents.gear[id];
        let what = |place: usize| gear.kind_at(&rules.items, place).map(|kind| kind.what);
        let is_shield = |place: &usize| what(*place) == Some(ItemType::Shield);
        let is_weapon = |place: &usize| {
            what(*place).is_some_and(|what| what != ItemType::Shield && !is_only_ammo(what))
        };
        let held = gear.held.map(|place| place.map(usize::from));
        // The other places behind the one that is held, one after the other.
        let behind = |held: Option<usize>| {
            let first = held.map_or(0, |held| held + 1);
            (first..first + WEAPON_SLOTS)
                .map(|n| n % WEAPON_SLOTS)
                .filter(move |n| held != Some(*n))
        };
        match carry {
            Carry::Take(place) => {
                let place = usize::from(place);
                if place < WEAPON_SLOTS && is_weapon(&place) && held[0] != Some(place) {
                    self.wield(id, Some(place));
                } else if place < WEAPON_SLOTS && is_shield(&place) && self.has_left_hand(id) {
                    self.wield_left(id, Some(place));
                }
            }
            Carry::Next => {
                if let Some(next) = behind(held[0]).find(is_weapon) {
                    self.wield(id, Some(next));
                }
            }
            Carry::Shield if self.has_left_hand(id) => {
                let first = held[1].map_or(0, |held| held + 1);
                self.wield_left(id, (first..WEAPON_SLOTS).find(is_shield));
            }
            Carry::Shield => (),
            Carry::Sheathe => self.wield(id, None),
            Carry::Turn => {
                let turns = |place: &usize| {
                    let kind = gear.items[*place].and_then(|item| item.of(&rules.items));
                    kind.is_some_and(|kind| kind.has(itp::NEXT_ITEM_AS_MELEE))
                };
                let is_soon = self.time < self.agents.doing[id].switches_again;
                if let Some(place) = held[0].filter(turns).filter(|_| !is_soon) {
                    self.agents.doing[id].switches_again =
                        self.time + f64::from(self.walking.switches_again);
                    let other = &mut self.agents.gear[id].other_way[place];
                    *other = !*other;
                    self.hold(id, Some(place));
                }
            }
            Carry::Drop => {
                if let Some(place) = held[0].or(held[1]) {
                    self.let_fall(id, place);
                }
            }
            Carry::PickUp => self.pick_up(id, ground),
            Carry::Mount => self.get_on_or_off(id, ground),
        }
    }

    /// Whether what he holds in his right hand leaves the left one free for a shield.
    fn has_left_hand(&self, id: AgentId) -> bool {
        self.held(id)
            .and_then(|item| item.of(&self.rules.items))
            .is_none_or(|kind| !kind.takes_both())
    }

    /// Drops what is in one of his places before his feet. False if the scene has no room for it.
    fn let_fall(&mut self, id: AgentId, place: usize) -> bool {
        let Some(item) = self.agents.gear[id].items[place].filter(|_| !self.replays) else {
            return false;
        };
        let Frame { at, .. } = self.agents.frame(id);
        let yaw = self.agents.bodies[id].yaw;
        let ahead = Quat::from_rotation_z(yaw) * Vec3::Y * FALLS;
        let frame = Frame::upright(at + ahead, yaw);
        let own = self.agents.extras(id).and_then(|own| own.dropped);
        let seconds = own.unwrap_or(self.walking.dropped);
        let Ok(thing) = self.drop_item(item, frame, seconds) else { return false };
        // Of what he has dropped himself, and of what all have dropped, only so much stays there.
        self.things.dropped.retain(|(_, own)| *own != thing);
        self.things.dropped.push_back((id, thing));
        let own = self.things.dropped.iter().filter(|(by, _)| *by == id);
        let oldest = match own.clone().count() > MOST_DROPPED {
            true => own.map(|(_, thing)| *thing).next(),
            false if self.things.dropped.len() > self.walking.dropped_by_all as usize => {
                self.things.dropped.front().map(|(_, thing)| *thing)
            }
            false => None,
        };
        oldest.into_iter().for_each(|thing| self.things.remove(thing));
        self.agents.gear[id].give_up(place);
        self.note(id, Handled::Dropped(item.kind, thing));
        true
    }

    /// The item on the ground that somebody would pick up: the nearest one before him that he can see.
    pub fn item_ahead(&self, ground: &dyn Ground, id: AgentId) -> Option<ThingId> {
        let (at, yaw) = (self.agents.at(id), self.agents.bodies[id].look.x);
        let ahead = Quat::from_rotation_z(yaw) * Vec3::Y;
        let eye = self.eyes_of(id);
        let near = self.things.lying().filter_map(|(thing, own)| {
            let kind = usize::try_from(own.kind).ok().and_then(|n| self.rules.items.get(n))?;
            let way = own.at.at - at;
            let is_before = way.normalize_or(ahead).dot(ahead) > 0.0;
            let good = is_carried(kind.what)
                && !kind.has(itp::NO_PICK_UP)
                && own.at.at.distance(eye) < PICKS_UP
                && is_before;
            good.then_some((way.length(), thing))
        });
        let mut near: Vec<(f32, ThingId)> = near.collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // What lies on the ground is seen a little above it.
        let sees = |thing: ThingId| {
            let to = self.things.get(thing).map(|own| own.at.at + Vec3::Z * 0.2);
            to.is_some_and(|to| ground.touches(eye, to).is_none())
        };
        near.into_iter().map(|(_, thing)| thing).take(MOST_SEEN).find(|thing| sees(*thing))
    }

    /// Takes it. Without an empty place, what he holds stays where it was.
    fn pick_up(&mut self, id: AgentId, ground: &dyn Ground) {
        let Some(thing) = self.item_ahead(ground, id).filter(|_| !self.replays) else { return };
        let own = &self.things.get(thing).expect("it has just been there");
        let kind = own.kind as u32;
        let item = own.item.unwrap_or_else(|| Item::new(&self.rules.items, kind, own.modifier));
        let gear = &self.agents.gear[id];
        let empty = (0..WEAPON_SLOTS).find(|place| gear.items[*place].is_none());
        let held = gear.held[0].or(gear.held[1]).map(usize::from);
        let Some(place) = empty.or(held) else { return };
        if empty.is_none() && !self.let_fall(id, place) {
            return;
        }
        self.agents.gear[id].items[place] = Some(item);
        self.note(id, Handled::PickedUp(kind, thing));
        // It is there until its triggers have run.
        let now = self.time;
        self.things.change(thing, |own| (own.visible, own.prunes_at) = (false, Some(now)));
        let what = self.agents.gear[id].kind_at(&self.rules.items, place).map(|kind| kind.what);
        match what {
            Some(ItemType::Shield) if self.agents.gear[id].held[1].is_none() => {
                if self.has_left_hand(id) {
                    self.wield_left(id, Some(place));
                }
            }
            Some(what) if !is_only_ammo(what) && self.agents.gear[id].held[0].is_none() => {
                self.wield(id, Some(place));
            }
            _ => (),
        }
    }
}

/// Arrows, bolts and bullets, which are in no hand.
fn is_only_ammo(what: ItemType) -> bool {
    matches!(what, ItemType::Arrows | ItemType::Bolts | ItemType::Bullets)
}

/// Whether it goes into one of the places for weapons.
fn is_carried(what: ItemType) -> bool {
    use ItemType::{Bow, Crossbow, Musket, OneHanded, Pistol, Polearm, Shield, Thrown, TwoHanded};
    is_only_ammo(what)
        || matches!(
            what,
            OneHanded | TwoHanded | Polearm | Bow | Crossbow | Thrown | Shield | Pistol | Musket
        )
}

impl ItemKind {
    /// Whether it needs both hands.
    pub fn takes_both(&self) -> bool {
        self.has(itp::TWO_HANDED)
            || matches!(self.what, ItemType::Bow | ItemType::Crossbow | ItemType::Musket)
    }
}

impl Gear {
    /// Takes something out of its place, and out of his hands.
    pub fn give_up(&mut self, place: usize) -> Option<Item> {
        for hand in &mut self.held {
            hand.take_if(|held| usize::from(*held) == place);
        }
        if let Some(other) = self.other_way.get_mut(place) {
            *other = false;
        }
        self.items.get_mut(place)?.take()
    }
}

impl crate::Things {
    /// Items that scripts have put there or that somebody has dropped, as long as they lie there.
    fn lying(&self) -> impl Iterator<Item = (ThingId, &crate::Thing)> {
        let is_item =
            |own: &crate::Thing| own.sort == Sort::SpawnedItem && own.there && own.visible;
        self.items
            .iter()
            .filter_map(|id| Some((*id, self.get(*id)?)))
            .filter(move |own| is_item(own.1))
    }
}
