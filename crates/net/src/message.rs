//! What a server and its guests tell each other.

use crate::{
    edition::Edition,
    row::{Keys, Row},
    wire::{Reader, Wire, cases, parts, read},
};
use glam::Vec3;
use openwarband_mission::{
    Able, AgentId, Arrival, Deform, Extras, Factors, Fade, Frame, Gear, Item, Kind, Life,
    MOST_AGENTS, MOST_CHANGED, MOST_CHANGED_OF_ALL, MOST_THINGS, Mission, Moving, Origin, Rulebook,
    Side, Sort, Status, TEAMS, Thing, ThingId, Tumbles, damage::Falls,
};
use openwarband_script::{
    Face, MOST_NAME, MOST_PLAYERS, Mail, MailPart, Newcomer, Received, Struck, Tally, To,
};

/// What others may know of a player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub name: String,
    pub gender: i64,
    pub banner: i64,
    pub face: Face,
    pub is_admin: bool,
}

impl About {
    pub fn of(who: &Newcomer) -> Self {
        let Newcomer { name, gender, banner, face, is_admin, .. } = who.clone();
        Self { name, gender, banner, face, is_admin }
    }

    pub fn newcomer(self) -> Newcomer {
        let Self { name, gender, banner, face, is_admin } = self;
        Newcomer { name, gender, banner, face, is_admin, ..Newcomer::default() }
    }
}

/// How it goes for a player. Everybody hears of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub team: i64,
    pub troop: i64,
    pub agent: Option<i64>,
    pub score: i64,
    pub kills: i64,
    pub deaths: i64,
    pub ping: i64,
    pub is_muted: bool,
    pub is_busy: bool,
}

/// What the server says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct House {
    pub name: String,
    pub welcome: String,
    pub most_players: i64,
    pub settings: Vec<i64>,
}

/// Somebody with everything that belongs to him.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub id: AgentId,
    pub kind: Kind,
    pub origin: Origin,
    pub ways: Ways,
    pub gear: Gear,
    pub scale: f32,
    /// The hit points that he came with.
    pub begun: f32,
    pub player: Option<i64>,
    pub row: Row,
}

impl Whole {
    /// Whoever comes, as big and as strong as people can be.
    pub fn received(self) -> Received {
        let scale = self.scale.clamp(1e-2, 1e2);
        let body = self.row.body(scale, self.ways.fixed);
        let who = Arrival {
            kind: self.kind,
            origin: self.origin,
            able: self.ways.able,
            at: Frame::upright(body.at, body.yaw),
            health: self.row.health(),
            side: self.ways.side,
            gear: self.gear,
            scale,
        };
        let life = Life {
            status: self.row.status(),
            health: self.row.health(),
            most: self.ways.most,
            begun: points(self.begun),
            until: None,
            cannot_die: false,
            // That is known by his troop.
            falls: Falls::default(),
            kills: 0,
            wounds: 0,
            own_kills: 0,
            own_wounds: 0,
        };
        Received { id: self.id, who, life, horse: self.row.horse(), player: self.player }
    }
}

/// Hit points and damage, which are never below 0.
pub fn points(value: f32) -> f32 {
    value.clamp(0.0, 1e6)
}

/// A number that scripts go on counting with, far enough from the largest one.
pub fn counted(value: i64) -> i64 {
    const MOST: i64 = 1 << 60;
    value.clamp(-MOST, MOST)
}

pub fn counted_tally(own: Tally) -> Tally {
    Tally {
        score: counted(own.score),
        faction: counted(own.faction),
        bot_kills: counted(own.bot_kills),
        bot_deaths: counted(own.bot_deaths),
    }
}

fn bounded_factors(own: Factors) -> Factors {
    let factor = |value: f32| value.clamp(0.0, 100.0);
    Factors {
        damage: factor(own.damage),
        ranged_damage: factor(own.ranged_damage),
        accuracy: factor(own.accuracy),
        speed: factor(own.speed),
        reload: factor(own.reload),
        use_speed: factor(own.use_speed),
        horse_speed: factor(own.horse_speed),
    }
}

