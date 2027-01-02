//! What stands in a scene besides people: props, items, plants and entry points, in one list. A script knows
//! each of them by its place there, which it keeps for the whole mission. What comes later stands behind.

use crate::{
    Item, Mission,
    agents::{AgentId, Frame, Kind},
    itp,
    step::{Ground, Touch},
};
use glam::{Mat3, Quat, Vec3};
use openwarband_module::{Row, Table};
use openwarband_table::{Words, say};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

/// The place of something in the list.
pub type ThingId = usize;

/// Things in one mission, over all of its time.
pub const MOST_THINGS: usize = 1 << 16;
/// Seconds that a movement or a change takes at most.
const LONGEST: f32 = 86_400.0;
/// Metres from the middle of the world to its ends. Nothing stands farther away.
const WORLD: f32 = 100_000.0;
/// The largest and the smallest factor of the size of something.
const SCALES: [f32; 2] = [1e-3, 1e3];
/// Metres from the middle of the largest things to their ends.
const LARGEST: f32 = 30.0;
/// Metres from the feet of somebody of the usual size to his eyes, and how much higher they are on a horse of the usual size.
const EYES: [f32; 2] = [1.5, 0.9];
/// Metres from his eyes to what he uses, to what he picks up, and to the feet of somebody to whom he talks.
const USES: f32 = 2.7;
pub(crate) const PICKS_UP: f32 = 3.5;
const TALKS: f32 = 3.5;
/// Metres from the middle of a thing within which it takes along whoever stands on it.
const CARRIES: f32 = 60.0;

/// `mt_` in the source of the Warband Script Enhancer. Loops of scripts ask for it by the number plus 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sort {
    Prop,
    Entry,
    Item,
    Baggage,
    Plant,
    Passage,
    SpawnedItem,
    Missile,
    DeathItem,
    BrokenShield,
    SpawnedProp,
}

impl Sort {
    pub fn is_prop(self) -> bool {
        matches!(self, Self::Prop | Self::SpawnedProp)
    }

    /// A script counts props of the scene and those that it has made together.
    fn class(self) -> Self {
        if self.is_prop() { Self::Prop } else { self }
    }
}

/// A row of `scene_props.txt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropKind {
    pub id: String,
    /// `sokf_`.
    pub flags: u64,
    pub hit_points: i32,
    /// Whether anything comes of striking it, and of using it.
    pub notices: bool,
    pub usable: bool,
}

/// `ti_on_scene_prop_hit` and `ti_on_scene_prop_use`.
const ON_HIT: f64 = -42.0;
const ON_USE: f64 = -44.0;

/// `sokf_` that say what a thing does in a mission.
mod sokf {
    pub const MISSILES_NOT_ATTACHED: u64 = 0x8_0000;
    /// What `sokf_type_mask` leaves of a ladder.
    pub const LADDER: u64 = 0xb;
    pub const INVISIBLE: u64 = 0x4000;
    pub const DESTRUCTIBLE: u64 = 0x8000;
    pub const DONT_MOVE_AGENT_OVER: u64 = 0x20_0000;
}

impl PropKind {
    /// All kinds of a table that `openwarband_module` has read. Scripts know them by their place.
    pub fn all(table: &Table) -> Vec<Self> {
        let kind = |row: &Row| {
            let flags = row.whole("flags").unwrap_or(0) as u64;
            let triggers = row.rows("triggers");
            let has = |kind: f64| triggers.iter().any(|t| t.real("interval") == Some(kind));
            Self {
                id: row.text("id").map(|id| id.show().into_owned()).unwrap_or_default(),
                flags,
                hit_points: row.whole("hit_points").unwrap_or(0).clamp(0, i32::MAX.into()) as i32,
                notices: has(ON_HIT) || flags & sokf::DESTRUCTIBLE != 0,
                usable: has(ON_USE),
            }
        };
        table.rows("props").iter().map(kind).collect()
    }

    /// Whether nothing that was shot stays in it.
    pub fn keeps_nothing(&self) -> bool {
        self.flags & sokf::MISSILES_NOT_ATTACHED != 0
    }

    /// Whether people climb on it: `sokf_type_ladder`.
    pub fn is_ladder(&self) -> bool {
        self.flags & 0xff == sokf::LADDER
    }

    pub fn is_destructible(&self) -> bool {
        self.flags & sokf::DESTRUCTIBLE != 0
    }

    /// Seconds that somebody has to use it until something happens.
    pub fn use_time(&self) -> f32 {
        (self.flags >> 28 & 0xff) as f32
    }
}

/// Something as the file of a scene lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub sort: Sort,
    /// By this name its table knows it.
    pub name: String,
    pub at: Frame,
    pub scale: Vec3,
    pub variations: [i32; 2],
}

/// On its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    pub from: Frame,
    pub to: Frame,
    /// By the clock of the mission.
    pub begins: f64,
    pub lasts: f32,
    /// How far it rolls meanwhile, in radians around its X, and how far it had before.
    pub rolls: f32,
    pub rolled: f32,
}

