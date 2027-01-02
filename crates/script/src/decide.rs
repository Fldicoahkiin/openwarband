//! Who decides what in a mission: the engine as usual, a script of the module, or a function of a plugin.
//!
//! A module takes a rule over with a script that is called `cf_rule_` and the name of the rule. It gets what
//! the rule takes and behind that the usual answer, and leaves its own answer in `reg0` and `reg1`. Numbers
//! that may have digits behind the point are in hundredths, both ways. If it fails, the answer is as usual.
//! Plugins are asked before that, and the one that came last first.

use crate::{
    hooks::Loading,
    machine::Machine,
    program::{Part, Program},
};
use openwarband_mission::{Blow, Item, RULES, Rule};
use openwarband_words::say;
use std::rc::Rc;

/// What a rule takes, as numbers, with the usual answer at the end. The answer has as many numbers as the rule
/// gives, or there is none.
pub type RuleHook = Rc<dyn Fn(&mut Machine, &[f64]) -> Option<Vec<f64>>>;

/// Scripts that decide, by the places of their rules.
pub(crate) type RuleScripts = [Option<Part>; RULES.len()];

/// Looks for the scripts that decide.
pub(crate) fn rule_scripts(program: &Program) -> RuleScripts {
    std::array::from_fn(|n| program.named(&format!("cf_rule_{}", RULES[n].name)))
}

/// Whoever is asked for a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decider {
    Engine,
    /// By its name, without `script_`.
    Script(String),
    Plugin(String),
}

impl Machine {
    /// The script of the module that decides a rule.
    fn rule_script(&self, rule: Rule) -> Option<Part> {
        self.rule_scripts[rule as usize]
    }

    /// Lets a plugin decide a rule from here on, before the module and the engine. Without `hook` it does not
    /// any more.
    pub fn hook_rule(&mut self, by: Loading, owner: &str, rule: Rule, hook: Option<RuleHook>) {
        self.hooks.set_rule(by, owner, rule, hook);
    }

    /// Gives back all rules that a loading of a plugin decides.
    pub fn unhook_rules(&mut self, by: Loading) {
        self.hooks.drop_rules(by);
    }

    /// Who is asked for a rule, the first one first. The engine always comes last.
    pub fn deciders(&self, rule: Rule) -> Vec<Decider> {
        let plugins = self.hooks.rule(rule).rev().map(|(owner, _)| Decider::Plugin(owner.into()));
        let script =
            self.rule_script(rule).map(|part| Decider::Script(self.program().name(part).into()));
        plugins.chain(script).chain([Decider::Engine]).collect()
    }

    fn is_decided(&self, rule: Rule) -> bool {
        self.rule_script(rule).is_some() || self.hooks.rule(rule).next().is_some()
    }

    /// Tells the mission which rules the engine does not decide.
    pub(crate) fn say_who_decides(&mut self) {
        let others: Vec<_> =
            RULES.iter().map(|about| about.rule).filter(|rule| self.is_decided(*rule)).collect();
        if let Some(mission) = &mut self.mission {
            mission.leave_to_others(others);
        }
    }

    /// Asks everybody who may decide a rule until one of them has an answer.
    fn ask_rule(&mut self, rule: Rule, values: &[f64]) -> Option<Vec<f64>> {
        let count = rule.about().gives.len();
        let hooks: Vec<RuleHook> =
            self.hooks.rule(rule).rev().map(|(_, hook)| hook.clone()).collect();
        let good = |answer: &Vec<f64>| answer.len() >= count;
        let given = hooks.iter().find_map(|hook| hook(self, values).filter(good));
        given.or_else(|| self.ask_rule_script(rule, values))
    }

    fn ask_rule_script(&mut self, rule: Rule, values: &[f64]) -> Option<Vec<f64>> {
        const HUNDRED: f64 = 100.0;
        let part = self.rule_script(rule)?;
        let about = rule.about();
        let reals = about.takes.iter().chain(about.gives).map(|value| value.real);
        let given: Vec<i64> = (values.iter().zip(reals))
            .map(|(value, real)| if real { value * HUNDRED } else { *value }.round() as i64)
            .collect();
        let before = self.state.registers.get(..about.gives.len())?.to_vec();
        let holds = self.run(part, &given);
        let answers = &mut self.state.registers[..before.len()];
        let said = answers.iter().zip(about.gives);
        let said =
            said.map(|(number, value)| *number as f64 / if value.real { HUNDRED } else { 1.0 });
        let said: Vec<f64> = said.collect();
        answers.copy_from_slice(&before);
        if self.stopped().is_some() {
            // It would be stopped each time.
            self.rule_scripts[rule as usize] = None;
            let name = about.name;
            self.complain(say!(
                "the script `cf_rule_{name}` was stopped, so the engine decides this from here on",
                "脚本 `cf_rule_{name}` 被中止，以后这一条由引擎决定"
            ));
            return None;
        }
        holds.then_some(said)
    }

    /// Gets the answers to what the mission wants to know.
    pub(crate) fn answer_questions(&mut self) {
        let questions = self.mission.as_mut().map(|mission| mission.take_questions());
        for question in questions.unwrap_or_default() {
            let answer = self.ask_rule(question.rule, &question.values);
            if let Some(mission) = &mut self.mission {
                mission.answer(&question, answer.as_deref().unwrap_or_default());
            }
        }
    }

    /// Lets others decide what a blow does.
    pub(crate) fn weigh(&mut self, blow: &mut Blow) {
        let rule = match (blow.missile, blow.horse) {
            (Some(_), _) => Rule::Shot,
            (_, Some(_)) => Rule::Charge,
            _ => Rule::Damage,
        };
        if !self.is_decided(rule) {
            return;
        }
        let kind = |item: Option<Item>| item.map_or(-1.0, |own| f64::from(own.kind));
        let (by, to) = (blow.by as f64, blow.to as f64);
        let (raw, hurts) = (f64::from(blow.raw), f64::from(blow.hurts as u8));
        let values = match rule {
            Rule::Shot => vec![by, to, kind(blow.weapon), kind(blow.missile), raw, hurts],
            Rule::Charge => vec![by, to, blow.horse.map_or(-1.0, |horse| horse as f64), raw],
            _ => vec![by, to, kind(blow.weapon), f64::from(blow.way as u8), raw, hurts],
        };
        let Some(answer) = self.ask_rule(rule, &values) else { return };
        if let Some(mission) = &mut self.mission {
            mission.weigh(blow, answer[0], answer.get(1).copied());
        }
    }
}