fn bounded_able(own: Able) -> Able {
    let level = |value: i32| value.clamp(-100_000, 100_000);
    Able {
        strength: level(own.strength),
        agility: level(own.agility),
        power_strike: level(own.power_strike),
        power_throw: level(own.power_throw),
        power_draw: level(own.power_draw),
        athletics: level(own.athletics),
        shield: level(own.shield),
        riding: level(own.riding),
        horse_archery: level(own.horse_archery),
        proficiencies: own.proficiencies.map(level),
    }
}

/// An item, if the module has its kind.
pub fn known(item: Item, rules: &Rulebook) -> Option<Item> {
    const MOST: i32 = 1 << 24;
    let near = |value: i32| value.clamp(-MOST, MOST);
    let is_known = (item.kind as usize) < rules.items.len();
    is_known.then(|| Item { ammo: near(item.ammo), hit_points: near(item.hit_points), ..item })
}

pub fn known_gear(gear: Gear, rules: &Rulebook) -> Gear {
    Gear { items: gear.items.map(|item| known(item?, rules)), ..gear }
}

/// What seldom changes about somebody.
#[derive(Clone, Debug, PartialEq)]
pub struct Ways {
    pub side: Side,
    pub factors: Factors,
    pub able: Able,
    /// The hit points that he can have.
    pub most: f32,
    /// He keeps to his place.
    pub fixed: bool,
    /// How fast his movements are, and all that he does.
    pub paces: [f32; 2],
    pub is_seen: bool,
    /// Movements that he has in the place of others.
    pub personal: Vec<(u16, u16)>,
}

impl Ways {
    pub fn of(mission: &Mission, id: AgentId) -> Self {
        let (agents, usual) = (&mission.agents, Extras::default());
        let extras = agents.extras(id).unwrap_or(&usual);
        Self {
            side: agents.sides[id],
            factors: agents.factors[id],
            able: agents.able[id],
            most: agents.lives[id].most,
            fixed: agents.bodies[id].fixed,
            paces: [extras.acts, extras.time],
            is_seen: agents.is_seen(id, mission.time),
            personal: extras.personal.iter().map(|(from, to)| (*from, *to)).collect(),
        }
    }

    /// Everything within what people can be.
    pub fn bounded(mut self, rules: &Rulebook) -> Self {
        let is_known = |action: u16| rules.actions.get(action).is_some();
        self.personal.retain(|(from, to)| is_known(*from) && is_known(*to));
        self.personal.sort_unstable();
        self.personal.dedup_by_key(|(from, _)| *from);
        self.personal.truncate(MOST_CHANGED);
        Self {
            factors: bounded_factors(self.factors),
            able: bounded_able(self.able),
            most: points(self.most),
            paces: self.paces.map(|pace| pace.clamp(0.0, 100.0)),
            ..self
        }
    }

    /// Lets somebody who is there be like this. False if too many have movements of their own already.
    pub fn give(self, mission: &mut Mission, id: AgentId) -> bool {
        let agents = &mut mission.agents;
        (agents.sides[id], agents.able[id], agents.factors[id]) =
            (self.side, self.able, self.factors);
        (agents.lives[id].most, agents.bodies[id].fixed) = (self.most, self.fixed);
        let is_usual = self.paces == [1.0; 2] && self.is_seen && self.personal.is_empty();
        if is_usual && agents.extras(id).is_none() {
            return true;
        }
        let before = agents.extras(id).map_or(0, |own| own.personal.len());
        if self.personal.len() > before
            && agents.changed().0 - before + self.personal.len() > MOST_CHANGED_OF_ALL
        {
            return false;
        }
        let extras = agents.extras_mut(id);
        [extras.acts, extras.time] = self.paces;
        (extras.visible, extras.fades) = (self.is_seen, None);
        extras.personal = self.personal.into_iter().collect();
        true
    }
}

/// Something that has been shot.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub by: AgentId,
    pub weapon: Item,
    pub item: Item,
    pub at: Vec3,
    pub flies: Vec3,
}

/// Something in the scene that is not as in its file. Moments are told as seconds before and behind the present one,
/// because every machine has a clock of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub sort: Sort,
    pub kind: i64,
    pub modifier: i32,
    pub item: Option<Item>,
    pub start: Frame,
    pub at: Frame,
    pub rolled: f32,
    pub scale: Vec3,
    pub variations: [i32; 2],
    pub is: [bool; 3],
    pub opacity: f32,
    pub team: i32,
    pub hit_points: [f32; 2],
    pub usable_in: f32,
    pub moves: Option<Moving>,
    pub fade: Option<Fade>,
    pub deform: Option<Deform>,
    pub paints: Vec<(i64, String)>,
    pub tumbles: Option<Tumbles>,
}

