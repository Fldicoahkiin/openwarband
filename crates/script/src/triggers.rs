//! Triggers: what a module wants done when something happens.
//!
//! Whoever knows that something has happened says so with [`Machine::event`]: what it belongs to, what kind it
//! is by the numbers of `header_triggers.py`, and up to four values. The triggers for it run in the order
//! of their table.

use crate::{
    hooks::TriggerHook,
    machine::{Does, Given, Machine},
    program::{Part, Program},
    state::Position,
};
use openwarband_mission::ThingId;
use openwarband_module::{Problem, Row, Table};
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What triggers belong to. The number is that of the thing in its table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Place {
    /// `simple_triggers.txt`, and behind them `triggers.txt`.
    Map,
    Mission(u32),
    Presentation(u32),
    Item(u32),
    Prop(u32),
    Icon(u32),
}

/// A trigger with this time to wait until it is ready again never is.
const ONCE: f64 = 100_000_000.0;

/// What a trigger consists of: operations, or a function of a plugin.
#[derive(Clone)]
pub(crate) enum Body {
    /// There are no operations. That is as good as a condition that holds.
    Nothing,
    Part(Part),
    Hook(TriggerHook),
}

#[derive(Clone)]
pub(crate) struct Trigger {
    /// Its place in the table of the module, or a number that a plugin has got for it.
    id: u32,
    /// It is one of a plugin that runs only once, and has done so. Those of the module are in the state.
    spent: bool,
    /// Below 0 it is the kind of an event. Otherwise it is the time after which it is looked at again.
    check: f64,
    /// Time between the condition and what follows from it.
    delay: f64,
    /// Time until it is looked at again after that.
    rearm: f64,
    condition: Body,
    consequence: Body,
}

/// Where a trigger that has to do with time has got to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    /// Time until it is looked at again.
    pub left: f64,
    /// Its condition has held, and this is the time until something follows from that.
    pub follows: Option<f64>,
}

/// Something that has happened, with everything that a trigger can ask about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Happened {
    /// By the numbers of `header_triggers.py`.
    pub kind: i64,
    pub values: Vec<i64>,
    /// What stands in registers when its triggers run, by their numbers.
    pub registers: Vec<(usize, i64)>,
    pub positions: Vec<(usize, Position)>,
    /// The prop that it has to do with.
    pub thing: Option<ThingId>,
}

impl Happened {
    pub(crate) fn new(kind: i64, values: Vec<i64>) -> Self {
        Self { kind, values, ..Self::default() }
    }
}

/// What has happened, for the operations that ask.
#[derive(Clone, Debug)]
pub(crate) struct Happening {
    pub kind: i64,
    pub values: Vec<i64>,
    /// What the triggers belong to that run now.
    pub place: Option<Place>,
    /// The prop that they have to do with.
    pub thing: Option<ThingId>,
    /// Where the next particles and lamps come, in metres along the axes of that thing, and their colour.
    pub offset: [f32; 3],
    pub color: [f32; 3],
}

impl Default for Happening {
    fn default() -> Self {
        // Scripts count colours in hundredths, and they begin at 255.
        Self {
            kind: 0,
            values: vec![],
            place: None,
            thing: None,
            offset: [0.0; 3],
            color: [2.55; 3],
        }
    }
}

/// Triggers of plugins have numbers from here on.
const OF_PLUGINS: u32 = 1 << 31;

pub(crate) struct Triggers {
    places: BTreeMap<Place, Vec<Trigger>>,
    next: u32,
}

impl Default for Triggers {
    fn default() -> Self {
        Self { places: BTreeMap::new(), next: OF_PLUGINS }
    }
}

impl Triggers {
    /// Makes the triggers of a module ready to run. Tables that it does not have are left out.
    pub(crate) fn read(
        program: &mut Program,
        open: &mut dyn FnMut(&str) -> Result<Option<Table>, Problem>,
    ) -> Result<Self, Problem> {
        let mut found = Self::default();
        for file in ["simple_triggers.txt", "triggers.txt"] {
            if let Some(table) = open(file)? {
                found.add_rows(program, Place::Map, file, table.rows("triggers"));
            }
        }
        for (file, list, place) in [
            ("mission_templates.txt", "templates", Place::Mission as fn(u32) -> Place),
            ("presentations.txt", "presentations", Place::Presentation),
            ("item_kinds1.txt", "items", Place::Item),
            ("scene_props.txt", "props", Place::Prop),
            ("map_icons.txt", "icons", Place::Icon),
        ] {
            let Some(table) = open(file)? else { continue };
            for (number, row) in table.rows(list).iter().enumerate() {
                let name = row.text("id").map(|id| id.show().into_owned()).unwrap_or_default();
                found.add_rows(program, place(number as u32), &name, row.rows("triggers"));
            }
        }
        Ok(found)
    }

