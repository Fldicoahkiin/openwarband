//! Striking, parrying, being hit and falling.
//!
//! Somebody readies a strike for as long as he wants to, releases it, and hits the first one whom his weapon
//! touches on its way. Whoever is hit does what `actions.txt` has for the place and the side.

use crate::{
    Actions, AgentId, Attack, CONFIG, Capsule, Channel, Clips, Defence, Frame, Ground, Handled,
    Hurts, Item, ItemKind, ItemType, Kind, Mission, Pose, Skeleton, Start, Status, Struck, Touch,
    itp, ride, shape,
    shoot::{self, Shot},
    step::{STEP, Squares, each},
};
use glam::{Affine3A, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use std::sync::Arc;

/// Metres that the arm of one and the body of the other one add to the length of a weapon, at most.
const ARMS: f32 = 2.5;

/// However fast two meet, the damage does not go by more than so many times the speed of the strike.
const FASTEST: f32 = 2.0;

/// Metres a second that a thrust has at least.
const THRUSTS: f32 = 5.0;

/// The ways to strike and to parry, by the numbers of `agent_get_action_dir`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Thrust,
    Right,
    Left,
    Over,
}

impl Way {
    pub const ALL: [Way; 4] = [Way::Thrust, Way::Right, Way::Left, Way::Over];

    /// By its number. Every other number is no way at all.
    pub fn of(number: i64) -> Option<Self> {
        usize::try_from(number).ok().and_then(|number| Self::ALL.get(number)).copied()
    }
}

const INI: &str = "module.ini";

macro_rules! from_ini {
    ($name:literal, $start:literal, $ini:literal, $en:literal, $zh:literal) => {
        Parameter::number($name, $start, [0.0, 1000.0], Origin::File(INI, $ini), || say!($en, $zh))
    };
}

pub static FIGHTING: [Parameter; 23] = [
    from_ini!(
        "fight.soak_cut",
        0.8,
        "armor_soak_factor_against_cut",
        "The share of the armor that is taken off the damage of a cut.",
        "护甲的多少直接从砍伤里扣掉。"
    ),
    from_ini!(
        "fight.soak_pierce",
        0.65,
        "armor_soak_factor_against_pierce",
        "The same for a thrust with a point.",
        "刺伤扣掉护甲的多少。"
    ),
    from_ini!(
        "fight.soak_blunt",
        0.5,
        "armor_soak_factor_against_blunt",
        "The same for something blunt.",
        "钝伤扣掉护甲的多少。"
    ),
    from_ini!(
        "fight.reduces_cut",
        1.0,
        "armor_reduction_factor_against_cut",
        "For each point of armor, the hundredths by which what is left of a cut gets less.",
        "每点护甲再把剩下的砍伤减去百分之几。"
    ),
    from_ini!(
        "fight.reduces_pierce",
        0.5,
        "armor_reduction_factor_against_pierce",
        "The same for a thrust with a point.",
        "刺伤减去百分之几。"
    ),
    from_ini!(
        "fight.reduces_blunt",
        0.75,
        "armor_reduction_factor_against_blunt",
        "The same for something blunt.",
        "钝伤减去百分之几。"
    ),
    from_ini!(
        "fight.interrupts",
        3.0,
        "damage_interrupt_attack_threshold",
        "Damage from which on somebody stops his own strike when he is hit.",
        "受到多少伤害起，正在出的手会停。"
    ),
    Parameter::number("fight.thick", 0.03, [0.0, 1.0], Origin::Unknown, || {
        say!("Metres around the line of a weapon that hit.", "武器中线往外多少米也算碰到。")
    }),
    Parameter::number("fight.from", 0.2, [0.0, 1.0], Origin::Unknown, || {
        say!("The share of a strike after which it can hit.", "一次挥击过了多少以后才能打中。")
    }),
    Parameter::number("fight.until", 0.8, [0.0, 1.0], Origin::Unknown, || {
        say!("The share after which it cannot hit any more.", "过了多少以后不再打中。")
    }),
    Parameter::number(
        "fight.parries",
        0.75,
        [0.0, 60.0],
        Origin::File("actions.txt", "defend"),
        || say!("Seconds that a parry without a shield holds.", "不用盾时，一次格挡能保持多少秒。"),
    ),
    Parameter::number(
        "fight.power_strike",
        0.08,
        [0.0, 10.0],
        Origin::File("skills.txt", "skl_power_strike"),
        || {
            say!(
                "The share by which each level of power strike adds to the damage of a strike.",
                "强击每一级让近战伤害多几成。"
            )
        },
    ),
    from_ini!(
        "fight.speed_power",
        2.0,
        "melee_damage_speed_power",
        "The power by which the damage of a strike goes with the speed at which both meet.",
        "近战伤害按两边相遇速度的几次方变。"
    ),
    Parameter::number("fight.strength", 0.2, [0.0, 100.0], Origin::Unknown, || {
        say!("Points of damage that each point of strength adds.", "每点力量加多少点伤害。")
    }),
    Parameter::number("fight.unskilled", 0.85, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "The share of the damage for somebody whose proficiency is 0.",
            "熟练度是 0 时，伤害还剩几成。"
        )
    }),
    Parameter::number("fight.proficiency", 0.0015, [0.0, 100.0], Origin::Unknown, || {
        say!("What each point of proficiency adds to that share.", "熟练度每一点再加几成。")
    }),
    Parameter::number("fight.kick", 5.0, [0.0, 1000.0], Origin::Unknown, || {
        say!("What a kick does without armor.", "踢一脚打多少，不算护甲。")
    }),
    Parameter::number(
        "fight.kick_range",
        0.16,
        [0.0, 10.0],
        Origin::File(CONFIG, "fKickRange"),
        || {
            say!(
                "Metres around the foot of whoever kicks that meet somebody.",
                "踢出去的脚往外多少米也算碰到。"
            )
        },
    ),
    Parameter::number(
        "fight.kick_again",
        1.8,
        [0.0, 60.0],
        Origin::File(CONFIG, "fKickCooldown"),
        || {
            say!(
                "Seconds from the beginning of a kick until the next kick or jump.",
                "从踢出一脚开始，隔多少秒才能再踢或再跳。"
            )
        },
    ),
    Parameter::number(
        "fight.prop_from",
        0.4,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMinActionProgressForPropCollisionSwingLeft"),
        || {
            say!(
                "The share of a strike after which it can hit a prop.",
                "一次挥击过了多少以后才能打中物件。"
            )
        },
    ),
    Parameter::number(
        "fight.prop_until",
        0.8,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMaxActionProgressForPropCollisionSwingLeft"),
        || {
            say!(
                "The share after which it cannot hit a prop any more.",
                "过了多少以后不再打中物件。"
            )
        },
    ),
    Parameter::number(
        "fight.prop_until_over",
        0.75,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMaxActionProgressForPropCollisionOverswing"),
        || say!("The same for a strike from above.", "从上往下劈时，过了多少以后不再打中物件。"),
    ),
    Parameter::number("fight.fist", 5.0, [0.0, 1000.0], Origin::Unknown, || {
        say!("Points of damage of a fist.", "拳头的伤害是多少点。")
    }),
];