impl Moving {
    fn share(&self, time: f64) -> f32 {
        match self.lasts {
            lasts if lasts > 0.0 => ((time - self.begins) as f32 / lasts).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    fn at(&self, share: f32) -> Frame {
        if share >= 1.0 {
            return self.to;
        }
        // The turn from one to the other. A thing that is mirrored stays so.
        let turn = Quat::from_mat3(&(self.to.axes * self.from.axes.inverse())).normalize();
        let axes = Mat3::from_quat(Quat::IDENTITY.slerp(turn, share)) * self.from.axes;
        let axes = if axes.is_finite() { axes } else { self.from.axes };
        Frame { at: self.from.at.lerp(self.to.at, share), axes }
    }
}

/// Becoming visible or invisible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub begins: f64,
    pub lasts: f32,
    pub from: f32,
    pub to: f32,
}

/// The mesh of a thing goes from one of its frames to another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deform {
    pub from: f32,
    pub to: f32,
    pub begins: f64,
    pub lasts: f32,
    /// It begins again at its end.
    pub cycles: bool,
    /// The triggers have heard that it has got there.
    pub is_over: bool,
}

impl Deform {
    /// The frame at a time, and how much of the way is done, from 0 to 1.
    pub fn at(&self, time: f64) -> (f32, f32) {
        let gone = match self.lasts {
            lasts if lasts > 0.0 => ((time - self.begins) / f64::from(lasts)).max(0.0),
            _ => 1.0,
        };
        let share = if self.cycles { gone.fract() } else { gone.min(1.0) } as f32;
        (self.from + (self.to - self.from) * share, share)
    }
}

/// Other materials for the parts of a mesh, by their numbers. All who draw it share one list.
pub type Paints = Arc<[(i64, Arc<str>)]>;

/// Parts of one thing that may have another material, and those of all things together.
const MOST_PAINTS: usize = 32;
const MOST_PAINTS_OF_ALL: usize = 4096;

/// A thing that is thrown about like a stone: `prop_instance_dynamics_`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tumbles {
    /// Kilograms, and how much of its way over the ground it loses.
    pub mass: f32,
    pub friction: f32,
    /// Metres and radians a second, along the axes of the scene.
    pub flies: Vec3,
    pub spins: Vec3,
}

impl Tumbles {
    fn is_still(&self) -> bool {
        self.flies.length() < 0.05 && self.spins.length() < 0.05
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub sort: Sort,
    /// Its number in the table of props or of items, or -1 if that does not have it.
    pub kind: i64,
    /// Whether an item is balanced, rusty and so on.
    pub modifier: i32,
    /// The very item that somebody has dropped, with its shots and what it can still take.
    pub item: Option<Item>,
    /// Where it was at the beginning.
    pub start: Frame,
    pub at: Frame,
    /// How far it has rolled around its X, in radians.
    pub rolled: f32,
    pub scale: Vec3,
    pub variations: [i32; 2],
    /// The level of detail that it is always drawn at, or 0.
    pub level: u8,
    /// Something that has been taken away keeps its number.
    pub there: bool,
    pub visible: bool,
    /// From 0 for what cannot be seen to 1.
    pub opacity: f32,
    /// Whether it stops anybody.
    pub solid: bool,
    pub team: i32,
    pub hit_points: f32,
    pub most_hit_points: f32,
    /// When it can be used again.
    pub usable_at: f64,
    pub moves: Option<Moving>,
    pub fade: Option<Fade>,
    pub deform: Option<Deform>,
    /// Other materials for the parts of its mesh, by their numbers, where -1 is all of them.
    pub paints: Paints,
    pub tumbles: Option<Tumbles>,
    /// When it is taken away.
    pub prunes_at: Option<f64>,
    /// Until when blows do less to it, because it has just got some.
    pub used_to_blows: f64,
    /// Another number each time that its place, its size, its kind or whether it stops anybody has changed. It
    /// is 0 as long as it is as in the file of the scene.
    pub changes: u32,
}

impl Thing {
    fn new(sort: Sort, kind: i64, at: Frame) -> Self {
        Self {
            sort,
            kind,
            modifier: 0,
            item: None,
            start: at,
            at,
            rolled: 0.0,
            scale: Vec3::ONE,
            variations: [0; 2],
            level: 0,
            there: true,
            visible: true,
            opacity: 1.0,
            solid: true,
            team: -1,
            hit_points: 0.0,
            most_hit_points: 0.0,
            usable_at: 0.0,
            moves: None,
            fade: None,
            deform: None,
            paints: Paints::default(),
            tumbles: None,
            prunes_at: None,
            used_to_blows: 0.0,
            changes: 0,
        }
    }

    /// Brings everything about it to what a thing can be, whoever has said it: a script, a plugin or a server.
    fn bound(&mut self) {
        const MOST: f32 = 1e6;
        /// Metres or radians a second.
        const FASTEST: f32 = 1000.0;
        let near = |v: f32| between(v, -MOST, MOST);
        let long = |v: f32| between(v, 0.0, LONGEST);
        let share = |v: f32| between(v, 0.0, 1.0);
        let fast = |v: Vec3| Vec3::from(v.to_array().map(|v| between(v, -FASTEST, FASTEST)));
        (self.start, self.at) = (in_world(self.start), in_world(self.at));
        (self.scale, self.rolled) = (within(self.scale), near(self.rolled));
        self.opacity = share(self.opacity);
        if let Some(own) = &mut self.moves {
            (own.from, own.to) = (in_world(own.from), in_world(own.to));
            (own.lasts, own.rolls, own.rolled) =
                (long(own.lasts), near(own.rolls), near(own.rolled));
        }
        if let Some(own) = &mut self.fade {
            (own.from, own.to, own.lasts) = (share(own.from), share(own.to), long(own.lasts));
        }
        if let Some(own) = &mut self.deform {
            (own.from, own.to, own.lasts) = (near(own.from), near(own.to), long(own.lasts));
        }
        if let Some(own) = &mut self.tumbles {
            own.mass = between(own.mass, 1e-3, MOST);
            own.friction = between(own.friction, 0.0, MOST);
            (own.flies, own.spins) = (fast(own.flies), fast(own.spins));
        }
    }

