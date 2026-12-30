//! Numbers of the engine that games and plugins may change while it runs.
//!
//! Each has a name, a value that it starts with, and limits. Whatever lists or changes them goes by
//! [`PARAMETERS`], and so do the pages.

use crate::World;
use openwarband_table::{Words, say};

/// One of the numbers. What is either on or off is 1 or 0.
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    pub name: &'static str,
    pub start: f32,
    pub from: f32,
    pub to: f32,
    pub switch: bool,
    text: fn() -> Words,
    read: fn(&Crowding) -> f32,
    write: fn(&mut Crowding, f32),
}

impl Parameter {
    /// What it does.
    pub fn text(&self) -> Words {
        (self.text)()
    }
}

/// How people behave towards each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Crowding {
    pub around: bool,
    pub knocks: bool,
    pub width: f32,
    pub press: f32,
    pub soft: f32,
}

impl Default for Crowding {
    fn default() -> Self {
        let mut out = Self { around: false, knocks: false, width: 0.0, press: 0.0, soft: 0.0 };
        PARAMETERS.iter().for_each(|parameter| (parameter.write)(&mut out, parameter.start));
        out
    }
}

pub const PARAMETERS: [Parameter; 5] = [
    Parameter {
        name: "crowd.around",
        start: 0.0,
        from: 0.0,
        to: 1.0,
        switch: true,
        text: || {
            say!(
                "People go around each other and slow down before whoever is in the way. Without it, they walk straight on and press against each other.",
                "人会绕开别人，前面有人挡着就慢下来。不开时照直走，互相挤。"
            )
        },
        read: |crowd| f32::from(u8::from(crowd.around)),
        write: |crowd, value| crowd.around = value > 0.5,
    },
    Parameter {
        name: "crowd.knocks",
        start: 0.0,
        from: 0.0,
        to: 1.0,
        switch: true,
        text: || {
            say!(
                "Somebody who is thrown knocks over whoever stands in his way, is stopped by him, and lies on top of others. Without it, he touches only the scene and targets, and whoever he flies through is told a light push. It holds for those who are thrown from then on.",
                "被打飞的人会撞倒挡在路上的人，自己也被挡住，还会压在别人身上。不开时他只碰场景和 target，被他穿过的人只收到轻轻一推。对之后被打飞的人起作用。"
            )
        },
        read: |crowd| f32::from(u8::from(crowd.knocks)),
        write: |crowd, value| crowd.knocks = value > 0.5,
    },
    Parameter {
        name: "crowd.width",
        start: 0.47,
        from: 0.0,
        to: 1.0,
        switch: false,
        text: || {
            say!(
                "How wide somebody is for others, as a share of his height. Two who are closer than that press each other apart.",
                "一个人对别人来说有多宽，按身高算。两个人比这更近时互相挤开。"
            )
        },
        read: |crowd| crowd.width,
        write: |crowd, value| crowd.width = value,
    },
    Parameter {
        name: "crowd.press",
        start: 4.0,
        from: 0.0,
        to: 20.0,
        switch: false,
        text: || {
            say!(
                "How hard they press: metres a second for each metre that they are too close.",
                "挤得多用力：每近一米，每秒推开多少米。"
            )
        },
        read: |crowd| crowd.press,
        write: |crowd, value| crowd.press = value,
    },
    Parameter {
        name: "crowd.soft",
        start: 0.12,
        from: 0.0,
        to: 2.0,
        switch: false,
        text: || {
            say!(
                "How many metres somebody gets into another one before he comes no farther.",
                "一个人往另一个人身上挤，挤进多少米以后就再也挤不动。"
            )
        },
        read: |crowd| crowd.soft,
        write: |crowd, value| crowd.soft = value,
    },
];

impl World {
    /// What one of [`PARAMETERS`] is at present.
    pub fn parameter(&self, name: &str) -> Option<f32> {
        let parameter = PARAMETERS.iter().find(|parameter| parameter.name == name)?;
        Some((parameter.read)(&self.crowding))
    }

    /// Changes one of [`PARAMETERS`] from the next step on. The nearest value that is allowed is taken.
    /// False if there is none of this name, or if the value is no number.
    pub fn set_parameter(&mut self, name: &str, value: f32) -> bool {
        let parameter = PARAMETERS.iter().find(|parameter| parameter.name == name);
        let Some(parameter) = parameter.filter(|_| !value.is_nan()) else { return false };
        (parameter.write)(&mut self.crowding, value.clamp(parameter.from, parameter.to));
        true
    }
}
