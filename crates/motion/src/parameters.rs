//! How people walk and behave towards each other, as far as it can be changed while the game runs.

use crate::World;
use openwarband_table::{Origin, Parameter, Parameters, say};

/// Those of this part of the engine. [`World::follow`] takes over what they are.
pub static PARAMETERS: [Parameter; 13] = [
    Parameter::number("walk.gains", 7.33, [0.1, 1000.0], Origin::Program, || {
        say!(
            "How quickly somebody gets faster, in metres a second for each second. That is for an agility of 5 and nothing to carry. A graph that says `change` for its speed has its own.",
            "加速有多快：每秒快多少米每秒。这是敏捷 5、身上没有东西的人。动画图给速度写了 `change` 时按图里的。"
        )
    }),
    Parameter::number("walk.loses", 7.33, [0.1, 1000.0], Origin::Program, || {
        say!("How quickly he gets slower, in the same way.", "减速有多快，写法同上。")
    }),
    Parameter::number("walk.first", 0.833, [0.1, 1.0], Origin::Program, || {
        say!(
            "The share of his speed that he has for the first two seconds on his way. It takes another second to all of it. With 1 he has it from the start.",
            "上路头两秒只有多少速度，1 是全部。之后再用一秒加到全部。写 1 就是一开始便用全部速度。"
        )
    }),
    Parameter::number("walk.climbs", 0.7, [0.1, 1.0], Origin::Program, || {
        say!(
            "The share of his speed that he has on his way up steps, and for a while after that. On a slope he loses 0.8 of it for each metre that he gets higher on a metre of the slope. With 1 neither makes a difference.",
            "上台阶时以及之后的一会儿，还有多少速度。在斜坡上，沿坡面每走一米升高多少米，就慢掉 0.8 倍那么多。写 1 时两样都不影响。"
        )
    }),
    Parameter::number("walk.turns", 4.8, [0.0, 1000.0], Origin::Program, || {
        say!(
            "How fast he turns at most, in radians a second. A graph that says `turns` has its own.",
            "转身最快每秒多少弧度。动画图写了 `turns` 时按图里的。"
        )
    }),
    Parameter::number("walk.turn_gains", 0.0, [0.0, 1000.0], Origin::Engine, || {
        say!(
            "How quickly his turning gets faster and slower, in radians a second for each second. With 0 it does at once.",
            "转身加快和放慢有多快：每秒变多少弧度每秒。写 0 就是立刻变。"
        )
    }),
    Parameter::switch("walk.brakes", false, Origin::Engine, || {
        say!(
            "He slows down before a wall. Without it, he goes on until it stops him.",
            "快到墙时先慢下来。不开时一直走到被墙挡住。"
        )
    }),
    Parameter::number("walk.ahead", 0.3, [0.0, 10.0], Origin::Program, || {
        say!(
            "How many metres from his middle a wall stops him that he walks into, for somebody who is 1.8 m high. Taller people have more, as with the next three.",
            "迎面的墙在离身体中间多少米处把他挡住，按身高 1.8 米算。人更高时按比例变大，下面三个也是。"
        )
    }),
    Parameter::number("walk.side", 0.3, [0.01, 10.0], Origin::Program, || {
        say!(
            "How many metres of room he needs to each side of his middle.",
            "身体中间往两边各要多少米的空。"
        )
    }),
    // The original has no number for this one and for the steepest slope: both follow from the shape of the body, and are what
    // people of a mission get up in this engine. Its line begins 0.75 metres above the ground and is 0.3 metres from every surface.
    Parameter::number("walk.step", 0.52, [0.0, 10.0], Origin::Engine, || {
        say!("How many metres a step may rise.", "一级台阶最高多少米能上去。")
    }),
    Parameter::number("walk.head", 1.75, [0.1, 10.0], Origin::Program, || {
        say!(
            "How many metres above the ground there has to be room for him.",
            "头顶离地多少米以内不能有东西挡着。"
        )
    }),
    Parameter::number("walk.steepest", 66.4, [0.0, 89.0], Origin::Engine, || {
        say!("How many degrees steep a slope may be that he gets up.", "能上多少度的坡。")
    }),
    Parameter::switch("blow.bends", false, Origin::Engine, || {
        say!(
            "The trunk of somebody who is pushed gives way at once, before the movement that answers it gets going.",
            "挨推的人躯干立刻顺着力弯一下，不等应对的动作开始。"
        )
    }),
];

/// What they are at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rules {
    pub walk: Gait,
    pub bends: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gait {
    pub gains: f32,
    pub loses: f32,
    pub first: f32,
    pub climbs: f32,
    pub turns: f32,
    pub turn_gains: f32,
    pub brakes: bool,
    /// Metres for somebody who is 1.8 m high.
    pub ahead: f32,
    pub side: f32,
    pub step: f32,
    pub head: f32,
    /// How much of the way out of a surface lies along the ground, if it is as steep as can be walked.
    pub steepest: f32,
}

impl Rules {
    fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        let walk = Gait {
            gains: number("walk.gains"),
            loses: number("walk.loses"),
            first: number("walk.first"),
            climbs: number("walk.climbs"),
            turns: number("walk.turns"),
            turn_gains: number("walk.turn_gains"),
            brakes: parameters.is_on("walk.brakes"),
            ahead: number("walk.ahead"),
            side: number("walk.side"),
            step: number("walk.step"),
            head: number("walk.head"),
            steepest: number("walk.steepest").to_radians().sin(),
        };
        Self { walk, bends: parameters.is_on("blow.bends") }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::of(&Parameters::of(&PARAMETERS))
    }
}

impl World {
    /// Behaves as these say from the next step on.
    ///
    /// # Panics
    ///
    /// If [`PARAMETERS`] are not among them.
    pub fn follow(&mut self, parameters: &Parameters) {
        self.rules = Rules::of(parameters);
    }
}