    /// Where it is, with what it has rolled.
    pub fn frame(&self) -> Frame {
        match self.rolled {
            0.0 => self.at,
            rolled => Frame { axes: self.at.axes * Mat3::from_rotation_x(rolled), ..self.at },
        }
    }

    /// The same at a time that has just been.
    pub fn frame_at(&self, time: f64) -> Frame {
        let Some(moves) = self.moves else { return self.frame() };
        let share = moves.share(time);
        let Frame { at, axes } = moves.at(share);
        let rolled = moves.rolled + moves.rolls * share;
        Frame { at, axes: axes * Mat3::from_rotation_x(rolled) }
    }

    /// Whether it is not as in the file of the scene.
    pub fn is_apart(&self) -> bool {
        self.changes > 0
            || !self.visible
            || self.opacity < 1.0
            || self.deform.is_some()
            || !self.paints.is_empty()
    }

    fn changed(&mut self) {
        self.changes = self.changes.wrapping_add(1).max(1);
    }

    /// Whether time changes anything about it.
    fn is_busy(&self) -> bool {
        let tumbles = self.tumbles.is_some_and(|tumbles| !tumbles.is_still());
        self.there
            && (self.moves.is_some()
                || self.fade.is_some()
                || self.prunes_at.is_some()
                || self.deform.is_some_and(|deform| !deform.is_over)
                || tumbles)
    }
}

/// What has happened to a thing, for its triggers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Occurs {
    /// It is on its way for so many seconds more.
    Goes(f32),
    Arrived,
    /// Its mesh goes from one frame to another for so many seconds more.
    Deforms(f32),
    Deformed,
    /// Somebody begins to use it, has used it, or has given that up.
    Begins(AgentId),
    Used(AgentId),
    Stops(AgentId),
    Struck(Struck),
    /// It has been destroyed by this agent, or by nobody, which is -1.
    Broken(i64),
}

/// A blow or a shot that has met a prop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub by: AgentId,
    pub weapon: Option<Item>,
    pub missile: Option<Item>,
    pub damage: f32,
    pub at: Vec3,
}

/// What somebody uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Using {
    pub thing: ThingId,
    /// Since when, by the clock of the mission.
    pub since: f64,
    /// It is done, and he has not let go yet.
    pub done: bool,
}

/// All of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Things {
    all: Vec<Thing>,
    /// Those that are there, by what they are.
    kinds: BTreeMap<(Sort, i64), Vec<ThingId>>,
    /// Those that time changes.
    busy: BTreeSet<ThingId>,
    /// Those that something comes of if they are struck, and if they are used.
    noticing: BTreeSet<ThingId>,
    usable: BTreeSet<ThingId>,
    /// Items that were put there while the mission goes on.
    pub(crate) items: BTreeSet<ThingId>,
    /// Those that people have dropped, the oldest one first, and by whom.
    pub(crate) dropped: VecDeque<(AgentId, ThingId)>,
    /// Parts of things that have another material.
    painted: usize,
    /// Numbers of items that lay there and are gone. The next ones get them.
    free: Vec<ThingId>,
    occurs: Vec<(ThingId, Occurs)>,
    /// Until when time has passed for them.
    passed: f64,
}

impl Thing {
    /// The row of a prop in its table.
    fn prop_kind<'k>(&self, kinds: &'k [PropKind]) -> Option<&'k PropKind> {
        kinds.get(usize::try_from(self.kind).ok().filter(|_| self.sort.is_prop())?)
    }
}