    fn add_rows(&mut self, program: &mut Program, place: Place, name: &str, rows: &[Row]) {
        let triggers = self.places.entry(place).or_default();
        for (at, row) in rows.iter().enumerate() {
            let mut body = |field: &str, name: String| match row.block(field) {
                Some(block) if !block.is_empty() => Body::Part(program.add(&name, block)),
                _ => Body::Nothing,
            };
            let condition = body("if", format!("{name}, condition of trigger {at}"));
            let consequence = body("do", format!("{name}, trigger {at}"));
            // Some tables have only one time.
            let time = |field: &str| row.real(field);
            let check = time("check").or(time("interval")).unwrap_or(0.0);
            let (delay, rearm) = (time("delay").unwrap_or(0.0), time("rearm").unwrap_or(0.0));
            let id = triggers.len() as u32;
            triggers.push(Trigger {
                id,
                spent: false,
                check,
                delay,
                rearm,
                condition,
                consequence,
            });
        }
    }

    pub(crate) fn add(
        &mut self,
        place: Place,
        [check, delay, rearm]: [f64; 3],
        condition: Body,
        consequence: Body,
    ) -> u32 {
        let id = self.next;
        self.next += 1;
        let trigger = Trigger { id, spent: false, check, delay, rearm, condition, consequence };
        self.places.entry(place).or_default().push(trigger);
        id
    }

    pub(crate) fn remove(&mut self, id: u32) -> bool {
        self.places.values_mut().any(|triggers| {
            let at = triggers.iter().position(|trigger| trigger.id == id);
            at.map(|at| triggers.remove(at)).is_some()
        })
    }
}

impl Machine {
    /// Whether something has triggers for this kind of event. To ask costs less than to run none.
    pub fn listens(&self, place: Place, kind: i64) -> bool {
        let triggers = self.triggers.places.get(&place);
        triggers.is_some_and(|triggers| triggers.iter().any(|t| t.check == kind as f64))
    }

    /// Says that something has happened, with everything that belongs to it.
    pub fn happen(&mut self, place: Place, happened: &Happened) -> Option<i64> {
        for (register, value) in &happened.registers {
            if let Some(place) = self.state.registers.get_mut(*register) {
                *place = *value;
            }
        }
        for (register, position) in &happened.positions {
            if let Some(place) = self.state.positions.get_mut(*register) {
                *place = *position;
            }
        }
        self.about(place, happened.kind, &happened.values, happened.thing)
    }

    /// The prop that the triggers which run now have to do with.
    pub(crate) fn happening_thing(&self) -> Option<ThingId> {
        self.happening.thing
    }

    /// Says that something has happened. Gives what a trigger has set as the result, such as another damage.
    pub fn event(&mut self, place: Place, kind: i64, values: &[i64]) -> Option<i64> {
        self.about(place, kind, values, None)
    }

    fn about(
        &mut self,
        place: Place,
        kind: i64,
        values: &[i64],
        thing: Option<ThingId>,
    ) -> Option<i64> {
        let triggers = self.triggers.places.get(&place)?;
        // One of them may add or take away others.
        let found: Vec<_> = (triggers.iter())
            .filter(|t| t.check == kind as f64 && self.is_ready(place, t))
            .cloned()
            .collect();
        if found.is_empty() {
            return None;
        }
        let values = values.to_vec();
        let happening =
            Happening { kind, values, place: Some(place), thing, ..Happening::default() };
        self.during(happening, |machine| {
            for trigger in found {
                machine.pull(place, &trigger);
            }
        })
    }

    /// Lets time pass for the triggers of a place: hours on the map, and seconds elsewhere. Those that are due
    /// run in the order of their table, each of them once at most.
    pub fn pass(&mut self, place: Place, time: f64) {
        let Some(triggers) = self.triggers.places.get(&place) else { return };
        // Events have nothing to do with time, unless one of them is still to have its consequence.
        let timed =
            |t: &&Trigger| t.check >= 0.0 || self.state.watches.contains_key(&(place, t.id));
        let found: Vec<_> = triggers.iter().filter(timed).cloned().collect();
        self.during(Happening { place: Some(place), ..Happening::default() }, |machine| {
            for trigger in found {
                machine.pass_for(place, &trigger, time);
            }
        });
    }

