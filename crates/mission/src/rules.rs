//! What the engine decides in a mission as the original does, and what somebody else may decide in its place:
//! a script of the module, or a function of a plugin.
//!
//! A mission does not run scripts while it goes on. It writes down what is to be decided, together with the
//! usual answer, and [`Mission::answer`] takes in what has come of it before the next step.

use crate::{Blow, Hurts, Mission, TEAMS, Way, agents::AgentId, mission::DIVISIONS, soaked};
use openwarband_table::{Words, say};

/// The rules, in the order of [`RULES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    Speed,
    Damage,
    Shot,
    Charge,
    Target,
    Strike,
    Parry,
    Rows,
    Flee,
}

/// What a rule takes or gives.
pub struct Value {
    pub name: &'static str,
    /// Whether it may have digits behind the point.
    pub real: bool,
    pub says: fn() -> Words,
}

/// A rule as whoever wants to replace it reads it.
pub struct About {
    pub rule: Rule,
    pub name: &'static str,
    pub says: fn() -> Words,
    pub takes: &'static [Value],
    /// What it gives. The usual answer comes behind what it takes, in the same order.
    pub gives: &'static [Value],
}

const fn whole(name: &'static str, says: fn() -> Words) -> Value {
    Value { name, real: false, says }
}

const fn real(name: &'static str, says: fn() -> Words) -> Value {
    Value { name, real: true, says }
}

const AGENT: Value = whole("agent", || say!("the number of the agent", "agent 的编号"));
const POINTS: Value = real("points", || say!("points of damage before armor", "扣护甲以前的伤害"));
const HURTS: Value =
    whole("hurts", || say!("0 for cut, 1 for pierce, 2 for blunt", "0 是砍，1 是刺，2 是钝"));
const BY: Value = whole("by", || say!("who does it", "谁打的"));
const TO: Value = whole("to", || say!("whom it hits", "打中谁"));
const WEAPON: Value =
    whole("weapon", || say!("the item in the hand, or -1", "手里的物品，没有是 -1"));
const WAY: Value = whole("way", || {
    say!(
        "0 for a thrust, 1 from the right, 2 from the left, 3 from above",
        "0 是刺，1 从右，2 从左，3 从上"
    )
});

pub static RULES: [About; 9] = [
    About {
        rule: Rule::Speed,
        name: "speed",
        says: || say!("How fast somebody can go now.", "一个人现在能走多快。"),
        takes: &[AGENT],
        gives: &[real("speed", || say!("metres a second", "每秒多少米"))],
    },
    About {
        rule: Rule::Damage,
        name: "damage",
        says: || say!("What a strike does.", "一下近战的伤害。"),
        takes: &[BY, TO, WEAPON, WAY],
        gives: &[POINTS, HURTS],
    },
    About {
        rule: Rule::Shot,
        name: "shot",
        says: || {
            say!("What an arrow, a bolt or something thrown does.", "箭、弩矢和投掷物的伤害。")
        },
        takes: &[
            BY,
            TO,
            WEAPON,
            whole("missile", || say!("the item that has flown", "飞过来的物品")),
        ],
        gives: &[POINTS, HURTS],
    },
    About {
        rule: Rule::Charge,
        name: "charge",
        says: || say!("What a horse does to whom it runs into.", "马撞人的伤害。"),
        takes: &[
            whole("by", || say!("who rides it", "谁骑着")),
            TO,
            whole("horse", || say!("the agent that is the horse", "马的 agent 编号")),
        ],
        gives: &[POINTS],
    },
    About {
        rule: Rule::Target,
        name: "target",
        says: || say!("Whom somebody goes for.", "一个人去打谁。"),
        takes: &[AGENT],
        gives: &[whole("target", || {
            say!("an agent, or -1 for nobody", "agent 编号，-1 是谁也不打")
        })],
    },
    About {
        rule: Rule::Strike,
        name: "strike",
        says: || {
            say!(
                "Whether somebody begins a strike or draws his bow now, and which way.",
                "一个人现在要不要出手或拉弓，从哪边。"
            )
        },
        takes: &[AGENT, whole("target", || say!("whom he goes for", "他要打的人"))],
        gives: &[whole("way", || {
            say!("as for `damage`, or -1 for not now", "和 `damage` 里一样，-1 是先不出手")
        })],
    },
    About {
        rule: Rule::Parry,
        name: "parry",
        says: || {
            say!("How somebody meets a strike that comes at him.", "有人朝他出手时，他怎样挡。")
        },
        takes: &[AGENT, BY, WAY],
        gives: &[whole("way", || {
            say!("the way that he parries, or -1 for not at all", "往哪边挡，-1 是不挡")
        })],
    },
    About {
        rule: Rule::Rows,
        name: "rows",
        says: || say!("How a division stands.", "一个分队怎样排。"),
        takes: &[
            whole("team", || say!("the number of the team", "队伍的编号")),
            whole("division", || say!("the number of the division", "分队的编号")),
            whole("count", || say!("how many they are", "一共多少人")),
        ],
        gives: &[
            whole("abreast", || say!("how many stand side by side", "一排站几个")),
            real("apart", || say!("metres from one to the next", "相邻两人隔多少米")),
        ],
    },
    About {
        rule: Rule::Flee,
        name: "flee",
        says: || say!("Whether somebody runs away.", "一个人逃不逃。"),
        takes: &[AGENT],
        gives: &[whole("flees", || say!("1 if he does", "逃是 1"))],
    },
];

