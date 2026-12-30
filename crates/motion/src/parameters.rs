//! How people walk and behave towards each other, as far as it can be changed while the game runs.

use crate::World;
use openwarband_table::{Origin, Parameter, Parameters, say};

/// Those of this part of the engine. [`World::follow`] takes over what they are.
pub static PARAMETERS: [Parameter; 18] = [
    Parameter::switch("crowd.around", false, Origin::Measured, || {
        say!(
            "People go around each other and slow down before whoever is in the way. Without it, they walk straight on and press against each other.",
            "人会绕开别人，前面有人挡着就慢下来。不开时照直走，互相挤。"
        )
    }),
    Parameter::switch("crowd.knocks", false, Origin::Engine, || {
        say!(
            "Somebody who is thrown knocks over whoever stands in his way, is stopped by him, and lies on top of others. Without it, he touches only the scene and targets, and whoever he flies through is told a light push. It holds for those who are thrown from then on.",
            "被打飞的人会撞倒挡在路上的人，自己也被挡住，还会压在别人身上。不开时他只碰场景和 target，被他穿过的人只收到轻轻一推。对之后被打飞的人起作用。"
        )
    }),
    Parameter::number("crowd.width", 0.47, [0.0, 1.0], Origin::Measured, || {
        say!(
            "How wide somebody is for others, as a share of his height. Two who are closer than that press each other apart.",
            "一个人对别人来说有多宽，按身高算。两个人比这更近时互相挤开。"
        )
    }),
    Parameter::number("crowd.press", 4.0, [0.0, 20.0], Origin::Measured, || {
        say!(
            "How hard they press: metres a second for each metre that they are too close.",
            "挤得多用力：每近一米，每秒推开多少米。"
        )
    }),
    Parameter::number("crowd.soft", 0.12, [0.0, 2.0], Origin::Measured, || {
        say!(
            "How many metres somebody gets into another one before he comes no farther.",
            "一个人往另一个人身上挤，挤进多少米以后就再也挤不动。"
        )
    }),
    Parameter::number("walk.gains", 7.3, [0.1, 1000.0], Origin::Measured, || {
        say!(
            "How quickly somebody gets faster, in metres a second for each second. A graph that says `change` for its speed has its own.",
            "加速有多快：每秒快多少米每秒。动画图给速度写了 `change` 时按图里的。"
        )
    }),
    Parameter::number("walk.loses", 7.0, [0.1, 1000.0], Origin::Measured, || {
        say!("How quickly he gets slower, in the same way.", "减速有多快，写法同上。")
    }),
    Parameter::number("walk.first", 0.83, [0.1, 1.0], Origin::Measured, || {
        say!(
            "The share of his speed that he has for the first two seconds on his way. It takes another second to all of it. With 1 he has it from the start.",
            "上路头两秒只有多少速度，1 是全部。之后再用一秒加到全部。写 1 就是一开始便用全部速度。"
        )
    }),
    Parameter::number("walk.climbs", 0.7, [0.1, 1.0], Origin::Measured, || {
        say!(
            "The share of his speed that he has on the way up a step or a slope, and for a while after that. With 1 it makes no difference.",
            "上台阶和上坡时，以及之后的一会儿，还有多少速度。写 1 就是不受影响。"
        )
    }),
    Parameter::number("walk.turns", 4.5, [0.0, 1000.0], Origin::Measured, || {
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
    Parameter::number("walk.ahead", 0.355, [0.0, 10.0], Origin::Measured, || {
        say!(
            "How many metres from his middle a wall stops him that he walks into, for somebody who is 1.8 m high. Taller people have more, as with the next three.",
            "迎面的墙在离身体中间多少米处把他挡住，按身高 1.8 米算。人更高时按比例变大，下面三个也是。"
        )
    }),
    Parameter::number("walk.side", 0.3025, [0.01, 10.0], Origin::Measured, || {
        say!(
            "How many metres of room he needs to each side of his middle.",
            "身体中间往两边各要多少米的空。"
        )
    }),
    Parameter::number("walk.step", 0.565, [0.0, 10.0], Origin::Measured, || {
        say!("How many metres a step may rise.", "一级台阶最高多少米能上去。")
    }),
    Parameter::number("walk.head", 1.635, [0.1, 10.0], Origin::Measured, || {
        say!(
            "How many metres above the ground there has to be room for him.",
            "头顶离地多少米以内不能有东西挡着。"
        )
    }),
    Parameter::number("walk.steepest", 62.5, [0.0, 89.0], Origin::Measured, || {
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
    pub around: bool,
    pub knocks: bool,
    pub width: f32,
    pub press: f32,
    pub soft: f32,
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
        Self {
            around: parameters.is_on("crowd.around"),
            knocks: parameters.is_on("crowd.knocks"),
            width: number("crowd.width"),
            press: number("crowd.press"),
            soft: number("crowd.soft"),
            walk,
            bends: parameters.is_on("blow.bends"),
        }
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