/// [`FIGHTING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fighting {
    /// For cuts, thrusts and what is blunt.
    pub soak: [f32; 3],
    pub reduces: [f32; 3],
    pub interrupts: f32,
    pub thick: f32,
    pub from: f32,
    pub until: f32,
    pub parries: f32,
    pub power_strike: f32,
    pub speed_power: f32,
    pub by_strength: f32,
    pub unskilled: f32,
    pub by_proficiency: f32,
    pub fist: f32,
    pub kick: f32,
    pub kick_range: f32,
    pub kick_again: f32,
    pub prop: [f32; 2],
    pub prop_until_over: f32,
}

impl Fighting {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            soak: ["fight.soak_cut", "fight.soak_pierce", "fight.soak_blunt"].map(number),
            reduces: ["fight.reduces_cut", "fight.reduces_pierce", "fight.reduces_blunt"]
                .map(number),
            interrupts: number("fight.interrupts"),
            thick: number("fight.thick"),
            from: number("fight.from"),
            until: number("fight.until"),
            parries: number("fight.parries"),
            power_strike: number("fight.power_strike"),
            speed_power: number("fight.speed_power"),
            by_strength: number("fight.strength"),
            unskilled: number("fight.unskilled"),
            by_proficiency: number("fight.proficiency"),
            fist: number("fight.fist"),
            kick: number("fight.kick"),
            kick_range: number("fight.kick_range"),
            kick_again: number("fight.kick_again"),
            prop: [number("fight.prop_from"), number("fight.prop_until")],
            prop_until_over: number("fight.prop_until_over"),
        }
    }
}

impl Default for Fighting {
    fn default() -> Self {
        Self::of(&Parameters::of(&FIGHTING))
    }
}

/// How a weapon is held for a strike. Each has its own movements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip {
    Fist,
    OneHanded,
    Lance,
    TwoHanded,
    Polearm,
    /// From a horse, with one hand and with something long.
    Mounted,
    MountedLong,
}

const GRIPS: [Grip; 7] = [
    Grip::Fist,
    Grip::OneHanded,
    Grip::Lance,
    Grip::TwoHanded,
    Grip::Polearm,
    Grip::Mounted,
    Grip::MountedLong,
];

/// The numbers of the movements of a strike or a parry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Strike {
    ready: Option<u16>,
    release: Option<u16>,
    blocked: Option<u16>,
    parried: Option<u16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Parry {
    begins: Option<u16>,
    keeps: Option<u16>,
    parries: [Option<u16>; 3],
}

/// Metres that somebody may have gone since the one saw him who strikes.
pub(crate) const LATE: f32 = 4.0;

/// All movements of a fight, found once by their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blows {
    strikes: [[Strike; 4]; GRIPS.len()],
    parries: [[Parry; 4]; GRIPS.len()],
    shield: Parry,
    pub(crate) shots: [Shot; 9],
    /// By place, from the head to the legs, and by side: from the left, the right, the front and behind.
    struck: [[Option<u16>; 4]; 4],
    falls: [Option<u16>; 6],
    /// How riders fall, how horses do, and what somebody does whom a horse runs into: he falls, or stumbles.
    from_horse: [Option<u16>; 2],
    horse_falls: [Option<u16>; 2],
    run_down: [Option<u16>; 2],
}

const PLACES: [&str; 4] = ["head", "chest", "abdomen", "legs"];
const SIDES: [&str; 4] = ["left", "right", "front", "back"];