impl Object {
    pub fn of(thing: &Thing, now: f64) -> Self {
        let since = |begins: f64| begins - now;
        Self {
            sort: thing.sort,
            kind: thing.kind,
            modifier: thing.modifier,
            item: thing.item,
            start: thing.start,
            at: thing.at,
            rolled: thing.rolled,
            scale: thing.scale,
            variations: thing.variations,
            is: [thing.there, thing.visible, thing.solid],
            opacity: thing.opacity,
            team: thing.team,
            hit_points: [thing.hit_points, thing.most_hit_points],
            usable_in: since(thing.usable_at).max(0.0) as f32,
            moves: thing.moves.map(|own| Moving { begins: since(own.begins), ..own }),
            fade: thing.fade.map(|own| Fade { begins: since(own.begins), ..own }),
            deform: thing.deform.map(|own| Deform { begins: since(own.begins), ..own }),
            paints: thing.paints.iter().map(|(part, name)| (*part, name.to_string())).collect(),
            tumbles: thing.tumbles,
        }
    }

    /// What there is to tell about a thing, the same as long as nothing new happens to it: what is on its way
    /// anywhere counts as being there.
    pub fn news(thing: &Thing) -> Self {
        let mut own = Self::of(thing, 0.0);
        if let Some(moves) = thing.moves {
            (own.at, own.rolled) = (moves.to, 0.0);
        }
        if let Some(fade) = thing.fade {
            own.opacity = fade.to;
        }
        if flies(thing) {
            // Everybody lets it fly by the same rules.
            (own.at, own.rolled, own.tumbles) = (thing.start, 0.0, None);
        }
        own
    }

    pub fn thing(self, now: f64) -> Thing {
        let [there, visible, solid] = self.is;
        Thing {
            sort: self.sort,
            kind: self.kind,
            modifier: self.modifier,
            item: self.item,
            start: self.start,
            at: self.at,
            rolled: self.rolled,
            scale: self.scale,
            variations: self.variations,
            // Each machine decides for itself how finely it draws.
            level: 0,
            there,
            visible,
            opacity: self.opacity,
            solid,
            team: self.team,
            hit_points: self.hit_points[0],
            most_hit_points: self.hit_points[1],
            usable_at: now + f64::from(self.usable_in),
            moves: self.moves.map(|own| Moving { begins: now + own.begins, ..own }),
            fade: self.fade.map(|own| Fade { begins: now + own.begins, ..own }),
            deform: self.deform.map(|own| Deform { begins: now + own.begins, ..own }),
            paints: self.paints.into_iter().map(|(part, name)| (part, name.into())).collect(),
            tumbles: self.tumbles,
            // The server takes it away.
            prunes_at: None,
            used_to_blows: 0.0,
            changes: 0,
        }
    }
}

/// Whether something is thrown about at present.
pub fn flies(thing: &Thing) -> bool {
    thing.tumbles.is_some_and(|own| own.flies.length() > 0.05 || own.spins.length() > 0.05)
}

/// What a guest sends that has to arrive.
#[derive(Clone, Debug, PartialEq)]
pub enum Asks {
    /// The first message of all.
    Hello {
        edition: Box<Edition>,
        about: About,
        password: String,
    },
    /// The scene of the mission with this count is there.
    Ready {
        count: u32,
    },
    Letter {
        letter: Letter,
    },
    Say {
        text: String,
        is_for_team: bool,
    },
    /// Something is open in front of him that he has to look at.
    Busy {
        is_busy: bool,
    },
}

