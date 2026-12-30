//! Triggers: what a module wants done when something happens.
//!
//! Whoever knows that something has happened says so with [`Machine::event`]: what it belongs to, what kind it
//! is by the numbers of `header_triggers.py`, and up to four values. The triggers for it run in the order
//! of their table.

use crate::{
    hooks::TriggerHook,
    machine::{Does, Given, Machine},
    program::{Part, Program},
};
use openwarband_module::{Problem, Row, Table};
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
    rearm: f64,
    condition: Body,
    consequence: Body,
}

/// What has happened, for the operations that ask.
#[derive(Clone, Debug, Default)]
pub(crate) struct Happening {
    kind: i64,
    values: Vec<i64>,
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
            let rearm = time("rearm").unwrap_or(0.0);
            let id = triggers.len() as u32;
            triggers.push(Trigger { id, spent: false, check, rearm, condition, consequence });
        }
    }

    pub(crate) fn add(
        &mut self,
        place: Place,
        check: f64,
        rearm: f64,
        condition: Body,
        consequence: Body,
    ) -> u32 {
        let id = self.next;
        self.next += 1;
        let trigger = Trigger { id, spent: false, check, rearm, condition, consequence };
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

    /// Says that something has happened. Gives what a trigger has set as the result, such as another damage.
    pub fn event(&mut self, place: Place, kind: i64, values: &[i64]) -> Option<i64> {
        let triggers = self.triggers.places.get(&place)?;
        // One of them may add or take away others.
        let found: Vec<_> = (triggers.iter())
            .filter(|t| t.check == kind as f64 && !t.spent)
            .filter(|t| !self.state.spent.contains(&(place, t.id)))
            .cloned()
            .collect();
        if found.is_empty() {
            return None;
        }
        // Something may happen while another trigger runs.
        let happening = Happening { kind, values: values.to_vec() };
        let outside = std::mem::replace(&mut self.happening, happening);
        let result = self.result.take();
        for trigger in found {
            if self.act(&trigger.condition) {
                self.act(&trigger.consequence);
                if trigger.rearm >= ONCE {
                    self.spend_trigger(place, trigger.id);
                }
            }
        }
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

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("store_trigger_param", |m, v| value(m, v, m.get(v, 1))),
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