impl Blows {
    pub fn new(actions: &Actions) -> Self {
        let strike = |grip: Grip, way: Way| {
            let name = match (grip, way) {
                (Grip::Fist, Way::Thrust) => "direct_fist".to_owned(),
                (Grip::Fist, Way::Right) => "swingright_fist".into(),
                (Grip::Fist, Way::Left) => "swingleft_fist".into(),
                (Grip::Fist, Way::Over) => "uppercut_fist".into(),
                (Grip::Lance, _) => "thrust_onehanded_lance".into(),
                (Grip::Mounted | Grip::MountedLong, Way::Thrust) => {
                    "thrust_onehanded_horseback".into()
                }
                (Grip::Mounted, Way::Right) => "slash_horseback_right".into(),
                (Grip::Mounted, Way::Left) => "slash_horseback_left".into(),
                (Grip::MountedLong, Way::Right) => "slash_horseback_polearm_right".into(),
                (Grip::MountedLong, Way::Left) => "slash_horseback_polearm_left".into(),
                (grip, way) => {
                    let way = ["thrust", "slashright", "slashleft", "overswing"][way as usize];
                    let grip = match grip {
                        Grip::TwoHanded => "twohanded",
                        Grip::Polearm => "staff",
                        _ => "onehanded",
                    };
                    format!("{way}_{grip}")
                }
            };
            let find = |start: &str| actions.find(&format!("{start}_{name}"));
            Strike {
                ready: find("ready"),
                release: find("release"),
                blocked: find("blocked"),
                parried: find("parried"),
            }
        };
        let parry = |name: String| {
            let find = |end: &str| actions.find(&format!("{name}{end}"));
            Parry {
                begins: find(""),
                keeps: find("_keep"),
                parries: ["_parry_1", "_parry_2", "_parry_3"].map(find),
            }
        };
        let parry_with = |grip: Grip, way: Way| {
            let way = ["forward", "right", "left", "up"][way as usize];
            parry(match (grip, way) {
                (Grip::Fist, _) => "defend_fist".into(),
                (Grip::TwoHanded, "forward") => "defend_forward_greatsword".into(),
                (Grip::TwoHanded, way) => format!("defend_{way}_twohanded"),
                (Grip::Polearm, way) => format!("defend_{way}_staff"),
                (_, way) => format!("defend_{way}_onehanded"),
            })
        };
        let falls = [
            "fall_head_front",
            "fall_face_hold",
            "fall_chest_front",
            "fall_abdomen_hold_front",
            "fall_right_front",
            "fall_body_back",
        ];
        Self {
            strikes: GRIPS.map(|grip| Way::ALL.map(|way| strike(grip, way))),
            parries: GRIPS.map(|grip| Way::ALL.map(|way| parry_with(grip, way))),
            shield: parry("defend_shield".into()),
            shots: shoot::shots(actions),
            struck: PLACES
                .map(|place| SIDES.map(|side| actions.find(&format!("strike2_{place}_{side}")))),
            falls: falls.map(|name| actions.find(name)),
            from_horse: ["fall_rider_right", "fall_rider_left"].map(|name| actions.find(name)),
            horse_falls: ["horse_fall_right", "horse_fall_roll"].map(|name| actions.find(name)),
            run_down: ["strike_fall_back_rise", "jump_end"].map(|name| actions.find(name)),
        }
    }
}

impl Blows {
    /// Whether this is what somebody does who holds his shield or his weapon up.
    fn holds(&self, action: Option<u16>) -> bool {
        let all = self.parries.iter().flatten().chain([&self.shield]);
        action.is_some() && all.into_iter().any(|p| p.begins == action || p.keeps == action)
    }
}

/// The body of people, to find out whom a weapon touches.
#[derive(Clone, Debug)]
pub struct Figure {
    pub skeleton: Skeleton,
    pub clips: Arc<Clips>,
    pub capsules: Vec<Capsule>,
    /// The bone that carries what the right hand holds.
    pub item: usize,
    /// The left and the right hand, for whoever strikes without a weapon.
    pub hands: [usize; 2],
    /// The foot that kicks.
    pub foot: Option<usize>,
}

impl PartialEq for Figure {
    /// Two are the same if weapons hit them in the same way.
    fn eq(&self, other: &Self) -> bool {
        (self.item, self.hands, &self.capsules) == (other.item, other.hands, &other.capsules)
    }
}

/// A blow that has touched somebody and has not had its effect yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub by: AgentId,
    pub to: AgentId,
    pub weapon: Option<Item>,
    /// What has flown at him, if he was not struck.
    pub missile: Option<Item>,
    /// The horse that has run into him, which its rider is told for.
    pub horse: Option<AgentId>,
    pub way: Way,
    pub hurts: Hurts,
    /// What it would do without any armor, and what is left of it.
    pub raw: f32,
    pub damage: f32,
    /// The place, and the direction that it comes from, along the ground.
    pub at: Vec3,
    pub from: Vec3,
    pub bone: usize,
    /// What it does if nothing holds it off.
    pub beyond: f32,
    /// What he holds up in its way: a shield or a weapon.
    pub met: Defence,
    /// That holds it off.
    pub blocked: bool,
    /// It is a missile that can go through a shield.
    pub pierces: bool,
}

impl Blow {
    /// Lets it be held off, or go through what he holds up.
    pub fn hold(&mut self, holds: bool) {
        (self.blocked, self.damage) = (holds, if holds { 0.0 } else { self.beyond });
    }
}

/// What a blow has come to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    pub falls: bool,
    /// He is dead, and not only wounded.
    pub dies: bool,
    /// He has been knocked down, and gets up again.
    pub down: bool,
}

