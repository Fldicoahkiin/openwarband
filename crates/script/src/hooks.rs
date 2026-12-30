//! Lets plugins take part in operations, scripts and triggers of a module.
//!
//! Several plugins may hook the same thing. They are asked in the order in which they were added, and the
//! first one that says no decides. What nobody hooks takes no longer for it.

use crate::{
    decide::RuleHook,
    machine::Machine,
    operation,
    program::Part,
    triggers::{Body, Place},
};
use openwarband_mission::Rule;
use std::{collections::HashMap, rc::Rc};

/// What a plugin says about an operation that is about to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operate {
    /// Whether it is carried out at all.
    pub run: bool,
    /// Whether it holds, whatever it says itself.
    pub holds: Option<bool>,
    /// What is stored in its first value.
    pub value: Option<i64>,
}

impl Operate {
    /// As if nobody had been there.
    pub const RUN: Self = Self { run: true, holds: None, value: None };
}

/// What a plugin says about a script that is about to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enter {
    Run,
    /// With these parameters instead.
    With(Vec<i64>),
    /// Not at all. The call has failed or not.
    Skip {
        failed: bool,
    },
}

/// The values of the operation, as numbers.
pub type OperationHook = Rc<dyn Fn(&mut Machine, &[i64]) -> Operate>;
/// The parameters of the script.
pub type ScriptHook = Rc<dyn Fn(&mut Machine, &[i64]) -> Enter>;
/// The values of what has happened. A condition says whether it holds.
pub type TriggerHook = Rc<dyn Fn(&mut Machine, &[i64]) -> bool>;

/// Names a hook, so that it can be taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HookId(u32);

struct Hooked<F> {
    id: HookId,
    /// Who has added it.
    owner: String,
    hook: F,
}

/// Tells the loadings of plugins apart: the same plugin has another one after each change.
pub type Loading = u32;

struct HookedRule {
    by: Loading,
    owner: String,
    rule: Rule,
    hook: RuleHook,
}

#[derive(Default)]
pub(crate) struct Hooks {
    /// By the place of the operation in the list of all.
    operations: HashMap<usize, Vec<HookedOperation>>,
    scripts: HashMap<Part, Vec<HookedScript>>,
    rules: Vec<HookedRule>,
    next: u32,
}

type HookedOperation = Hooked<OperationHook>;
type HookedScript = Hooked<ScriptHook>;

impl Hooks {
    /// Whether somebody has hooked any script at all.
    pub(crate) fn any_script(&self) -> bool {
        !self.scripts.is_empty()
    }

    pub(crate) fn has_script(&self, script: Part) -> bool {
        self.scripts.contains_key(&script)
    }

    /// What the same loading of a plugin had for this rule goes away, and nothing takes its place without `hook`.
    pub(crate) fn set_rule(
        &mut self,
        by: Loading,
        owner: &str,
        rule: Rule,
        hook: Option<RuleHook>,
    ) {
        let known = self.rules.iter().position(|own| (own.by, own.rule) == (by, rule));
        let hooked = hook.map(|hook| HookedRule { by, owner: owner.to_owned(), rule, hook });
        match (known, hooked) {
            (Some(known), Some(hooked)) => self.rules[known] = hooked,
            (Some(known), None) => _ = self.rules.remove(known),
            (None, hooked) => self.rules.extend(hooked),
        }
    }

    pub(crate) fn drop_rules(&mut self, by: Loading) {
        self.rules.retain(|own| own.by != by);
    }

    /// Who decides a rule, in the order in which they came.
    pub(crate) fn rule(&self, rule: Rule) -> impl DoubleEndedIterator<Item = (&str, &RuleHook)> {
        let own = self.rules.iter().filter(move |own| own.rule == rule);
        own.map(|hooked| (&*hooked.owner, &hooked.hook))
    }

    fn id(&mut self) -> HookId {
        self.next += 1;
        HookId(self.next)
    }
}