impl Rule {
    pub fn about(self) -> &'static About {
        &RULES[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        RULES.iter().find(|about| about.name == name).map(|about| about.rule)
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// Something to be decided. The last of `values` are the usual answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub rule: Rule,
    pub values: Vec<f64>,
}

/// What others have decided about somebody, until they are asked again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Told {
    pub speed: Option<f32>,
    pub target: Option<Option<AgentId>>,
    pub strike: Option<Option<Way>>,
}

/// The rules that somebody else decides, and what is to be asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Asks {
    others: u16,
    questions: Vec<Question>,
    /// Nobody is asked anything for now.
    pub quiet: bool,
    /// How many of a division stand side by side, and how far from each other.
    pub rows: [[Option<(usize, f32)>; DIVISIONS]; TEAMS],
}

impl Asks {
    pub fn has(&self, rule: Rule) -> bool {
        self.others & rule.bit() != 0 && !self.quiet
    }

    /// Forgets what nobody has taken.
    pub fn forget(&mut self) {
        self.questions.clear();
    }

    /// Writes down what is to be decided, if anybody else does that. The answer is whether somebody does.
    pub fn ask(&mut self, rule: Rule, values: impl FnOnce() -> Vec<f64>) -> bool {
        let asks = self.has(rule);
        if asks {
            self.questions.push(Question { rule, values: values() });
        }
        asks
    }
}

/// The number of an agent as others know it.
pub(crate) fn number(agent: Option<AgentId>) -> f64 {
    agent.map_or(-1.0, |agent| agent as f64)
}

pub(crate) fn way(way: Option<Way>) -> f64 {
    way.map_or(-1.0, |way| f64::from(way as u8))
}

impl Mission {
    /// Says which rules somebody else decides from here on. The others are as usual again.
    pub fn leave_to_others(&mut self, rules: impl IntoIterator<Item = Rule>) {
        let others = rules.into_iter().fold(0, |all, rule| all | rule.bit());
        if others == self.asks.others {
            return;
        }
        self.asks = Asks { others, ..Asks::default() };
        self.agents.told.fill(Told::default());
    }

    /// Lets a blow do something else, before armor, and hurt in another way if there is one.
    pub fn weigh(&self, blow: &mut Blow, points: f64, hurts: Option<f64>) {
        if points.is_finite() {
            blow.raw = points.clamp(0.0, 1e6) as f32;
        }
        blow.hurts = hurts.map_or(blow.hurts, |hurts| Hurts::of(hurts as i64));
        if !blow.blocked {
            let armor = self.armor(blow.to, blow.bone);
            blow.damage = soaked(&self.fighting, blow.raw, blow.hurts, armor);
        }
    }

    pub fn take_questions(&mut self) -> Vec<Question> {
        std::mem::take(&mut self.asks.questions)
    }

    /// Takes in what has been decided, as many numbers as the rule gives. What makes no sense is as usual.
    pub fn answer(&mut self, question: &Question, answer: &[f64]) {
        let about = question.rule.about();
        let usual = &question.values[question.values.len().saturating_sub(about.gives.len())..];
        let good = answer.len() == usual.len() && answer.iter().all(|value| value.is_finite());
        let answer = if good { answer } else { usual };
        let given = |at: usize| question.values.get(at).copied().unwrap_or(-1.0) as i64;
        let first = answer.first().copied().unwrap_or(0.0);
        let find = |number: f64| self.agents.find(number as i64);
        match question.rule {
            // These are asked for one blow at a time.
            Rule::Damage | Rule::Shot | Rule::Charge => (),
            Rule::Rows => {
                let place = usize::try_from(given(0)).ok().zip(usize::try_from(given(1)).ok());
                let Some((team, division)) = place else { return };
                let row = self.asks.rows.get_mut(team).and_then(|team| team.get_mut(division));
                let apart = answer.get(1).map_or(1.0, |apart| *apart as f32).clamp(0.1, 100.0);
                row.into_iter().for_each(|row| *row = Some((first.max(1.0) as usize, apart)));
            }
            rule => {
                let Some(agent) = find(given(0) as f64) else { return };
                let other = find(first);
                let told = &mut self.agents.told[agent];
                match rule {
                    Rule::Speed => told.speed = Some(first.clamp(0.0, 1000.0) as f32),
                    Rule::Target if told.target != Some(other) => {
                        told.target = Some(other);
                        self.agents.minds[agent].rethinks = true;
                    }
                    Rule::Strike => told.strike = Some(Way::of(first as i64)),
                    Rule::Parry => {
                        let parries = Way::of(first as i64);
                        self.agents.thoughts[agent].parries = parries;
                    }
                    Rule::Flee => {
                        let mind = &mut self.agents.minds[agent];
                        let flees = first != 0.0;
                        mind.rethinks |= mind.flees != flees;
                        mind.flees = flees;
                    }
                    _ => (),
                }
            }
        }
    }
}