/// How a weapon strikes this way: the bits `itcf_` that let it, those for one hand in front if the other
/// one has a shield.
fn grip(kind: Option<&ItemKind>, way: Way, shield: bool, rides: bool) -> Option<Grip> {
    let Some(kind) = kind else { return Some(Grip::Fist) };
    if rides {
        let can = |bits: u64| kind.capabilities & bits != 0;
        let long = can(0x10_0000_0000_0000).then_some(Grip::MountedLong);
        return match way {
            Way::Right => long.or(can(0x80_0000).then_some(Grip::Mounted)),
            Way::Left => long.or(can(0x100_0000).then_some(Grip::Mounted)),
            Way::Thrust if can(0x800_0000) => Some(Grip::Lance),
            Way::Thrust => can(0x10_0000).then_some(Grip::Mounted),
            Way::Over => None,
        };
    }
    let (over, cut) = (0x2, [0x4, 0x8]);
    let bit = match way {
        Way::Thrust => 0x1,
        Way::Over => over,
        Way::Right => cut[0],
        Way::Left => cut[1],
    };
    let can = |bits: u64| kind.capabilities & bits != 0;
    let one = can(bit).then_some(Grip::OneHanded);
    let lance = (way == Way::Thrust && can(0x400_0000)).then_some(Grip::Lance);
    let two = can(bit << 4).then_some(Grip::TwoHanded);
    let long = can(bit << 8).then_some(Grip::Polearm);
    let single = one.or(lance);
    if shield { single.or(two).or(long) } else { two.or(long).or(single) }
}

fn ways(mission: &Mission, id: AgentId) -> Vec<Way> {
    let kind = mission.held(id).and_then(|item| item.of(&mission.rules.items));
    let shield = mission.shield(id).is_some();
    let blows = &mission.rules.blows;
    let can = |way: &Way| {
        let grip = grip(kind, *way, shield, mission.agents.riding[id].horse.is_some());
        grip.is_some_and(|grip| blows.strikes[grip as usize][*way as usize].ready.is_some())
    };
    Way::ALL.into_iter().filter(can).collect()
}

/// Damage behind armor: a share of it is taken off, and what is left gets less by hundredths. The comments in
/// `module.ini` say so. That the original draws a part of it by chance is known, and how is not.
pub fn soaked(rules: &Fighting, raw: f32, hurts: Hurts, armor: f32) -> f32 {
    let which = hurts as usize;
    let left = (raw - armor * rules.soak[which]).max(0.0);
    left * (1.0 - armor * rules.reduces[which] / 100.0).clamp(0.0, 1.0)
}

/// A strike at the moment that it touches somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub by: AgentId,
    pub to: AgentId,
    pub way: Way,
    /// How fast the weapon and the other one meet, as a share of how fast the strike is by itself. It is 1 if
    /// both of them stand still.
    pub pace: f32,
}

/// What a strike does to somebody without armor: the usual rule for [`crate::Laws`].
///
/// `module.ini` has the power of the speed, and the description of the skill what power strike adds. What
/// strength and proficiency do is what modders tell each other, and has not been checked.
pub(crate) fn damage(mission: &Mission, swing: &Swing) -> (f32, Hurts) {
    let (rules, able) = (&mission.fighting, &mission.agents.able[swing.by]);
    let kind = mission.held(swing.by).and_then(|item| item.of(&mission.rules.items));
    let (points, hurts) = match kind {
        Some(kind) if swing.way == Way::Thrust => (kind.thrust.points as f32, kind.thrust.hurts),
        Some(kind) => (kind.swing.points as f32, kind.swing.hurts),
        None => (rules.fist, Hurts::Blunt),
    };
    let which = kind.and_then(|kind| match kind.what {
        ItemType::OneHanded => Some(0),
        ItemType::TwoHanded => Some(1),
        ItemType::Polearm => Some(2),
        _ => None,
    });
    let practised = which.map_or(1.0, |which| {
        rules.unskilled + able.proficiencies[which].max(0) as f32 * rules.by_proficiency
    });
    let points = points + able.strength.max(0) as f32 * rules.by_strength;
    let power = 1.0 + able.power_strike.max(0) as f32 * rules.power_strike;
    let speed = swing.pace.max(0.0).powf(rules.speed_power);
    let factor = mission.agents.factors[swing.by].damage;
    (points * practised * power * speed * factor, hurts)
}

impl Mission {
    /// The ways in which somebody can strike with what he holds.
    pub fn ways(&self, id: AgentId) -> Vec<Way> {
        ways(self, id)
    }

    /// What somebody has in his right hand.
    pub fn held(&self, id: AgentId) -> Option<Item> {
        let gear = &self.agents.gear[id];
        gear.used(&self.rules.items, gear.held[0]?.into())
    }

    pub fn shield(&self, id: AgentId) -> Option<Item> {
        let gear = &self.agents.gear[id];
        let item = gear.held[1].and_then(|place| *gear.items.get(usize::from(place))?)?;
        let is_shield = item.of(&self.rules.items)?.what == ItemType::Shield;
        is_shield.then_some(item)
    }

    /// The armor at a bone: that of the head, of the legs, or of the rest of the body.
    pub fn armor(&self, id: AgentId, bone: usize) -> f32 {
        if self.agents.kinds[id] == Kind::Horse {
            let horse = self.agents.gear[id].items[8].and_then(|item| item.of(&self.rules.items));
            return horse.map_or(0.0, |kind| kind.body_armor.max(0) as f32);
        }
        let items = self.agents.gear[id].items[4..].iter().flatten();
        let kinds = items.filter_map(|item| item.of(&self.rules.items));
        let part = |kind: &ItemKind| match bone {
            9 => kind.head_armor,
            1..=6 => kind.leg_armor,
            _ => kind.body_armor,
        };
        kinds.map(|kind| part(kind).max(0) as f32).sum()
    }