/// What a server sends that has to arrive.
#[derive(Clone, Debug, PartialEq)]
pub enum Tells {
    Welcome {
        me: i64,
        house: House,
        tallies: [Tally; TEAMS],
        players: Vec<(i64, About)>,
    },
    House {
        house: House,
    },
    Tallies {
        tallies: [Tally; TEAMS],
    },
    /// Somebody has come, or has another name.
    Player {
        number: i64,
        about: About,
    },
    Left {
        number: i64,
    },
    Standing {
        number: i64,
        standing: Standing,
    },
    /// Only its owner hears of it.
    Gold {
        gold: i64,
    },
    /// The mission that is played now.
    Mission {
        count: u32,
        template: i64,
        scene: i64,
    },
    /// The clock of the server when what comes behind this has happened.
    Now {
        tick: u32,
    },
    /// Those who are there now, by their numbers.
    Come {
        all: Vec<Whole>,
    },
    Go {
        all: Vec<AgentId>,
    },
    /// Somebody has fallen or fled without a blow.
    End {
        id: AgentId,
        status: Status,
    },
    Struck {
        struck: Struck,
    },
    Gear {
        id: AgentId,
        gear: Gear,
    },
    Ways {
        id: AgentId,
        ways: Ways,
    },
    Shot {
        shot: Shot,
    },
    Letter {
        letter: Letter,
    },
    Said {
        from: i64,
        text: String,
        is_for_team: bool,
    },
    /// Something in the scene has changed.
    Thing {
        id: ThingId,
        thing: Object,
    },
}

impl Tells {
    /// Reads what a server has sent. Nothing if there cannot be such a player, person or thing, or not so many.
    pub fn from_server(bytes: &[u8]) -> Option<Self> {
        read::<Self>(bytes).filter(Self::can_be)
    }

    fn can_be(&self) -> bool {
        let is_player = |number: &i64| (0..MOST_PLAYERS).contains(number);
        match self {
            Self::Welcome { me, players, .. } => {
                is_player(me)
                    && players.len() <= MOST_PLAYERS as usize
                    && players.iter().all(|(number, _)| is_player(number))
            }
            Self::Player { number, .. } | Self::Left { number } | Self::Standing { number, .. } => {
                is_player(number)
            }
            Self::Go { all } => all.iter().all(|id| *id < MOST_AGENTS),
            Self::Thing { id, thing } => {
                *id < MOST_THINGS && thing.paints.iter().all(|(_, name)| name.len() <= MOST_NAME)
            }
            _ => true,
        }
    }

    /// What it takes in memory while it waits.
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + match self {
                Self::Come { all } => {
                    all.iter().map(|one| size_of_val(one) + size_of_val(&*one.ways.personal)).sum()
                }
                Self::Ways { ways, .. } => size_of_val(&*ways.personal),
                Self::Go { all } => all.len() * size_of::<AgentId>(),
                Self::Thing { thing, .. } => {
                    let paints = thing.paints.iter();
                    paints.map(|paint| size_of_val(paint) + paint.1.len()).sum()
                }
                Self::Letter { letter } => letter.clone().mail().bytes(),
                _ => 0,
            }
    }
}

/// A message between scripts, without whom it is for.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub kind: i64,
    pub values: Vec<i64>,
    pub text: Option<String>,
    pub parts: Option<Vec<MailPart>>,
}

impl From<Mail> for Letter {
    fn from(mail: Mail) -> Self {
        Self { kind: mail.kind, values: mail.values, text: mail.text, parts: mail.parts }
    }
}

impl Letter {
    pub fn mail(self) -> Mail {
        let Self { kind, values, text, parts } = self;
        Mail { to: To::Server, kind, values, text, parts }
    }
}

parts! {
    About { name, gender, banner, face, is_admin }
    Standing { team, troop, agent, score, kills, deaths, ping, is_muted, is_busy }
    House { name, welcome, most_players, settings }
    Ways { side, factors, able, most, fixed, paces, is_seen, personal }
    Shot { by, weapon, item, at, flies }
    Struck { blow, damage, health, falls }
    Letter { kind, values, text, parts }
    Object {
        sort, kind, modifier, item, start, at, rolled, scale, variations, is, opacity, team, hit_points, usable_in,
        moves, fade, deform, paints, tumbles,
    }
}