impl Machine {
    /// Has a plugin asked before each time that an operation runs. Nothing if there is no such operation, or
    /// if it only has to do with the order of others.
    pub fn hook_operation(
        &mut self,
        owner: &str,
        code: u32,
        hook: OperationHook,
    ) -> Option<HookId> {
        let place = operation::place(code).filter(|_| !crate::program::is_order(code))?;
        let id = self.hooks.id();
        let hooked = Hooked { id, owner: owner.to_owned(), hook };
        self.hooks.operations.entry(place).or_default().push(hooked);
        self.watch(place, true);
        Some(id)
    }

    /// Has a plugin asked before each time that a script runs.
    pub fn hook_script(&mut self, owner: &str, script: Part, hook: ScriptHook) -> HookId {
        let id = self.hooks.id();
        let hooked = Hooked { id, owner: owner.to_owned(), hook };
        self.hooks.scripts.entry(script).or_default().push(hooked);
        id
    }

    /// False if it was not there any more.
    pub fn unhook(&mut self, id: HookId) -> bool {
        let mut found = false;
        self.hooks.scripts.retain(|_, hooks| {
            let before = hooks.len();
            hooks.retain(|hook| hook.id != id);
            found |= hooks.len() < before;
            !hooks.is_empty()
        });
        let mut free = vec![];
        self.hooks.operations.retain(|place, hooks| {
            let before = hooks.len();
            hooks.retain(|hook| hook.id != id);
            found |= hooks.len() < before;
            if hooks.is_empty() {
                free.push(*place);
            }
            !hooks.is_empty()
        });
        free.into_iter().for_each(|place| self.watch(place, false));
        found
    }

    /// Who has hooked an operation, in the order in which they are asked.
    pub fn who_hooks_operation(&self, code: u32) -> Vec<&str> {
        let hooks = operation::place(code).and_then(|place| self.hooks.operations.get(&place));
        hooks.into_iter().flatten().map(|hook| &*hook.owner).collect()
    }

    pub fn who_hooks_script(&self, script: Part) -> Vec<&str> {
        let hooks = self.hooks.scripts.get(&script);
        hooks.into_iter().flatten().map(|hook| &*hook.owner).collect()
    }

    /// Adds a trigger behind the others of a place. The times are those of the tables of a
    /// module: until it is looked at, until something follows, and until it is looked at again.
    pub fn add_trigger(
        &mut self,
        place: Place,
        times: [f64; 3],
        condition: TriggerHook,
        consequence: Option<TriggerHook>,
    ) -> u32 {
        let consequence = consequence.map_or(Body::Nothing, Body::Hook);
        self.triggers.add(place, times, Body::Hook(condition), consequence)
    }

    pub fn remove_trigger(&mut self, id: u32) -> bool {
        self.triggers.remove(id)
    }

    /// Asks everybody who has hooked an operation.
    pub(crate) fn ask_operation(&mut self, place: usize, values: &[i64]) -> Operate {
        let hooks = self.hooks.operations.get(&place);
        let hooks: Vec<_> = hooks.into_iter().flatten().map(|hook| hook.hook.clone()).collect();
        let mut answer = Operate::RUN;
        for hook in hooks {
            let next = hook(self, values);
            answer = Operate {
                run: next.run,
                holds: next.holds.or(answer.holds),
                value: next.value.or(answer.value),
            };
            if !next.run {
                break;
            }
        }
        answer
    }

    /// Asks everybody who has hooked a script. Whoever changes the parameters changes them for the next one.
    pub(crate) fn ask_script(&mut self, script: Part, parameters: &[i64]) -> Enter {
        let hooks = self.hooks.scripts.get(&script);
        let hooks: Vec<_> = hooks.into_iter().flatten().map(|hook| hook.hook.clone()).collect();
        let mut present: Option<Vec<i64>> = None;
        for hook in hooks {
            match hook(self, present.as_deref().unwrap_or(parameters)) {
                Enter::Run => {}
                Enter::With(parameters) => present = Some(parameters),
                skip @ Enter::Skip { .. } => return skip,
            }
        }
        present.map_or(Enter::Run, Enter::With)
    }
}