    /// Lets everybody begin, hold, release and end strikes and parries as he wants to.
    pub(crate) fn fight(&mut self, who: &[AgentId], seconds: f32) {
        let rules = self.rules.clone();
        for &id in who {
            let seconds = seconds * self.agents.pace(id);
            let alive = self.agents.there[id] && self.agents.is_alive(id);
            if !alive || self.agents.kinds[id] == Kind::Horse {
                continue;
            }
            // Nobody strikes while he gets on or off.
            if self.is_stunned(id) || self.is_mounting(id) {
                self.stun(id);
            }
            let control = self.agents.controls[id];
            let shield = self.shield(id).is_some();
            let weapon = self.held(id);
            let kind = weapon.and_then(|item| item.of(&rules.items));
            let choice = self.agents.origins[id].dna;
            let quick = kind.map_or(1.0, |kind| (kind.speed.max(1) as f32 / 100.0).min(10.0));
            let start =
                |speed: f32| Start { choice, speed, blend: self.walking.blend, ..Start::default() };
            let (slow, fast) = (start(1.0), start(quick));
            let doing = &mut self.agents.doing[id];
            let busy = !matches!(doing.attack, Attack::None | Attack::AfterRelease);
            let blows = &rules.blows;
            // Parrying ends whatever he was readying, but not a strike that is on its way.
            let can_parry =
                matches!(doing.attack, Attack::None | Attack::Readying | Attack::AfterRelease);
            let rides = self.agents.riding[id].horse.is_some();
            let shoots = kind.and_then(|kind| shoot::shot(kind, rides));
            let parry = control.parry.filter(|_| can_parry && (shield || shoots.is_none()));
            if let Some(way) = parry {
                let own = grip(kind, way, shield, false).unwrap_or(Grip::Fist);
                let parry =
                    if shield { &blows.shield } else { &blows.parries[own as usize][way as usize] };
                let direction = if shield { 5 } else { way as i32 };
                // One that no longer holds goes on until he lets go of it.
                if doing.parries_for == 0.0 || doing.direction != direction {
                    doing.parries_for = 0.0;
                    if let Some(begins) = parry.begins {
                        doing.channels[1].start(&rules.actions, begins, &slow);
                    }
                }
                doing.attack = Attack::None;
                doing.direction = direction;
                doing.parries_for += seconds;
                let holds = shield || doing.parries_for <= self.fighting.parries;
                doing.defence = match (holds, shield) {
                    (false, _) => Defence::None,
                    (true, true) => Defence::Blocking,
                    (true, false) => Defence::Parrying,
                };
                if let Some(keeps) = parry.keeps.filter(|_| doing.channels[1].action().is_none()) {
                    doing.channels[1].start(&rules.actions, keeps, &slow);
                }
                continue;
            }
            if doing.parries_for > 0.0 {
                doing.parries_for = 0.0;
                (doing.defence, doing.direction) = (Defence::None, -1);
                // Whoever is hit or has parried goes on with that.
                if blows.holds(doing.channels[1].action()) {
                    doing.channels[1].stop();
                }
            }
            if let Some(which) = shoots {
                self.draw_and_shoot(id, which, quick);
                continue;
            }
            match doing.attack {
                Attack::None | Attack::AfterRelease if !busy => {
                    let wanted =
                        control.attack.and_then(|way| Some((way, grip(kind, way, shield, rides)?)));
                    let begins = wanted.and_then(|(way, grip)| {
                        Some((way, grip, blows.strikes[grip as usize][way as usize].ready?))
                    });
                    match begins {
                        Some((way, grip, ready))
                            if doing.channels[1].start(&rules.actions, ready, &fast) =>
                        {
                            (doing.attack, doing.direction) = (Attack::Readying, way as i32);
                            (doing.strikes, doing.has_hit) = (Some((way, grip as u8)), false);
                            doing.blades = [None; 2];
                            doing.begun = doing.begun.wrapping_add(1);
                        }
                        _ if doing.channels[1].action().is_none() => {
                            (doing.attack, doing.direction) = (Attack::None, -1);
                        }
                        _ => (),
                    }
                }
                Attack::Readying => {
                    let Some((way, grip)) = doing.strikes else { continue };
                    let strike = &blows.strikes[usize::from(grip)][way as usize];
                    // It is released once it is ready, however early he wanted that.
                    if control.attack.is_none() && doing.channels[1].progress >= 1.0 {
                        let released = strike.release.is_some_and(|release| {
                            doing.channels[1].start(&rules.actions, release, &fast)
                        });
                        doing.attack = if released { Attack::Releasing } else { Attack::None };
                    }
                }
                Attack::Releasing => {
                    let strike = doing
                        .strikes
                        .map(|(way, grip)| blows.strikes[usize::from(grip)][way as usize].release);
                    if doing.channels[1].action() != strike.flatten() {
                        doing.attack = Attack::AfterRelease;
                    }
                }
                _ if doing.channels[1].action().is_none() => {
                    (doing.attack, doing.direction) = (Attack::None, -1);
                }
                _ => (),
            }
        }
    }

    /// A weapon on its way that meets nobody may meet a prop that notices it.
    fn strike_prop(&mut self, ground: &dyn Ground, by: AgentId, way: Way, blades: &[[Vec3; 2]]) {
        let at = self.agents.frame(by).at;
        let progress = self.agents.doing[by].channels[1].progress;
        let [from, until] = self.fighting.prop;
        let until = if way == Way::Over { self.fighting.prop_until_over } else { until };
        let [from, until] = self.meets_props[way as usize].unwrap_or([from, until]);
        if !(from..=until).contains(&progress) || !self.may_strike(at) {
            return;
        }
        let chest = at + Vec3::Z * 1.2;
        let met = blades.iter().find_map(|[_, end]| ground.touches(chest, *end));
        let Some(Touch { at, thing, .. }) = met else { return };
        let law = self.rules.laws.damage.run.clone();
        let (damage, _) = law(self, &Swing { by, to: by, way, pace: 1.0 });
        let struck = Struck { by, weapon: self.held(by), missile: None, damage, at };
        if self.meet_prop(thing, struck) {
            self.agents.doing[by].has_hit = true;
        }
    }