impl Wire for Whole {
    fn put(&self, to: &mut Vec<u8>) {
        self.id.put(to);
        self.kind.put(to);
        self.origin.put(to);
        self.ways.put(to);
        self.gear.put(to);
        [self.scale, self.begun].put(to);
        self.player.put(to);
        Wire::put(&self.row, to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let id = Some(AgentId::take(from)?).filter(|id| *id < MOST_AGENTS)?;
        let (kind, origin, ways) = (Wire::take(from)?, Wire::take(from)?, Wire::take(from)?);
        let (gear, [scale, begun]) = (Wire::take(from)?, Wire::take(from)?);
        let (player, row) = (Wire::take(from)?, Wire::take(from)?);
        Some(Self { id, kind, origin, ways, gear, scale, begun, player, row })
    }
}

cases!(Asks {
    1 => Hello { edition, about, password },
    2 => Ready { count },
    3 => Letter { letter },
    4 => Say { text, is_for_team },
    5 => Busy { is_busy },
});

cases!(Tells {
    1 => Welcome { me, house, tallies, players },
    2 => House { house },
    3 => Tallies { tallies },
    4 => Player { number, about },
    5 => Left { number },
    6 => Standing { number, standing },
    7 => Gold { gold },
    8 => Mission { count, template, scene },
    9 => Come { all },
    10 => Go { all },
    11 => End { id, status },
    12 => Struck { struck },
    13 => Gear { id, gear },
    14 => Ways { id, ways },
    15 => Shot { shot },
    16 => Letter { letter },
    17 => Said { from, text, is_for_team },
    18 => Now { tick },
    19 => Thing { id, thing },
});

/// What a guest wants to do, step by step, in a packet that may get lost. Each one has the last few again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steers {
    /// The count of the mission that it is for.
    pub count: u32,
    /// The last packet of the server that has come, and which of the 64 before it have, too.
    pub newest: u32,
    pub before: u64,
    /// The number of the first step, and the keys of each.
    pub first: u32,
    pub steps: Vec<Keys>,
}

/// Steps in one packet at most: a quarter of a second.
pub const MOST_STEPS: usize = 15;
/// Who says what the server itself has to say, in place of the number of a player.
pub(crate) const OF_SERVER: i64 = -1;

impl Wire for Steers {
    fn put(&self, to: &mut Vec<u8>) {
        (self.count, self.newest).put(to);
        (self.before, self.first).put(to);
        self.steps.put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let ((count, newest), (before, first)) = (Wire::take(from)?, Wire::take(from)?);
        let steps = Some(Vec::take(from)?).filter(|steps| steps.len() <= MOST_STEPS)?;
        Some(Self { count, newest, before, first, steps })
    }
}

/// The head of a packet with moving people. Behind it come their numbers, each as the distance from the last one,
/// and what has changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub count: u32,
    /// The clock of the server, in steps.
    pub tick: u32,
    pub number: u32,
    /// The last step of the guest that has been done.
    pub done: u32,
}

parts! {
    Head { count, tick, number, done }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::written;

    #[test]
    fn messages_come_back_and_broken_ones_do_not() {
        let whole = Whole {
            id: 300,
            kind: Kind::Human,
            origin: Origin { troop: 5, party: -1, entry: 2, dna: u32::MAX },
            ways: Ways {
                side: Side { team: 1, ..Side::default() },
                able: Able { strength: 12, ..Able::default() },
                factors: Factors::default(),
                most: 60.0,
                fixed: false,
                paces: [1.0, 0.5],
                is_seen: true,
                personal: vec![(3, 9)],
            },
            gear: Gear {
                items: [Some(Item { kind: 9, ..Item::default() }); 10],
                ..Gear::default()
            },
            scale: 1.0,
            begun: 60.0,
            player: Some(3),
            row: Row::default(),
        };
        let message = Tells::Come { all: vec![whole.clone(), whole] };
        let bytes = written(&message);
        assert_eq!(read(&bytes), Some(message));
        for length in 0..bytes.len() {
            assert_eq!(read::<Tells>(&bytes[..length]), None);
        }
        // Whatever bytes come, reading ends.
        let mut noise = 0x1234_5678_9abc_def0u64;
        for length in 0..3000 {
            let next = || {
                noise = noise.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (noise >> 56) as u8
            };
            let bytes: Vec<u8> = std::iter::repeat_with(next).take(length % 200).collect();
            _ = (read::<Tells>(&bytes), read::<Asks>(&bytes), read::<Steers>(&bytes));
        }
    }

    #[test]
    fn a_packet_of_steps_is_not_longer_than_it_may_be() {
        let steers = |count| Steers { steps: vec![Keys::default(); count], ..Steers::default() };
        assert_eq!(read(&written(&steers(MOST_STEPS))), Some(steers(MOST_STEPS)));
        assert_eq!(read::<Steers>(&written(&steers(MOST_STEPS + 1))), None);
    }
}