    fn pass_for(&mut self, place: Place, trigger: &Trigger, time: f64) {
        let key = (place, trigger.id);
        if trigger.spent || self.state.spent.contains(&key) {
            return;
        }
        let mut watch = self.state.watches.get(&key).copied();
        let watch = watch.get_or_insert(Watch { left: trigger.check, follows: None });
        if let Some(left) = &mut watch.follows {
            *left -= time;
            if *left > 0.0 {
                self.state.watches.insert(key, *watch);
            } else {
                self.follow(place, trigger);
            }
            return;
        }
        watch.left -= time;
        if watch.left > 0.0 {
            self.state.watches.insert(key, *watch);
        } else if trigger.check < 0.0 {
            // An event that is ready again.
            self.state.watches.remove(&key);
        } else {
            self.state.watches.insert(key, Watch { left: trigger.check, follows: None });
            self.pull(place, trigger);
        }
    }

    fn is_ready(&self, place: Place, trigger: &Trigger) -> bool {
        let key = (place, trigger.id);
        !(trigger.spent || self.state.spent.contains(&key) || self.state.watches.contains_key(&key))
    }

    /// Looks at the condition of a trigger, and does what follows from it now or later.
    fn pull(&mut self, place: Place, trigger: &Trigger) {
        if !self.act(&trigger.condition) {
            return;
        }
        if trigger.delay > 0.0 {
            let watch = Watch { left: 0.0, follows: Some(trigger.delay) };
            self.state.watches.insert((place, trigger.id), watch);
        } else {
            self.follow(place, trigger);
        }
    }

    fn follow(&mut self, place: Place, trigger: &Trigger) {
        let key = (place, trigger.id);
        self.state.watches.remove(&key);
        // It is spent before it runs, since it may be asked for again meanwhile.
        if trigger.rearm >= ONCE {
            self.spend_trigger(place, trigger.id);
        } else if trigger.rearm > 0.0 || trigger.check >= 0.0 {
            let left = trigger.rearm.max(0.0) + trigger.check.max(0.0);
            self.state.watches.insert(key, Watch { left, follows: None });
        }
        self.act(&trigger.consequence);
    }

    /// Does something while this is what has happened. Something may happen while another trigger runs.
    fn during(&mut self, happening: Happening, what: impl FnOnce(&mut Self)) -> Option<i64> {
        let outside = std::mem::replace(&mut self.happening, happening);
        let result = self.result.take();
        what(self);
        self.happening = outside;
        std::mem::replace(&mut self.result, result)
    }

    fn spend_trigger(&mut self, place: Place, id: u32) {
        if id < OF_PLUGINS {
            self.state.spent.insert((place, id));
        }
        let mut triggers = self.triggers.places.get_mut(&place).into_iter().flatten();
        triggers
            .find(|trigger| trigger.id == id)
            .into_iter()
            .for_each(|t| t.spent = id >= OF_PLUGINS);
    }

    /// A battle or a presentation begins anew, so triggers that run only once can do so again.
    pub fn rearm(&mut self, place: Place) {
        self.state.spent.retain(|(of, _)| *of != place);
        self.state.watches.retain(|(of, _), _| *of != place);
        let triggers = self.triggers.places.get_mut(&place).into_iter().flatten();
        triggers.for_each(|trigger| trigger.spent = false);
    }

    fn act(&mut self, body: &Body) -> bool {
        match body {
            Body::Nothing => true,
            Body::Part(part) => self.run(*part, &[]),
            Body::Hook(hook) => {
                let values = self.happening.values.clone();
                hook(self, &values)
            }
        }
    }
}

/// The value with this number, counted from 1, of what has happened. It leaves the variable alone if there is
/// none.
fn value(m: &mut Machine, v: Given, number: i64) -> bool {
    let at = usize::try_from(number).unwrap_or(0).wrapping_sub(1);
    if let Some(value) = m.happening.values.get(at).copied() {
        m.put(v, 0, value);
    }
    true
}

/// Values that a trigger or a script can have.
const MOST_VALUES: i64 = 16;

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // In a script that no trigger has called, its own values are meant.
    ("store_trigger_param", |m, v| {
        let number = m.get(v, 1);
        if !(1..=MOST_VALUES).contains(&number) {
            m.wrong(say!("there is no parameter {number}", "没有第 {number} 个参数"));
            return true;
        }
        if m.happening.kind == 0
            && let Some(own) = m.parameter(number)
        {
            m.put(v, 0, own);
            return true;
        }
        value(m, v, number)
    }),
    ("store_trigger_param_1", |m, v| value(m, v, 1)),
    ("store_trigger_param_2", |m, v| value(m, v, 2)),
    ("store_trigger_param_3", |m, v| value(m, v, 3)),
    ("store_current_trigger", |m, v| {
        m.put(v, 0, m.happening.kind);
        true
    }),
    ("set_trigger_result", |m, v| {
        m.result = Some(m.get(v, 0));
        true
    }),
];