    /// Finds whom the weapons touch that are on their way. Nobody is touched twice by one strike, and a
    /// strike touches only one. The blows have no effect before [`Self::strike`].
    pub fn find_blows(&mut self, ground: &dyn Ground) {
        let rules = self.rules.clone();
        let Some(figure) = &rules.figure else { return };
        let strikes = |id: &AgentId| {
            let doing = &self.agents.doing[*id];
            let progress = doing.channels[1].progress;
            doing.attack == Attack::Releasing
                && !doing.has_hit
                && (self.fighting.from..=self.fighting.until).contains(&progress)
        };
        let length = |by: AgentId| {
            let kind = self.held(by).and_then(|item| item.of(&rules.items));
            // As long as a hand.
            kind.map_or(0.15, |kind| kind.length.clamp(0, 1000) as f32 / 100.0)
        };
        // How long the thing in his left hand is, for those whom it lets hit as well.
        let left = |by: AgentId| {
            let own = self.agents.extras(by).filter(|own| own.left_hits);
            let place = own.and(self.agents.gear[by].held[1])?;
            let item = self.agents.gear[by].items.get(usize::from(place))?.as_ref()?;
            Some(item.of(&rules.items)?.length.clamp(0, 1000) as f32 / 100.0)
        };
        let all = self.agents.iter().filter(strikes).map(|by| (by, length(by), left(by)));
        let all: Vec<_> = all.collect();
        let lengths = all.iter().map(|(_, length, left)| length.max(left.unwrap_or(0.0)));
        let Some(longest) = lengths.reduce(f32::max) else { return };
        let alive = self.agents.iter().filter(|id| self.agents.is_alive(*id));
        let places = alive.map(|id| (id, self.agents.frame(id).at));
        // Whoever is seen late may have gone some metres since.
        let late = if self.has_late() { LATE } else { 0.0 };
        let squares = Squares::new(places, longest + ARMS + late);
        // Where the weapon of each one is, and whom it meets there.
        let met = each(&all, |&(by, length, left)| {
            let weapon = self.held(by);
            let bones = self.bones(figure, by);
            // Without a weapon, either hand may be the one that strikes.
            let hands = if weapon.is_some() { &[figure.item][..] } else { &figure.hands[..] };
            let hands = hands.iter().map(|hand| (*hand, length));
            let other = Some(figure.hands[0]).zip(left);
            let blades: Vec<[Vec3; 2]> = (hands.chain(other).take(2))
                .filter_map(|(hand, length)| Some((bones.get(hand)?, length)))
                .map(|(hand, length)| {
                    [Vec3::ZERO, Vec3::Y * length].map(|end| hand.transform_point3(end))
                })
                .collect();
            let frame = self.agents.frame(by);
            let (at, reach) = (frame.at, length.max(left.unwrap_or(0.0)) + ARMS);
            // How the weapon moves by itself, seen from the one who strikes.
            let back = frame.axes.transpose();
            let now = std::array::from_fn(|n| {
                blades.get(n).map(|blade| blade.map(|end| back * (end - frame.at)))
            });
            let good = |to: &AgentId| {
                *to != by
                    && self.relation(by, *to) < 0
                    && self.seen(by, *to).at.distance(at) < reach
                    && !self.met(by).contains(to)
            };
            // Of several, the one who is nearest.
            let mut near: Vec<AgentId> = squares.near(at).filter(good).collect();
            near.sort_by(|a, b| {
                let far = |id: &AgentId| self.seen(by, *id).at.distance_squared(at);
                far(a).total_cmp(&far(b)).then(a.cmp(b))
            });
            let touched = near.into_iter().find_map(|to| {
                let figure = rules.body(self.agents.kinds[to])?;
                let bones = self.bones_seen(figure, by, to);
                if !blades.iter().any(|blade| self.meets_hull(to, *blade)) {
                    return None;
                }
                let found = blades.iter().enumerate().find_map(|(hand, blade)| {
                    let thick = self.fighting.thick;
                    Some((hand, shape::touches(*blade, thick, &figure.capsules, &bones)?))
                })?;
                Some((to, found))
            });
            (blades, now, touched)
        });
        for ((by, ..), (blades, now, touched)) in all.into_iter().zip(met) {
            let Some((way, _)) = self.agents.doing[by].strikes else { continue };
            let (weapon, frame) = (self.held(by), self.agents.frame(by));
            let at = frame.at;
            let was = std::mem::replace(&mut self.agents.doing[by].blades, now);
            let Some((to, (hand, (capsule, place)))) = touched else {
                self.strike_prop(ground, by, way, &blades);
                continue;
            };
            self.meets_one(by, to);
            let from = (at - self.seen(by, to).at).with_z(0.0).normalize_or(Vec3::Y);
            let own = rules.body(self.agents.kinds[to]).unwrap_or(figure);
            let bone = own.capsules[capsule].bone;
            let [grip, point] = blades[hand];
            let along = (place - grip).length() / (point - grip).length().max(1e-3);
            let ends =
                now[hand].zip(was[hand]).map(|(now, was)| [now[0] - was[0], now[1] - was[1]]);
            let own = ends.map(|[from, to]| frame.axes * from.lerp(to, along.min(1.0)) / STEP);
            let meets = self.over_ground(by) - self.over_ground(to);
            // A thrust goes where the weapon points, even while the arm comes back already.
            let own = match way {
                Way::Thrust => {
                    let points = (blades[hand][1] - blades[hand][0]).normalize_or_zero();
                    own.map(|own| points * own.length().max(THRUSTS))
                }
                _ => own,
            };
            let pace = own.filter(|own| own.length() > 0.5).map_or(1.0, |own| {
                (1.0 + meets.dot(own) / own.length_squared()).clamp(0.0, FASTEST)
            });
            let (raw, hurts) = (rules.laws.damage.run)(self, &Swing { by, to, way, pace });
            let beyond = soaked(&self.fighting, raw, hurts, self.armor(to, bone));
            let defence = self.agents.doing[to].defence;
            let crushed = defence == Defence::Parrying && self.crushes(by, way);
            let holds_off = self.holds_off(to, way, from, weapon);
            let blocked = holds_off && !crushed;
            let damage = if blocked { 0.0 } else { beyond };
            let blow = Blow {
                by,
                to,
                weapon,
                missile: None,
                horse: None,
                way,
                hurts,
                raw,
                damage,
                at: place,
                from,
                bone,
                beyond,
                met: if holds_off { defence } else { Defence::None },
                blocked,
                pierces: false,
            };
            self.blows.push(blow);
        }
    }