impl Things {
    /// What kind of prop one of them is.
    pub(crate) fn kind<'k>(&self, id: ThingId, kinds: &'k [PropKind]) -> Option<&'k PropKind> {
        self.all.get(id)?.prop_kind(kinds)
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// By its number in a script. What has been taken away is not found.
    pub fn find(&self, number: i64) -> Option<ThingId> {
        let id = usize::try_from(number).ok()?;
        self.all.get(id).is_some_and(|thing| thing.there).then_some(id)
    }

    pub fn get(&self, id: ThingId) -> Option<&Thing> {
        self.all.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (ThingId, &Thing)> {
        self.all.iter().enumerate()
    }

    /// Those of one kind that are there, in their order.
    pub fn of(&self, sort: Sort, kind: i64) -> &[ThingId] {
        self.kinds.get(&(sort.class(), kind)).map_or(&[], Vec::as_slice)
    }

    /// Whether there is no room for another one of this sort.
    fn is_full(&self, sort: Sort) -> bool {
        self.all.len() >= MOST_THINGS && (sort != Sort::SpawnedItem || self.free.is_empty())
    }

    fn add(&mut self, mut thing: Thing) -> ThingId {
        // Only a place where nothing is any more.
        let free = match thing.sort {
            Sort::SpawnedItem => self.free.pop().filter(|id| !self.all[*id].there),
            _ => None,
        };
        let id = free.unwrap_or(self.all.len());
        let of = self.kinds.entry((thing.sort.class(), thing.kind)).or_default();
        of.insert(of.partition_point(|other| *other < id), id);
        match self.all.get_mut(id) {
            Some(place) => {
                // Whoever has seen the one before sees that this is another one.
                thing.changes = place.changes.wrapping_add(1).max(1);
                *place = thing;
            }
            None => self.all.push(thing),
        }
        id
    }

    /// Notes that something has happened. What nobody asks for is not kept without an end.
    pub fn note(&mut self, thing: ThingId, what: Occurs) {
        if self.occurs.len() < MOST_THINGS {
            self.occurs.push((thing, what));
        }
    }

    /// Changes something, and remembers whether time has to do with it from here on.
    pub fn change(&mut self, id: ThingId, does: impl FnOnce(&mut Thing)) {
        let Some(thing) = self.all.get_mut(id).filter(|thing| thing.there) else { return };
        let looks = |thing: &Thing| (thing.at, thing.rolled, thing.scale, thing.solid);
        let before = looks(thing);
        does(thing);
        thing.bound();
        if looks(thing) != before {
            thing.changed();
        }
        match thing.is_busy() {
            true => self.busy.insert(id),
            false => self.busy.remove(&id),
        };
    }

    /// Takes something away. Its number stays its own, unless it was an item that somebody has put there: the
    /// next one of those gets it.
    pub fn remove(&mut self, id: ThingId) {
        let Some(thing) = self.all.get_mut(id).filter(|thing| thing.there) else { return };
        thing.there = false;
        thing.changed();
        let is_item = thing.sort == Sort::SpawnedItem;
        self.painted = self.painted.saturating_sub(thing.paints.len());
        thing.paints = Paints::default();
        self.detach(id);
        if is_item {
            self.free.push(id);
        }
    }

    /// Takes something off all lists. It keeps its number and its place.
    fn detach(&mut self, id: ThingId) {
        let Some(thing) = self.all.get(id) else { return };
        for set in [&mut self.busy, &mut self.noticing, &mut self.usable, &mut self.items] {
            set.remove(&id);
        }
        let kind = (thing.sort.class(), thing.kind);
        if let Some(all) = self.kinds.get_mut(&kind) {
            all.retain(|other| *other != id);
            if all.is_empty() {
                self.kinds.remove(&kind);
            }
        }
        self.dropped.retain(|(_, own)| *own != id);
    }

    /// Lets time pass. Gives those that have moved, each with where it was.
    fn pass(&mut self, time: f64) -> Vec<(ThingId, Frame)> {
        let mut moved = vec![];
        let before = std::mem::replace(&mut self.passed, time);
        for id in self.busy.clone() {
            let Some(thing) = self.all.get_mut(id) else { continue };
            if thing.prunes_at.is_some_and(|prunes| time >= prunes) {
                self.remove(id);
                continue;
            }
            if let Some(fade) = thing.fade {
                let share = match fade.lasts {
                    lasts if lasts > 0.0 => ((time - fade.begins) as f32 / lasts).clamp(0.0, 1.0),
                    _ => 1.0,
                };
                thing.opacity = fade.from + (fade.to - fade.from) * share;
                if share >= 1.0 {
                    thing.fade = None;
                }
            }
            let mut occurs = None;
            if let Some(moves) = thing.moves {
                let (share, before) = (moves.share(time), thing.frame());
                thing.at = moves.at(share);
                thing.rolled = moves.rolled + moves.rolls * share;
                if thing.frame() != before {
                    thing.changed();
                    moved.push((id, before));
                }
                if share >= 1.0 {
                    thing.moves = None;
                    occurs = Some(Occurs::Arrived);
                } else {
                    let left = (moves.begins + f64::from(moves.lasts) - time) as f32;
                    occurs = Some(Occurs::Goes(left));
                }
            }
            let mut deforms = [None; 2];
            if let Some(deform) = thing.deform.as_mut().filter(|deform| !deform.is_over) {
                // Each round counts by itself. One without length is over at once.
                let lasts = f64::from(deform.lasts);
                let rounds = |time: f64| ((time - deform.begins) / lasts).floor().max(0.0);
                let ends = lasts <= 0.0 || rounds(time) > rounds(before);
                let left = match deform.cycles && lasts > 0.0 && !ends {
                    true => lasts * (1.0 + rounds(time)) - (time - deform.begins),
                    false => deform.begins + lasts - time,
                };
                deform.is_over = ends && !(deform.cycles && lasts > 0.0);
                let left = if ends { left.min(0.0) } else { left };
                deforms = [ends.then_some(Occurs::Deformed), Some(Occurs::Deforms(left as f32))];
            }
            if !thing.is_busy() {
                self.busy.remove(&id);
            }
            occurs
                .into_iter()
                .chain(deforms.into_iter().flatten())
                .for_each(|what| self.note(id, what));
        }
        moved
    }
}

