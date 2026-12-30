//! How people behave towards each other, as far as it can be changed while the game runs.

use crate::World;
use openwarband_table::{Origin, Parameter, Parameters, say};

/// Those of this part of the engine. [`World::follow`] takes over what they are.
pub static PARAMETERS: [Parameter; 5] = [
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
];

/// What they are at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Crowding {
    pub around: bool,
    pub knocks: bool,
    pub width: f32,
    pub press: f32,
    pub soft: f32,
}

impl Crowding {
    fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            around: parameters.is_on("crowd.around"),
            knocks: parameters.is_on("crowd.knocks"),
            width: number("crowd.width"),
            press: number("crowd.press"),
            soft: number("crowd.soft"),
        }
    }
}

impl Default for Crowding {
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
        self.crowding = Crowding::of(parameters);
    }
}