    /// Metres a second in the scene.
    pub(crate) fn over_ground(&self, id: AgentId) -> Vec3 {
        let carrier = self.agents.carrier(id);
        self.agents.frame(carrier).axes * self.agents.bodies[carrier].speed
    }

    /// Whether somebody holds a blow off. A shield does it for all that come from the front, and a weapon for
    /// the way that he parries: what comes from the right of the one is on the left of the other.
    pub(crate) fn holds_off(
        &self,
        id: AgentId,
        way: Way,
        from: Vec3,
        weapon: Option<Item>,
    ) -> bool {
        let doing = &self.agents.doing[id];
        let yaw = self.agents.frame(id).yaw();
        let ahead = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
        let front = from.dot(ahead) > 0.0;
        match doing.defence {
            Defence::None => false,
            Defence::Blocking => front,
            Defence::Parrying => {
                let kind = weapon.and_then(|item| item.of(&self.rules.items));
                let cannot =
                    kind.is_some_and(|kind| kind.has(itp::CRUSH_THROUGH) && way == Way::Over);
                front && !cannot && doing.direction == way as i32
            }
        }
    }

    /// Where the bones of somebody are in the scene.
    pub fn bones(&self, figure: &Figure, id: AgentId) -> Vec<Affine3A> {
        let doing = &self.agents.doing[id];
        let up = self.agents.bodies[id].look.y;
        let mut frame = self.agents.frame(id);
        frame.axes *= self.size(id);
        let mut bones = self.bones_of(figure, &doing.channels, doing.twist, up, &frame);
        if self.agents.extras(id).is_some_and(|own| !own.bones.is_empty()) {
            let place = Affine3A::from_mat3_translation(frame.axes, frame.at);
            let back = place.inverse();
            bones.iter_mut().for_each(|bone| *bone = back * *bone);
            self.turn_bones(&figure.skeleton, id, &mut bones);
            bones.iter_mut().for_each(|bone| *bone = place * *bone);
        }
        bones
    }

    /// The same for somebody who does this there.
    pub(crate) fn bones_of(
        &self,
        figure: &Figure,
        channels: &[Channel; 2],
        twist: f32,
        up: f32,
        frame: &Frame,
    ) -> Vec<Affine3A> {
        // Weapons go by the action alone, and not by how far it has come in for the eye.
        let mut pose = Pose::default();
        let channels = channels.map(Channel::settled);
        let actions = &self.rules.actions;
        figure.skeleton.pose(actions, &figure.clips, &channels, ride::look(twist, up), &mut pose);
        let place = Affine3A::from_mat3_translation(frame.axes, frame.at);
        figure.skeleton.places(&pose).into_iter().map(|bone| place * bone).collect()
    }