/// What a thing looks like, by the names of its table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Look<'a> {
    Prop(&'a str),
    Item(&'a str),
}

impl Mission {
    /// What a prop or an item looks like.
    pub fn look(&self, thing: &Thing) -> Option<Look<'_>> {
        if let Some(kind) = self.prop_kind(thing) {
            return Some(Look::Prop(&kind.id));
        }
        let is_item = matches!(thing.sort, Sort::Item | Sort::SpawnedItem);
        let kind = usize::try_from(thing.kind).ok().filter(|_| is_item)?;
        self.rules.items.get(kind).map(|kind| Look::Item(&kind.id))
    }

    /// Puts something into the scene. The error says why there is no room for it.
    pub fn put_thing(&mut self, sort: Sort, kind: i64, at: Frame) -> Result<ThingId, Words> {
        if self.things.is_full(sort) {
            return Err(say!(
                "a mission has room for {MOST_THINGS} props, items and plants",
                "一场任务最多 {MOST_THINGS} 个物件、物品和植物"
            ));
        }
        let mut thing = Thing::new(sort, kind, in_world(at));
        self.become_kind(&mut thing);
        let id = self.things.add(thing);
        self.follow_kind(id);
        Ok(id)
    }

    /// Gives a thing what its kind says.
    fn become_kind(&self, thing: &mut Thing) {
        thing.item = None;
        let Some(kind) = self.prop_kind(thing) else { return };
        thing.visible = kind.flags & sokf::INVISIBLE == 0;
        thing.hit_points = kind.hit_points as f32;
        thing.most_hit_points = thing.hit_points;
    }

    /// The row of a prop in its table.
    pub fn prop_kind(&self, thing: &Thing) -> Option<&PropKind> {
        thing.prop_kind(&self.rules.props)
    }

    /// Puts up what the file of a scene lists, in its order. The answer is how many of them there is no room
    /// for.
    pub fn furnish(&mut self, all: &[Standing]) -> usize {
        let numbers = |names: &mut dyn Iterator<Item = &str>| -> BTreeMap<String, i64> {
            names.enumerate().map(|(number, name)| (name.to_owned(), number as i64)).collect()
        };
        let props = numbers(&mut self.rules.props.iter().map(|kind| kind.id.as_str()));
        let items = numbers(&mut self.rules.items.iter().map(|kind| kind.id.as_str()));
        for (n, standing) in all.iter().enumerate() {
            let kind = match standing.sort {
                Sort::Prop => props.get(&standing.name),
                Sort::Item => items.get(&standing.name),
                _ => None,
            };
            let kind = kind.copied().unwrap_or(-1);
            let Ok(id) = self.put_thing(standing.sort, kind, standing.at) else {
                return all.len() - n;
            };
            let thing = &mut self.things.all[id];
            (thing.scale, thing.variations) = (within(standing.scale), standing.variations);
        }
        0
    }

    /// Puts something into the scene that was not in its file.
    pub fn spawn(&mut self, sort: Sort, kind: i64, at: Frame) -> Result<ThingId, Words> {
        let id = self.put_thing(sort, kind, at)?;
        self.things.all[id].changed();
        Ok(id)
    }

    /// Puts an item on the ground, for so many seconds if there are any.
    pub fn drop_item(&mut self, item: Item, at: Frame, seconds: f32) -> Result<ThingId, Words> {
        let id = self.spawn(Sort::SpawnedItem, item.kind.into(), at)?;
        let ends = (seconds > 0.0).then(|| self.time + f64::from(seconds));
        self.things.change(id, |thing| {
            (thing.modifier, thing.prunes_at, thing.solid) = (item.modifier, ends, false);
            thing.item = Some(item);
        });
        Ok(id)
    }

    /// Makes something else out of all things of a kind. Each of them is looked at once.
    pub fn replace_things(&mut self, sort: Sort, kind: i64, new_sort: Sort, new_kind: i64) {
        let (old, new) = ((sort.class(), kind), (new_sort.class(), new_kind));
        if old == new {
            return;
        }
        let all = self.things.kinds.remove(&old).unwrap_or_default();
        for &id in &all {
            let mut thing = self.things.all[id].clone();
            (thing.sort, thing.kind) = (new_sort, new_kind);
            self.become_kind(&mut thing);
            thing.changed();
            self.things.all[id] = thing;
            self.follow_kind(id);
        }
        let others = self.things.kinds.entry(new).or_default();
        others.extend(all);
        // Both parts are in order already, which costs only one look at each.
        others.sort();
    }

    /// Puts something at this number as a server has it, whatever was there. Numbers before it that nobody has had
    /// yet stand for things that are gone. It keeps to the same limits as what scripts do. If it cannot be at all,
    /// this is why.
    pub fn receive_thing(&mut self, id: ThingId, mut thing: Thing) -> Result<(), Words> {
        if id >= MOST_THINGS {
            return Err(say!("there is no thing {id}", "没有编号是 {id} 的物件"));
        }
        let moves = thing.moves.iter().flat_map(|own| [&own.from, &own.to]);
        let frames = [&thing.start, &thing.at].into_iter().chain(moves);
        if frames.into_iter().any(|frame| !are_turned(&frame.axes)) {
            return Err(say!(
                "thing {id} has axes that nothing can have",
                "{id} 号物件的三个轴不成立"
            ));
        }
        thing.bound();
        let paints = std::mem::take(&mut thing.paints);
        while self.things.len() <= id {
            let nothing = Thing::new(Sort::SpawnedProp, -1, Frame::default());
            self.things.all.push(Thing { there: false, changes: 1, ..nothing });
        }
        self.things.detach(id);
        let before = &self.things.all[id];
        self.things.painted = self.things.painted.saturating_sub(before.paints.len());
        let changes = before.changes;
        let (class, kind, there) = (thing.sort.class(), thing.kind, thing.there);
        self.things.all[id] = Thing { changes, ..thing };
        self.things.all[id].changed();
        if there {
            let of = self.things.kinds.entry((class, kind)).or_default();
            of.insert(of.partition_point(|other| *other < id), id);
            self.follow_kind(id);
        }
        if paints.iter().all(|(part, material)| self.paint(id, *part, material)) {
            return Ok(());
        }
        Err(say!("too many parts of things have another material", "换了材质的物件部件太多"))
    }

    /// Makes something else out of a thing, which stays where it is.
    pub fn replace_thing(&mut self, id: ThingId, sort: Sort, kind: i64) {
        let Some(mut thing) = self.things.get(id).filter(|thing| thing.there).cloned() else {
            return;
        };
        self.things.detach(id);
        (thing.sort, thing.kind) = (sort, kind);
        self.become_kind(&mut thing);
        thing.changed();
        let of = self.things.kinds.entry((sort.class(), kind)).or_default();
        of.insert(of.partition_point(|other| *other < id), id);
        self.things.all[id] = thing;
        self.follow_kind(id);
    }

    /// Puts something on the lists for what may happen to it.
    fn follow_kind(&mut self, id: ThingId) {
        let Some(thing) = self.things.get(id) else { return };
        let kind = self.prop_kind(thing);
        let (notices, usable) = kind.map_or((false, false), |kind| (kind.notices, kind.usable));
        let (is_busy, is_item) = (thing.is_busy(), thing.sort == Sort::SpawnedItem);
        let things = &mut self.things;
        for (set, is_on) in [
            (&mut things.noticing, notices),
            (&mut things.usable, usable),
            (&mut things.busy, is_busy),
            (&mut things.items, is_item),
        ] {
            if is_on {
                set.insert(id);
            } else {
                set.remove(&id);
            }
        }
        if !is_item {
            things.dropped.retain(|(_, own)| *own != id);
        }
    }

    /// Gives a part of a thing another material, or with -1 all of them. False if too many have one already.
    pub fn paint(&mut self, id: ThingId, part: i64, material: &str) -> bool {
        let part = part.max(-1);
        let Some(thing) = self.things.get(id).filter(|thing| thing.there) else { return true };
        // One for all takes the place of those before.
        let kept = thing.paints.iter().filter(|(own, _)| part >= 0 && *own != part).cloned();
        let paints: Paints = kept.chain([(part, material.into())]).collect();
        let all = self.things.painted.saturating_sub(thing.paints.len()) + paints.len();
        if paints.len() > MOST_PAINTS || all > MOST_PAINTS_OF_ALL {
            return false;
        }
        self.things.painted = all;
        self.things.change(id, |thing| thing.paints = paints);
        true
    }

    /// Lets something go to a place in so many seconds, and roll meanwhile.
    pub fn send_thing(&mut self, id: ThingId, to: Frame, seconds: f32, rolls: f32) {
        let begins = self.time;
        let lasts = if seconds.is_finite() { seconds.clamp(0.0, LONGEST) } else { 0.0 };
        let to = in_world(to);
        self.things.change(id, |thing| {
            let (from, rolled) = (thing.at, thing.rolled);
            thing.moves = Some(Moving { from, to, begins, lasts, rolls, rolled });
        });
    }

    /// Puts something elsewhere at once. It does not go on to where it was going.
    pub fn place_thing(&mut self, id: ThingId, at: Frame) {
        self.things.change(id, |thing| (thing.at, thing.moves) = (in_world(at), None));
    }

    pub fn scale_thing(&mut self, id: ThingId, scale: Vec3) {
        self.things.change(id, |thing| thing.scale = within(scale));
    }

    pub fn fade_thing(&mut self, id: ThingId, to: f32, seconds: f32) {
        let begins = self.time;
        let lasts = if seconds.is_finite() { seconds.clamp(0.0, LONGEST) } else { 0.0 };
        self.things.change(id, |thing| {
            thing.fade = Some(Fade { begins, lasts, from: thing.opacity, to });
        });
    }

    /// Moves what is on its way, together with whoever stands on it.
    /// Brings the props along that people carry.
    pub(crate) fn carry_things(&mut self) {
        let rules = self.rules.clone();
        let carries = self.agents.carried.iter().filter(|(_, all)| all.iter().any(Option::is_some));
        let carries: Vec<AgentId> = carries.map(|(id, _)| *id).collect();
        for id in carries.into_iter().filter(|id| self.agents.there[*id]).collect::<Vec<_>>() {
            let frame = self.agents.frame(id);
            let bones = rules.body(self.agents.kinds[id]).map(|figure| self.bones(figure, id));
            let bones = bones.unwrap_or_default();
            for carried in self.agents.carries(id).into_iter().flatten() {
                let bone = bones.get(carried.bone).or(bones.first());
                let (from, turned) = match bone {
                    Some(bone) => (bone.translation.into(), Mat3::from(bone.matrix3)),
                    None => (frame.at, frame.axes),
                };
                let axis = |n: usize| turned.col(n).normalize_or(frame.axes.col(n));
                let axes = match carried.turns {
                    true => Mat3::from_cols(axis(0), axis(1), axis(2)),
                    false => frame.axes,
                };
                let at = in_world(Frame { at: from + axes * carried.offset, axes });
                if let Some(prop) = usize::try_from(carried.prop).ok()
                    && self.things.get(prop).is_some_and(|thing| thing.there && thing.at != at)
                {
                    self.things.change(prop, |thing| (thing.at, thing.moves) = (at, None));
                }
            }
        }
    }

    pub(crate) fn move_things(&mut self, ground: &dyn Ground) {
        if self.things.busy.is_empty() {
            return;
        }
        self.tumble(ground);
        let standing = self.stands_on(ground);
        for (thing, before) in self.things.pass(self.time) {
            let now = self.things.all[thing].frame();
            let turn = now.axes * before.axes.inverse();
            for (id, _) in standing.iter().filter(|(_, on)| *on == thing) {
                let at = self.agents.bodies[*id].at;
                let to = now.at + turn * (at - before.at);
                if to.is_finite() {
                    self.agents.bodies[*id].at = to;
                }
            }
        }
    }

    /// Lets things fall, slide and spin that scripts have thrown. They meet the scene with their middle.
    fn tumble(&mut self, ground: &dyn Ground) {
        const GRAVITY: f32 = 9.81;
        /// Metres a second that nothing goes beyond.
        const FASTEST: f32 = 200.0;
        let seconds = crate::STEP * self.time_speed;
        for id in self.things.busy.clone() {
            let Some(thing) = self.things.get(id).filter(|thing| thing.moves.is_none()) else {
                continue;
            };
            let Some(mut tumbles) = thing.tumbles.filter(|tumbles| !tumbles.is_still()) else {
                continue;
            };
            let mut at = thing.at;
            tumbles.flies.z -= GRAVITY * seconds;
            tumbles.flies = tumbles.flies.clamp_length_max(FASTEST);
            let to = at.at + tumbles.flies * seconds;
            // It does not meet itself, and lies on whatever is right below it.
            let met = ground.touches(at.at, to - Vec3::Z * 0.015);
            let met = met.filter(|touch| touch.thing != Some(id));
            at.at = to;
            if let Some(touch) = met {
                // It goes on along the surface.
                let above = (to - touch.at).dot(touch.normal);
                at.at = to + touch.normal * (0.01 - above);
                tumbles.flies -= touch.normal * tumbles.flies.dot(touch.normal);
                let slows = (tumbles.friction * GRAVITY * seconds).max(0.0);
                let fast = tumbles.flies.length();
                tumbles.flies *= if fast > slows { 1.0 - slows / fast } else { 0.0 };
                tumbles.spins *= (1.0 - 5.0 * seconds).max(0.0);
            }
            let turn = tumbles.spins * seconds;
            let turned = Mat3::from_quat(Quat::from_scaled_axis(turn));
            at.axes = turned * at.axes;
            self.things.change(id, |thing| {
                (thing.at, thing.tumbles) = (in_world(at), Some(tumbles));
            });
        }
    }

    /// Who stands on something that moves.
    fn stands_on(&self, ground: &dyn Ground) -> Vec<(AgentId, ThingId)> {
        let carries = |id: &ThingId| {
            let thing = &self.things.all[*id];
            let stays = |kind: &PropKind| kind.flags & sokf::DONT_MOVE_AGENT_OVER != 0;
            thing.moves.is_some() && thing.solid && !self.prop_kind(thing).is_some_and(stays)
        };
        let moving: Vec<ThingId> = self.things.busy.iter().copied().filter(carries).collect();
        if moving.is_empty() {
            return vec![];
        }
        let near =
            |at: Vec3| moving.iter().any(|id| self.things.all[*id].at.at.distance(at) < CARRIES);
        let on = |id: AgentId| {
            let at = self.agents.bodies[id].at;
            let goes = self.agents.riding[id].horse.is_none() && near(at);
            let thing = goes.then(|| on_what(ground, at)).flatten()?;
            moving.contains(&thing).then_some((id, thing))
        };
        self.agents.iter().filter_map(on).collect()
    }

    /// What has happened to things since somebody asked.
    pub fn take_occurs(&mut self) -> Vec<(ThingId, Occurs)> {
        std::mem::take(&mut self.things.occurs)
    }

    /// Notes a blow at a prop, if it notices blows. The answer is whether it does.
    pub(crate) fn meet_prop(&mut self, thing: Option<ThingId>, struck: Struck) -> bool {
        let Some(thing) = thing.filter(|id| self.things.noticing.contains(id)) else {
            return false;
        };
        let damage = self.felt_by(thing, &struck);
        self.things.note(thing, Occurs::Struck(Struck { damage, ..struck }));
        true
    }

    /// How much of a blow a prop feels. One of its own team does nothing to it, and it gets used to blows that come soon
    /// one after the other.
    fn felt_by(&mut self, thing: ThingId, struck: &Struck) -> f32 {
        let has_bonus = |item: Item| {
            let kind = item.of(&self.rules.items);
            kind.is_some_and(|kind| kind.has(itp::BONUS_AGAINST_SHIELD))
        };
        let flies = struck.missile.is_some();
        let bonus = struck.weapon.is_some_and(has_bonus) || struck.missile.is_some_and(has_bonus);
        let [by_missile, by_bonus] = self.fighting.to_props;
        let factor = if flies { by_missile } else { 1.0 } * if bonus { by_bonus } else { 1.0 };
        let (team, now) = (self.agents.sides[struck.by].team, self.time);
        let Some(own) = self.things.all.get_mut(thing) else { return 0.0 };
        if own.team == team && team >= 0 {
            return 0.0;
        }
        let used = (own.used_to_blows - now).max(0.0) as f32;
        own.used_to_blows = now + f64::from((used + struck.damage / 80.0).min(1.2));
        struck.damage * factor * (1.0 - used).max(0.4)
    }

    /// Takes points from a prop. One that has none left does not stop anybody any more. The answer is whether
    /// it has been destroyed by this.
    pub fn damage_thing(&mut self, id: ThingId, damage: f32) -> bool {
        let Some(thing) = self.things.get(id).filter(|thing| thing.hit_points > 0.0) else {
            return false;
        };
        let breaks = self.prop_kind(thing).is_some_and(PropKind::is_destructible);
        let left = thing.hit_points - damage.max(0.0);
        self.things.change(id, |thing| {
            thing.hit_points = left;
            thing.solid &= left > 0.0;
        });
        breaks && left <= 0.0
    }

    /// Lets those use things who want to.
    pub(crate) fn use_things(&mut self, ground: &dyn Ground) {
        let wants = |mission: &Self, id: AgentId| {
            mission.agents.controls[id].uses && mission.agents.is_alive(id)
        };
        for id in self.who_does(|does| does.uses) {
            let (wants, using) = (wants(self, id), self.agents.doing[id].uses);
            if !wants && using.is_none() {
                continue;
            }
            let near = |thing: ThingId| {
                let thing = &self.things.all[thing];
                thing.there && thing.at.at.distance(self.agents.at(id)) < LARGEST
            };
            self.agents.doing[id].uses = match using {
                None => self.usable_for(ground, id).map(|thing| {
                    self.things.note(thing, Occurs::Begins(id));
                    Using { thing, since: self.time, done: false }
                }),
                Some(using) if !wants || !near(using.thing) => {
                    if !using.done {
                        self.things.note(using.thing, Occurs::Stops(id));
                    }
                    None
                }
                Some(using) if !using.done => {
                    let kind = self.prop_kind(&self.things.all[using.thing]);
                    let lasts = kind.map_or(0.0, PropKind::use_time);
                    let done = self.time - using.since >= f64::from(lasts);
                    if done {
                        self.things.note(using.thing, Occurs::Used(id));
                    }
                    Some(Using { done, ..using })
                }
                using => using,
            };
        }
    }

    /// Where the eyes of somebody are.
    pub(crate) fn eyes_of(&self, id: AgentId) -> Vec3 {
        let horse = self.agents.riding[id].horse.map_or(0.0, |horse| self.size(horse));
        self.agents.at(id) + Vec3::Z * (EYES[0] * self.size(id) + EYES[1] * horse)
    }

    /// Whom somebody could talk to: the nearest one right before him.
    pub fn person_ahead(&self, id: AgentId) -> Option<AgentId> {
        let agents = &self.agents;
        let (at, yaw) = (agents.frame(id).at, agents.bodies[id].look.x);
        let (ahead, eyes) = (Quat::from_rotation_z(yaw) * Vec3::Y, self.eyes_of(id));
        let way = |other: AgentId| agents.frame(other).at - at;
        let good = |other: &AgentId| {
            let way = way(*other);
            *other != id
                && agents.kinds[*other] == Kind::Human
                && agents.is_alive(*other)
                && agents.frame(*other).at.distance(eyes) < TALKS
                && way.normalize_or(ahead).dot(ahead) > 0.7
        };
        agents.iter().filter(good).min_by(|a, b| way(*a).length().total_cmp(&way(*b).length()))
    }

    /// What somebody looks at who is near enough to use it.
    pub fn usable_for(&self, ground: &dyn Ground, id: AgentId) -> Option<ThingId> {
        if self.things.usable.is_empty() {
            return None;
        }
        let look = self.agents.bodies[id].look;
        let ahead = Quat::from_rotation_z(look.x) * Quat::from_rotation_x(look.y) * Vec3::Y;
        let eye = self.eyes_of(id);
        let seen = ground.touches(eye, eye + ahead * USES)?.thing?;
        // The scene may have more than there was room for in the list.
        let thing = self.things.get(seen).filter(|_| self.things.usable.contains(&seen))?;
        (thing.usable_at <= self.time).then_some(seen)
    }
}

/// The thing whose surface is right below somebody's feet.
pub fn on_what(ground: &dyn Ground, at: Vec3) -> Option<ThingId> {
    stands_on(ground, at)?.thing
}

/// The surface right under somebody's feet.
pub fn stands_on(ground: &dyn Ground, at: Vec3) -> Option<Touch> {
    ground.touches(at + Vec3::Z * 0.5, at - Vec3::Z * 0.5)
}

/// Whether these are the axes of something that has been turned, and not flat or far too long.
fn are_turned(axes: &Mat3) -> bool {
    let all = [axes.x_axis, axes.y_axis, axes.z_axis];
    let [x, y, z] = all.map(Vec3::normalize_or_zero);
    all.iter().all(|v| (0.1..10.0).contains(&v.length())) && x.cross(y).dot(z).abs() > 0.1
}

/// A place that something can have. Whatever cannot be turned like that stands upright.
fn in_world(frame: Frame) -> Frame {
    let at = if frame.at.is_finite() { frame.at } else { Vec3::ZERO };
    Frame {
        at: at.clamp(Vec3::splat(-WORLD), Vec3::splat(WORLD)),
        axes: if are_turned(&frame.axes) { frame.axes } else { Mat3::IDENTITY },
    }
}

/// Within these two. For whatever is no number it is 0, or the one that is nearer to it.
fn between(value: f32, least: f32, most: f32) -> f32 {
    if value.is_finite() { value.clamp(least, most) } else { 0f32.clamp(least, most) }
}

fn within(scale: Vec3) -> Vec3 {
    let [low, high] = SCALES;
    let part = |v: f32| match v {
        v if !v.is_finite() => 1.0,
        // Below 0 it is mirrored.
        v => v.abs().clamp(low, high).copysign(v),
    };
    Vec3::from_array(scale.to_array().map(part))
}