    /// Lets a blow have its effect, with the damage that is left when everybody has been asked.
    pub fn strike(&mut self, blow: &Blow, damage: f32) -> Effect {
        let rules = self.rules.clone();
        let blows = &rules.blows;
        let choice = self.agents.origins[blow.to].dna;
        let start = Start { choice, blend: self.walking.blend, ..Start::default() };
        if blow.blocked {
            self.held_off(blow, &start);
            if blow.met == Defence::Blocking {
                self.wear_shield(blow.to, damage);
            }
            return Effect::default();
        }
        // A horse makes somebody stumble even if it does not hurt him.
        if damage <= 0.0 && blow.horse.is_none() || !self.agents.is_alive(blow.to) {
            return Effect::default();
        }
        let wounded = blow.hurts == Hurts::Blunt;
        let is_horse = self.agents.kinds[blow.to] == Kind::Horse;
        let (rides, fast) = (self.agents.riding[blow.to], self.agents.bodies[blow.to].speed.y);
        if self.hurt(blow.to, damage, wounded && !is_horse) {
            let life = self.agents.lives[blow.to].status;
            let which = match (blow.bone, blow.from) {
                (9, _) => (choice % 2) as usize,
                (0..=6, _) => 3,
                _ => 2 + (choice % 3) as usize,
            };
            let which = if self.side(blow) == 3 { 5 } else { which };
            let doing = &mut self.agents.doing[blow.to];
            (doing.attack, doing.defence, doing.direction) = (Attack::None, Defence::None, -1);
            doing.channels[1].stop();
            let fall = match rides.horse {
                _ if is_horse => blows.horse_falls[usize::from(fast > 4.0)],
                Some(_) => blows.from_horse[(choice % 2) as usize],
                None => blows.falls[which],
            };
            // Whoever sat on it lies on the ground, and gets up again.
            if let Some((rider, down)) = rides.rider.filter(|_| is_horse).zip(blows.run_down[0]) {
                self.agents.doing[rider].channels[1].stop();
                self.agents.doing[rider].attack = Attack::None;
                self.agents.doing[rider].channels[0].start(&rules.actions, down, &start);
            }
            let doing = &mut self.agents.doing[blow.to];
            if let Some(fall) = fall {
                doing.channels[0].start(&rules.actions, fall, &start);
            }
            let own = self.agents.sides[blow.by].team == self.agents.sides[blow.to].team;
            let by = &mut self.agents.lives[blow.by];
            let dies = life == Status::Dead;
            let count = match (own, dies) {
                (false, true) => &mut by.kills,
                (false, false) => &mut by.wounds,
                (true, true) => &mut by.own_kills,
                (true, false) => &mut by.own_wounds,
            };
            *count += 1;
            return Effect { falls: true, dies, down: false };
        }
        if blow.horse.is_some() {
            let falls = damage >= self.horses.knocks_down;
            let doing = &mut self.agents.doing[blow.to];
            if let Some(does) = blows.run_down[usize::from(!falls)] {
                doing.channels[0].start(&rules.actions, does, &start);
            }
            if falls {
                (doing.attack, doing.defence, doing.direction) = (Attack::None, Defence::None, -1);
                doing.channels[1].stop();
            }
            return Effect { down: falls, ..Effect::default() };
        }
        if is_horse {
            self.stop_by_pike(blow, fast);
            return Effect::default();
        }
        if damage >= self.fighting.interrupts {
            self.stagger(blow);
        }
        Effect::default()
    }

    /// Whoever is hit stumbles, and whatever he was doing with his hands ends.
    pub(crate) fn stagger(&mut self, blow: &Blow) {
        let rules = self.rules.clone();
        let choice = self.agents.origins[blow.to].dna;
        let start = Start { choice, blend: self.walking.blend, ..Start::default() };
        if self.agents.is_alive(blow.to) && self.agents.kinds[blow.to] == Kind::Human {
            let place = match blow.bone {
                9 => 0,
                0 => 2,
                1..=6 => 3,
                _ => 1,
            };
            let side = self.side(blow);
            let doing = &mut self.agents.doing[blow.to];
            (doing.attack, doing.defence, doing.direction) = (Attack::None, Defence::None, -1);
            if let Some(struck) = rules.blows.struck[place][side] {
                doing.channels[1].start(&rules.actions, struck, &start);
            }
        }
    }

    /// The one who parries does what belongs to it, and the strike of the other one ends.
    fn held_off(&mut self, blow: &Blow, start: &Start) {
        let rules = self.rules.clone();
        let doing = &mut self.agents.doing[blow.by];
        if let Some((way, grip)) = doing.strikes {
            let strike = &rules.blows.strikes[usize::from(grip)][way as usize];
            if let Some(blocked) = strike.blocked.or(strike.parried) {
                doing.channels[1].start(&rules.actions, blocked, start);
            }
            doing.attack = Attack::Parried;
        }
        let kind = self.held(blow.to).and_then(|item| item.of(&rules.items));
        let shield = self.shield(blow.to).is_some();
        let own = grip(kind, blow.way, shield, false).unwrap_or(Grip::Fist);
        let parry = match shield {
            true => &rules.blows.shield,
            false => &rules.blows.parries[own as usize][blow.way as usize],
        };
        let which = (start.choice % 3) as usize;
        if let Some(parries) = parry.parries[which].or(parry.parries[0]) {
            self.agents.doing[blow.to].channels[1].start(&rules.actions, parries, start);
        }
    }

    /// Takes points from the shield that somebody holds, unless a script has made it hold. It is gone if none are left.
    pub fn wear_shield(&mut self, id: AgentId, damage: f32) {
        let has_shield = self.shield(id).is_some();
        let gear = &mut self.agents.gear[id];
        let place = gear.held[1].map(usize::from).filter(|_| has_shield && !gear.shield_holds);
        if let Some(item) = place.and_then(|place| gear.items[place].as_mut()) {
            item.hit_points = item.hit_points.saturating_sub(damage.round() as i32);
            let shield = *item;
            if shield.hit_points <= 0 {
                gear.items[place.unwrap_or_default()] = None;
                gear.held[1] = None;
                self.note(id, Handled::Broken(shield));
            }
        }
    }

    /// From where somebody is hit, by the numbers of [`SIDES`].
    fn side(&self, blow: &Blow) -> usize {
        let yaw = self.agents.frame(blow.to).yaw();
        let (ahead, right) =
            (Vec3::new(-yaw.sin(), yaw.cos(), 0.0), Vec3::new(yaw.cos(), yaw.sin(), 0.0));
        let (front, side) = (blow.from.xy().dot(ahead.xy()), blow.from.xy().dot(right.xy()));
        match front.abs() >= side.abs() {
            true if front >= 0.0 => 2,
            true => 3,
            false if side >= 0.0 => 1,
            false => 0,
        }
    }
}
