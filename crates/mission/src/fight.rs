//! What somebody does with a weapon or a shield in his hands.
//!
//! He readies a strike for as long as he wants to and lets it go, or he holds up what he has. Whom a weapon meets is in
//! `contact.rs`, and what comes of it in `react.rs`.

use crate::{
    Actions, AgentId, Attack, CONFIG, Capsule, Channel, Clips, Control, Defence, Frame, Hurts,
    Item, ItemKind, ItemType, Kind, Mission, Pose, Skeleton,
    damage::{self, Cover, Skill, Stroke},
    itp,
    melee::{self, Guard, Handling, Readies, Stops},
    react::Reactions,
    ride,
    shoot::{self, Shot},
};
use glam::{Affine3A, Vec3};
use openwarband_table::{Origin, Parameter, Parameters, say};
use std::sync::Arc;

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

/// Seconds for which somebody still holds up what he has let go of, and in which he can still say against what it is.
const LETS_GO: f32 = 0.5;
const TURNS: f32 = 0.1;
/// Movements that are at least so important end before somebody holds anything up.
const BUSY: u32 = 16;

macro_rules! from_ini {
    ($name:literal, $start:literal, $ini:literal, $en:literal, $zh:literal) => {
        Parameter::number($name, $start, [0.0, 1000.0], Origin::File(INI, $ini), || say!($en, $zh))
    };
}

pub static FIGHTING: [Parameter; 32] = [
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
        "fight.extra_soak",
        1.0,
        "extra_penetration_factor_soak",
        "What the first share is multiplied by for a weapon with `itp_extra_penetration`.",
        "武器带 `itp_extra_penetration` 时，第一项再乘多少。"
    ),
    from_ini!(
        "fight.extra_reduces",
        1.0,
        "extra_penetration_factor_reduction",
        "The same for the hundredths.",
        "同样的武器，第二项再乘多少。"
    ),
    from_ini!(
        "fight.interrupts",
        3.0,
        "damage_interrupt_attack_threshold",
        "Damage from which on somebody stops his own strike when he is hit. A strike that does less bounces off.",
        "受到多少伤害起，正在出的手会停。打出的伤害不到这么多时，武器会弹开。"
    ),
    from_ini!(
        "fight.interrupts_online",
        1.0,
        "damage_interrupt_attack_threshold_mp",
        "The same where several people play.",
        "联机时是多少。"
    ),
    Parameter::number("fight.thick", 0.1, [0.0, 1.0], Origin::Program, || {
        say!("Metres around the line of a weapon that hit.", "武器中线往外多少米也算碰到。")
    }),
    Parameter::number("fight.from", 0.2, [0.0, 1.0], Origin::Program, || {
        say!(
            "The share of a strike from a side or from above after which it can hit. A thrust always can.",
            "侧面和从上的挥击过了多少以后才能打中。直刺从一开始就能。"
        )
    }),
    Parameter::number("fight.until", 0.9, [0.0, 1.0], Origin::Program, || {
        say!(
            "The share after which no strike can hit any more.",
            "任何一次出手过了多少以后不再打中。"
        )
    }),
    Parameter::number(
        "fight.friend_from",
        0.45,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMinActionProgressForAllyCollision"),
        || {
            say!(
                "The share of a strike after which a friend stops it. It does nothing to him.",
                "一次出手过了多少以后会被自己人挡住。自己人不受伤。"
            )
        },
    ),
    Parameter::number(
        "fight.friend_until",
        0.6,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMaxActionProgressForAllyCollision"),
        || say!("The share after which it goes past friends.", "过了多少以后不再被自己人挡住。"),
    ),
    Parameter::number(
        "fight.crush_through",
        2.4,
        [0.0, 1000.0],
        Origin::File(INI, "crush_through_treshold"),
        || {
            say!(
                "How many times as heavy as what somebody holds up a strike has to be to go through it, if its weapon has `itp_crush_through`.",
                "带 `itp_crush_through` 的武器，要比对方的格挡重多少倍才能打穿。"
            )
        },
    ),
    Parameter::number(
        "fight.not_in_the_air",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "disable_attack_while_jumping"),
        || {
            say!(
                "With 1, nobody readies a strike while he is in the air.",
                "写 1 时，脚离地不能举起武器。"
            )
        },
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
    Parameter::number(
        "fight.speed_power",
        2.0,
        [1.0, 2.0],
        Origin::File(INI, "melee_damage_speed_power"),
        || {
            say!(
                "The power by which the damage of a strike goes with the speed at which both meet.",
                "近战伤害按两边相遇速度的几次方变。"
            )
        },
    ),
    Parameter::number("fight.strength", 0.2, [0.0, 100.0], Origin::Program, || {
        say!("Points of damage that each point of strength adds.", "每点力量加多少点伤害。")
    }),
    Parameter::number("fight.unskilled", 0.85, [0.0, 100.0], Origin::Program, || {
        say!(
            "The share of the damage for somebody whose proficiency is 0.",
            "熟练度是 0 时，伤害还剩几成。"
        )
    }),
    Parameter::number("fight.proficiency", 0.0015, [0.0, 100.0], Origin::Program, || {
        say!("What each point of proficiency adds to that share.", "熟练度每一点再加几成。")
    }),
    Parameter::number("fight.kick", 0.35, [0.0, 1000.0], Origin::Program, || {
        say!(
            "What a kick does without armor, for each point of strength and for 10 more.",
            "踢一脚打多少，不算护甲：力量加 10 以后，每一点是多少。"
        )
    }),
    Parameter::number(
        "fight.kick_range",
        0.16,
        [0.0, 10.0],
        Origin::File(CONFIG, "fKickRange"),
        || {
            say!(
                "How near to the place 0.6 metres before whoever kicks somebody has to stand to be hit: the square of the metres.",
                "离踢的人身前 0.6 米处多近会被踢中：距离的平方。"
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
    Parameter::number(
        "fight.prop_by_missile",
        0.1,
        [0.0, 1000.0],
        Origin::File(CONFIG, "fRangedDamageToPropsFactor"),
        || {
            say!(
                "What is left of the damage of something that was shot or thrown at a prop, as a factor.",
                "射出和投出的东西打在场景物件上，伤害乘多少。"
            )
        },
    ),
    Parameter::number(
        "fight.prop_by_bonus",
        1.1,
        [0.0, 1000.0],
        Origin::File(CONFIG, "fBonusDamageToPropsFactor"),
        || {
            say!(
                "The same for a weapon with `itp_bonus_against_shield`.",
                "带 `itp_bonus_against_shield` 的武器打场景物件，伤害乘多少。"
            )
        },
    ),
    Parameter::number("fight.fist", 2.0, [0.0, 1000.0], Origin::Program, || {
        say!("Points of damage of a fist.", "拳头的伤害是多少点。")
    }),
    Parameter::number("fight.fist_by_strength", 0.3, [0.0, 1000.0], Origin::Program, || {
        say!("What each point of strength adds to that.", "力量每一点给拳头再加多少点。")
    }),
];

/// [`FIGHTING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fighting {
    /// For cuts, thrusts and what is blunt.
    pub soak: [f32; 3],
    pub reduces: [f32; 3],
    /// What both are multiplied by for a weapon that gets through armor better.
    pub extra: [f32; 2],
    pub interrupts: f32,
    pub interrupts_online: f32,
    pub thick: f32,
    pub from: f32,
    pub until: f32,
    /// Between which shares of a strike friends stop it.
    pub friend: [f32; 2],
    pub crush_through: f32,
    pub not_in_the_air: bool,
    pub power_strike: f32,
    pub speed_power: f32,
    pub by_strength: f32,
    pub unskilled: f32,
    pub by_proficiency: f32,
    pub fist: f32,
    pub fist_by_strength: f32,
    pub kick: f32,
    pub kick_range: f32,
    pub kick_again: f32,
    pub prop: [f32; 2],
    pub prop_until_over: f32,
    /// What is left for a prop of the damage of a missile, and of something that is good against shields.
    pub to_props: [f32; 2],
}

impl Fighting {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            soak: ["fight.soak_cut", "fight.soak_pierce", "fight.soak_blunt"].map(number),
            reduces: ["fight.reduces_cut", "fight.reduces_pierce", "fight.reduces_blunt"]
                .map(number),
            extra: ["fight.extra_soak", "fight.extra_reduces"].map(number),
            interrupts: number("fight.interrupts"),
            interrupts_online: number("fight.interrupts_online"),
            thick: number("fight.thick"),
            from: number("fight.from"),
            until: number("fight.until"),
            friend: ["fight.friend_from", "fight.friend_until"].map(number),
            crush_through: number("fight.crush_through"),
            not_in_the_air: parameters.is_on("fight.not_in_the_air"),
            power_strike: number("fight.power_strike"),
            speed_power: number("fight.speed_power"),
            by_strength: number("fight.strength"),
            unskilled: number("fight.unskilled"),
            by_proficiency: number("fight.proficiency"),
            fist: number("fight.fist"),
            fist_by_strength: number("fight.fist_by_strength"),
            kick: number("fight.kick"),
            kick_range: number("fight.kick_range"),
            kick_again: number("fight.kick_again"),
            prop: [number("fight.prop_from"), number("fight.prop_until")],
            prop_until_over: number("fight.prop_until_over"),
            to_props: ["fight.prop_by_missile", "fight.prop_by_bonus"].map(number),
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
    Spear,
    Musket,
    TwoHanded,
    Polearm,
    /// From a horse, with one hand and with something long.
    Mounted,
    MountedLong,
}

const GRIPS: [Grip; 9] = [
    Grip::Fist,
    Grip::OneHanded,
    Grip::Lance,
    Grip::Spear,
    Grip::Musket,
    Grip::TwoHanded,
    Grip::Polearm,
    Grip::Mounted,
    Grip::MountedLong,
];

/// The numbers of the movements of a strike.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Strike {
    pub ready: Option<u16>,
    pub release: Option<u16>,
    pub blocked: Option<u16>,
    pub parried: Option<u16>,
}

/// Those of something that is held up: how it is raised, how it stays there, and what it does when it holds something off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Parry {
    begins: Option<u16>,
    keeps: Option<u16>,
    pub parries: [Option<u16>; 3],
}

impl Parry {
    fn has(&self, action: Option<u16>) -> bool {
        let [usual, second, heavy] = self.parries;
        action.is_some() && [self.begins, self.keeps, usual, second, heavy].contains(&action)
    }
}

/// Metres that somebody may have gone since the one saw him who strikes.
pub(crate) const LATE: f32 = 4.0;

/// All movements of a fight, found once by their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blows {
    strikes: [[Strike; 4]; GRIPS.len()],
    /// By the way that somebody strikes whom they are against.
    parries: [[Parry; 4]; GRIPS.len()],
    shield: Parry,
    pub(crate) shots: [Shot; 9],
    pub(crate) loads: shoot::Loads,
    /// What an enemy does to somebody who aims and runs into him.
    pub(crate) bumped: Option<u16>,
    pub(crate) reactions: Reactions,
}

impl Blows {
    pub fn new(actions: &Actions) -> Self {
        let strike = |grip: Grip, way: Way| {
            let name = match (grip, way) {
                (Grip::Fist, Way::Thrust) => "direct_fist".to_owned(),
                (Grip::Fist, Way::Right) => "swingright_fist".into(),
                (Grip::Fist, Way::Left) => "swingleft_fist".into(),
                (Grip::Fist, Way::Over) => "uppercut_fist".into(),
                (Grip::Lance, _) => "thrust_onehanded_lance".into(),
                (Grip::Spear, _) => "overswing_spear".into(),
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
                        Grip::Musket => "musket",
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
            // What comes from the right of the one is on the left of the other.
            let way = ["forward", "left", "right", "up"][way as usize];
            parry(match (grip, way) {
                (Grip::Fist, _) => "defend_fist".into(),
                (Grip::TwoHanded, "forward") => "defend_forward_greatsword".into(),
                (Grip::TwoHanded, way) => format!("defend_{way}_twohanded"),
                (Grip::Polearm, way) => format!("defend_{way}_staff"),
                (_, way) => format!("defend_{way}_onehanded"),
            })
        };
        Self {
            strikes: GRIPS.map(|grip| Way::ALL.map(|way| strike(grip, way))),
            parries: GRIPS.map(|grip| Way::ALL.map(|way| parry_with(grip, way))),
            shield: parry("defend_shield".into()),
            shots: shoot::shots(actions),
            loads: shoot::Loads::new(actions),
            bumped: actions.find("strike_chest_front_stop"),
            reactions: Reactions::new(actions),
        }
    }

    /// The movements of a strike, as [`crate::Doing`] has it.
    pub(crate) fn strike(&self, grip: u8, way: Way) -> Strike {
        self.strikes.get(usize::from(grip)).map_or_else(Strike::default, |own| own[way as usize])
    }

    /// The movements of what somebody holds up, as [`crate::Doing`] has it.
    pub(crate) fn guard(&self, guard: Option<(Guard, u8)>) -> Parry {
        match guard {
            None => Parry::default(),
            Some((Guard::Shield, _)) => self.shield,
            Some((Guard::Hands, _)) => self.parries[Grip::Fist as usize][0],
            Some((Guard::Against(way), grip)) => self.parries[usize::from(grip)][way as usize],
        }
    }
}

/// How a weapon strikes this way, by the bits `itcf_` that let it. What needs both hands does not go with something in the
/// left one. Nothing if it cannot do that.
fn grip(kind: Option<&ItemKind>, way: Way, left_hand: bool, rides: bool) -> Option<Grip> {
    let Some(kind) = kind else { return Some(Grip::Fist) };
    let can = |bits: u64| kind.capabilities & bits != 0;
    if rides {
        let long = can(0x10_0000_0000_0000);
        let aside = if long { Grip::MountedLong } else { Grip::Mounted };
        return match way {
            Way::Right => can(0x80_0000).then_some(aside),
            Way::Left => can(0x100_0000).then_some(aside),
            Way::Thrust if can(0x1) => Some(Grip::Mounted),
            Way::Thrust => can(0x400_0000).then_some(Grip::Lance),
            Way::Over => can(0x2).then_some(Grip::OneHanded),
        };
    }
    let bit = [0x1, 0x4, 0x8, 0x2][way as usize];
    let (spear, musket) = match way {
        Way::Thrust => (can(0x400_0000).then_some(Grip::Lance), can(0x80_0000_0000_0000)),
        Way::Over => {
            let free = !left_hand && kind.stabs_down();
            (free.then_some(Grip::Spear), can(0x40_0000_0000_0000))
        }
        _ => (None, false),
    };
    let both = |bits: u64, grip: Grip| (!left_hand && can(bits)).then_some(grip);
    both(bit << 4, Grip::TwoHanded)
        .or(both(bit << 8, Grip::Polearm))
        .or(can(bit).then_some(Grip::OneHanded))
        .or(spear)
        .or(musket.then_some(Grip::Musket))
}

/// How a weapon is held up against others. One that can do so against strikes from the front can do so against all.
fn guard_grip(kind: &ItemKind) -> Option<Grip> {
    let can = |bits: u64| kind.capabilities & bits != 0;
    match () {
        () if can(0x100_0000_0000) => Some(Grip::OneHanded),
        () if can(0x1000_0000_0000) => Some(Grip::TwoHanded),
        () => can(0x1_0000_0000_0000).then_some(Grip::Polearm),
    }
}

/// The body of people, to find out whom a weapon touches.
#[derive(Clone, Debug)]
pub struct Figure {
    pub skeleton: Skeleton,
    pub clips: Arc<Clips>,
    pub capsules: Vec<Capsule>,
    /// The bones that carry what the left and the right hand hold. Whoever strikes without a weapon does it with them.
    pub items: [usize; 2],
    /// The foot that kicks.
    pub foot: Option<usize>,
    /// The head, from which he looks around.
    pub head: Option<usize>,
}

impl PartialEq for Figure {
    /// Two are the same if weapons hit them in the same way.
    fn eq(&self, other: &Self) -> bool {
        (self.items, &self.capsules) == (other.items, &other.capsules)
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
    /// Where it goes: where the weapon goes, or what has flown at him. One metre long.
    pub along: Vec3,
    pub bone: usize,
    /// What it does if nothing holds it off.
    pub beyond: f32,
    /// What he holds up in its way: a shield or a weapon.
    pub met: Defence,
    /// That holds it off.
    pub blocked: bool,
    /// It is a missile that can go through a shield.
    pub pierces: bool,
    pub how: How,
}

/// What a blow is besides, as far as it decides what comes of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct How {
    /// It comes from a lance under an arm, or from a horse that runs into somebody.
    pub charges: bool,
    pub kick: bool,
    /// He has fallen from somewhere.
    pub falls: bool,
    /// It has gone through what he held up.
    pub crushed: bool,
    /// What stops it, how much more of the time of whoever struck that costs, and whether it throws back whoever holds it
    /// off.
    pub stops: Stops,
    pub off_balance: f32,
    pub heavy: bool,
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

/// A strike at the moment that it meets somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub by: AgentId,
    pub to: AgentId,
    pub way: Way,
    /// How fast the weapon and the other one meet, as a share of how fast the strike is by itself: [`damage::pace`]. It is
    /// 1 if both of them stand still.
    pub pace: f32,
    /// What is left of it: 1 at first, and less once it has gone through something.
    pub left: f32,
    /// Seconds for which it was held after it was ready.
    pub held: f32,
}

impl Swing {
    /// A strike in its full course, by somebody who stands still.
    pub fn plain(by: AgentId, to: AgentId, way: Way) -> Self {
        Self { by, to, way, pace: 1.0, left: 1.0, held: 0.0 }
    }
}

/// Which of the proficiencies counts for a weapon, by `wpt_`. One that is made for two hands is held with one if there is
/// something in the other.
pub(crate) fn proficiency(what: ItemType, left_hand: bool) -> Option<usize> {
    Some(match what {
        ItemType::OneHanded => 0,
        ItemType::TwoHanded => usize::from(!left_hand),
        ItemType::Polearm => 2,
        ItemType::Bow => 3,
        ItemType::Crossbow => 4,
        ItemType::Thrown => 5,
        ItemType::Pistol | ItemType::Musket => 6,
        _ => return None,
    })
}

impl Mission {
    /// Which of the proficiencies of somebody counts for a weapon, by `wpt_`.
    pub fn proficiency_for(&self, id: AgentId, weapon: Item) -> Option<usize> {
        proficiency(weapon.of(&self.rules.items)?.what, self.has_left(id))
    }
}

/// What a strike does to somebody without armor: the usual rule for [`crate::Laws`].
pub(crate) fn hardness(mission: &Mission, swing: &Swing) -> (f32, Hurts) {
    let weapon = mission.held(swing.by);
    let kind = weapon.and_then(|item| item.of(&mission.rules.items));
    let spear = kind.is_some_and(ItemKind::stabs_down);
    let edge = weapon.map(|own| own.damage(&mission.rules.items, damage::stabs(swing.way, spear)));
    let stroke = Stroke {
        weapon: edge.map(|edge| (edge.points as f32, mission.skill(swing.by))),
        strength: mission.agents.able[swing.by].strength,
        way: swing.way,
        spear,
        left: swing.left,
        held: swing.held,
        pace: swing.pace,
        factor: mission.agents.factors[swing.by].damage,
    };
    (damage::strike(&mission.fighting, &stroke), edge.map_or(Hurts::Blunt, |edge| edge.hurts))
}

impl Mission {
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

    /// What somebody can do with the weapon in his hand.
    pub(crate) fn skill(&self, id: AgentId) -> Skill {
        let (able, kinds) = (&self.agents.able[id], &self.rules.items);
        let kind = self.held(id).and_then(|item| item.of(kinds));
        let (what, both) =
            kind.map_or_else(Default::default, |kind| (kind.what, kind.has(itp::TWO_HANDED)));
        let (left, rides) = (self.has_left(id), self.agents.riding[id].horse.is_some());
        let practised = proficiency(what, left).map_or(0, |which| able.proficiencies[which]);
        Skill {
            strength: able.strength,
            proficiency: practised.max(0),
            power_strike: able.power_strike.max(0),
            grip: damage::one_handed(what, both, left || rides),
        }
    }

    /// What somebody has in his left hand.
    fn left_hand(&self, id: AgentId) -> Option<Item> {
        let gear = &self.agents.gear[id];
        gear.held[1].and_then(|place| *gear.items.get(usize::from(place))?)
    }

    /// Whether somebody has anything in his left hand.
    pub(crate) fn has_left(&self, id: AgentId) -> bool {
        self.left_hand(id).is_some()
    }

    /// The armor at a bone: that of the head, of the legs, or of the rest of the body.
    pub fn armor(&self, id: AgentId, bone: usize) -> f32 {
        let (gear, kinds) = (&self.agents.gear[id], &self.rules.items);
        let (worn, cover) = match self.agents.kinds[id] {
            Kind::Horse => (&gear.items[8..9], Cover::Body),
            Kind::Human => (&gear.items[4..8], Cover::of(bone)),
        };
        worn.iter().flatten().map(|item| item.armor(kinds, cover) as f32).sum()
    }

    /// What a hit costs somebody at a bone, by the numbers that he gets next by chance. `with` is what he is hit with, if
    /// it is a thing.
    pub fn hurts(
        &mut self,
        to: AgentId,
        bone: usize,
        hit: (f32, Hurts),
        with: Option<Item>,
    ) -> f32 {
        self.hurts_more(to, bone, hit, with, 0.0)
    }

    /// The same with something before him that is as good as so much more armor.
    pub(crate) fn hurts_more(
        &mut self,
        to: AgentId,
        bone: usize,
        (hit, hurts): (f32, Hurts),
        with: Option<Item>,
        more: f32,
    ) -> f32 {
        let armor = self.armor(to, bone) + more;
        self.hurts_behind(to, bone, (hit, hurts), with, armor)
    }

    /// The same for somebody who has so much armor there.
    pub(crate) fn hurts_behind(
        &mut self,
        to: AgentId,
        bone: usize,
        (hit, hurts): (f32, Hurts),
        with: Option<Item>,
        armor: f32,
    ) -> f32 {
        let (rules, kind) = (&self.fighting, with.and_then(|item| item.of(&self.rules.items)));
        let deep = kind.is_some_and(|kind| kind.has(itp::EXTRA_PENETRATION));
        let [soaks, reduces] = if deep { rules.extra } else { [1.0; 2] };
        let which = hurts as usize;
        let factors = [rules.soak[which] * soaks, rules.reduces[which] * reduces];
        let mut chance = self.chance(to);
        let left = damage::behind_armor(hit, armor, factors, &mut || chance.draw());
        let is_horse = self.agents.kinds[to] == Kind::Horse;
        let flies = kind.is_some_and(|kind| kind.what.is_ranged());
        self.keep_chance(to, chance);
        damage::at_bone(left, bone, is_horse, flies) * self.eased(to)
    }

    /// The share of what it costs somebody that is left, as the player has chosen it for himself and for his party. What
    /// happens to a horse happens to its rider.
    pub fn eased(&self, id: AgentId) -> f32 {
        let who = self.agents.riding[id].rider.unwrap_or(id);
        let party = self.player.map(|player| self.agents.origins[player].party);
        match party {
            _ if self.online => 1.0,
            _ if self.player == Some(who) => self.eases.player,
            Some(party) if self.agents.origins[who].party == party => self.eases.party,
            _ => 1.0,
        }
    }

    /// The ways in which somebody can strike with what he holds.
    pub fn ways(&self, id: AgentId) -> Vec<Way> {
        Way::ALL.into_iter().filter(|way| self.grip(id, *way).is_some()).collect()
    }

    /// How somebody strikes this way with what he holds, if there are movements for it.
    fn grip(&self, id: AgentId, way: Way) -> Option<u8> {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        let rides = self.agents.riding[id].horse.is_some();
        let grip = grip(kind, way, self.has_left(id), rides)? as u8;
        self.rules.blows.strike(grip, way).ready.map(|_| grip)
    }

    /// How fast somebody is with what he has in his right hand.
    pub(crate) fn weapon_speed(&self, id: AgentId) -> f32 {
        self.held(id).map_or(1.0, |item| self.handling(id, item))
    }

    /// How fast he is with what he holds up: his shield, or else his weapon.
    pub(crate) fn guard_speed(&self, id: AgentId) -> f32 {
        let item = self.left_hand(id).or(self.held(id));
        item.map_or(1.0, |item| self.handling(id, item))
    }

    pub(crate) fn handling(&self, id: AgentId, item: Item) -> f32 {
        let (able, kinds) = (&self.agents.able[id], &self.rules.items);
        let Some(kind) = item.of(kinds) else { return 1.0 };
        let left = self.has_left(id);
        let practised = proficiency(kind.what, left).map_or(0, |which| able.proficiencies[which]);
        // What makes others slower does not make the player slower.
        let least = if self.player == Some(id) { 2 } else { 0 };
        melee::speed(&Handling {
            what: kind.what,
            speed: item.speed(kinds),
            two_handed: kind.has(itp::TWO_HANDED),
            proficiency: practised.max(0),
            shield: able.shield.max(0),
            other_hand: left || self.agents.riding[id].horse.is_some(),
            tempo: self.tempo.clamp(least, 4),
        })
    }

    /// What somebody holds up that holds something off by now, and how far its movement is if he is still raising it.
    pub(crate) fn guard(&self, id: AgentId) -> Option<(Guard, Option<f32>)> {
        let doing = &self.agents.doing[id];
        let (guard, _) = doing.guard?;
        let item = self.left_hand(id).or(self.held(id)).filter(|_| guard != Guard::Hands);
        let speed = item.map(|item| item.speed(&self.rules.items));
        if doing.guards_for < melee::guards_after(speed) {
            return None;
        }
        let upper = &doing.channels[1];
        let begins = self.rules.blows.guard(doing.guard).begins;
        let raises = upper.action().is_some() && upper.action() == begins;
        Some((guard, raises.then_some(upper.progress)))
    }

    /// Lets everybody begin, hold, release and end strikes and parries as he wants to.
    pub(crate) fn fight(&mut self, who: &[AgentId], seconds: f32) {
        for &id in who {
            let seconds = seconds * self.agents.pace(id);
            // Nobody strikes while he gets on or off.
            if self.is_stunned(id) || self.is_mounting(id) {
                self.stun(id);
            }
            if self.hold_up(id, seconds) {
                continue;
            }
            let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
            let rides = self.agents.riding[id].horse.is_some();
            match kind.and_then(|kind| shoot::shot(kind, rides)) {
                Some(which) => self.draw_and_shoot(id, which),
                None => self.go_on_with_strike(id, seconds),
            }
        }
    }

    /// Whether anything changes now with what somebody does with his hands. It does not for whoever does nothing and wants
    /// nothing, whose strike or shot is not ready yet, and who lets one go on.
    pub(crate) fn changes_hands(&self, id: AgentId, control: &Control) -> bool {
        let (agents, doing) = (&self.agents, &self.agents.doing[id]);
        let alive = agents.there[id] && agents.is_alive(id);
        if !alive || agents.kinds[id] == Kind::Horse {
            return false;
        }
        if self.is_stunned(id)
            || self.is_mounting(id)
            || control.parry.is_some()
            || doing.guard.is_some()
            || doing.wants_guard != 0.0
        {
            return true;
        }
        let upper = &doing.channels[1];
        let is_idle = upper.action().is_none();
        if doing.attack == Attack::None && control.attack.is_none() {
            // Something may have to be loaded, whatever it is.
            let gear = &agents.gear[id];
            let held = gear.held[0].and_then(|place| gear.items.get(usize::from(place)));
            let is_empty = held.copied().flatten().is_some_and(|item| item.is_empty);
            if !is_empty {
                return is_idle && doing.direction != -1;
            }
        }
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        let rides = agents.riding[id].horse.is_some();
        if let Some(which) = kind.and_then(|kind| shoot::shot(kind, rides)) {
            return self.changes_shot(id, which, control.attack.is_some());
        }
        match (doing.attack, doing.strikes) {
            (Attack::Readying, Some((way, _))) => {
                let since = (self.time - doing.chosen_at) as f32;
                let goes = melee::readies(way, control.attack, upper.progress, since);
                goes != Readies::GoesOn
            }
            (Attack::Releasing, Some((way, grip))) => {
                let release = self.rules.blows.strike(grip, way).release;
                upper.action() != release || upper.progress > melee::READY
            }
            _ => {
                let wants = control.attack.filter(|_| self.time >= doing.recovers);
                let begins = |way: Way| {
                    let ready = |grip| self.rules.blows.strike(grip, way).ready;
                    let ready = self.grip(id, way).and_then(ready);
                    upper.would_start(&self.rules.actions, ready)
                };
                let is_over = (doing.attack, doing.direction) == (Attack::None, -1);
                wants.is_some_and(begins) || is_idle && !is_over
            }
        }
    }

    /// Lets somebody hold up his shield or his weapon for as long as he wants to, and half a second longer. False if he
    /// does not.
    fn hold_up(&mut self, id: AgentId, seconds: f32) -> bool {
        let control = self.agents.controls[id];
        let doing = &mut self.agents.doing[id];
        doing.wants_guard = if control.parry.is_some() { doing.wants_guard + seconds } else { 0.0 };
        match (control.parry, doing.guard) {
            (None, None) => return false,
            (None, Some(_)) => {
                doing.lets_go += seconds;
                let strikes = control.attack.is_some() && self.time >= doing.recovers;
                if doing.lets_go >= LETS_GO || strikes {
                    let own = self.rules.blows.guard(doing.guard);
                    if own.has(doing.channels[1].action()) {
                        doing.channels[1].stop();
                    }
                    doing.end_guard();
                    return false;
                }
            }
            (Some(way), None) => {
                let Some(guard) = self.can_guard(id, way) else { return false };
                self.raise(id, guard);
            }
            (Some(way), Some((guard, grip))) => {
                // Where it is against is soon as it is, until he lets go of it. Once he wants it anew, it is another one.
                let again = std::mem::take(&mut doing.lets_go) > 0.0;
                let turns = matches!(guard, Guard::Against(own) if own != way);
                if again || turns && doing.guards_for < TURNS {
                    let guard = if turns { Guard::Against(way) } else { guard };
                    self.raise(id, (guard, grip));
                }
            }
        }
        let doing = &mut self.agents.doing[id];
        doing.guards_for += seconds;
        // Whatever it has done to hold something off is over.
        if doing.channels[1].action().is_none() {
            self.begin(id, 1, self.rules.blows.guard(self.agents.doing[id].guard).keeps);
        }
        true
    }

    /// What somebody would hold up against a strike that comes this way, if he can do so now.
    fn can_guard(&self, id: AgentId, way: Way) -> Option<(Guard, u8)> {
        let doing = &self.agents.doing[id];
        let (shield, weapon) = (self.shield(id), self.held(id));
        let kind = |item: Option<Item>| item.and_then(|own| own.of(&self.rules.items));
        if doing.attack == Attack::Releasing {
            // A strike on its way turns into a guard only early on, and more slowly with something unbalanced.
            let item = self.left_hand(id).or(weapon);
            let is_slow = kind(item).is_some_and(|kind| kind.has(itp::UNBALANCED));
            let speed = item.map_or(100, |own| own.speed(&self.rules.items)).max(1) as f32;
            let waits = is_slow && doing.wants_guard < 8.0 / speed;
            if self.online || waits || doing.has_hit || doing.channels[1].progress >= 0.5 {
                return None;
            }
        }
        // Whoever has been hit, or takes something into his hands, does that first.
        let running = doing.channels[1].action().and_then(|own| self.rules.actions.get(own));
        if running.is_some_and(|own| own.master.priority() >= BUSY) {
            return None;
        }
        if shield.is_some() {
            return Some((Guard::Shield, 0));
        }
        match kind(weapon) {
            None => Some((Guard::Hands, 0)),
            Some(kind) if shoot::shot(kind, false).is_some() => None,
            Some(kind) => guard_grip(kind).map(|grip| (Guard::Against(way), grip as u8)),
        }
    }

    /// Holds something up from now on, whatever he was about to do with it.
    fn raise(&mut self, id: AgentId, guard: (Guard, u8)) {
        let own = self.rules.blows.guard(Some(guard));
        let Some(action) = own.keeps.or(own.begins) else { return };
        let start = crate::Start { forced: true, ..self.start(id, action) };
        let doing = &mut self.agents.doing[id];
        doing.channels[1].start(&self.rules.actions, action, &start);
        (doing.attack, doing.strikes, doing.guard) = (Attack::None, None, Some(guard));
        (doing.guards_for, doing.lets_go) = (0.0, 0.0);
        (doing.defence, doing.direction) = match guard.0 {
            Guard::Shield => (Defence::Blocking, 5),
            Guard::Hands => (Defence::Parrying, 5),
            Guard::Against(way) => (Defence::Parrying, way as i32),
        };
    }

    /// Lets somebody go on with his strike, or begin one.
    fn go_on_with_strike(&mut self, id: AgentId, seconds: f32) {
        let wants = self.agents.controls[id].attack;
        let doing = &mut self.agents.doing[id];
        let (action, progress) = (doing.channels[1].action(), doing.channels[1].progress);
        match (doing.attack, doing.strikes) {
            (Attack::Readying, Some((way, grip))) => {
                let since = (self.time - doing.chosen_at) as f32;
                let release = self.rules.blows.strike(grip, way).release;
                match melee::readies(way, wants, progress, since) {
                    Readies::GoesOn => (),
                    Readies::Holds => doing.held += seconds,
                    Readies::Turns(way) => _ = self.ready(id, way),
                    Readies::LetsGo => {
                        let goes = self.begin(id, 1, release);
                        self.agents.doing[id].attack =
                            if goes { Attack::Releasing } else { Attack::None };
                    }
                }
                return;
            }
            (Attack::Releasing, Some((way, grip))) => {
                // Behind it comes its end, which another strike does not have to wait for.
                if action == self.rules.blows.strike(grip, way).release && progress <= melee::READY
                {
                    return;
                }
                doing.attack = Attack::AfterRelease;
            }
            _ => (),
        }
        let in_the_air = self.fighting.not_in_the_air && self.agents.bodies[id].lifts.is_some();
        let can = self.time >= self.agents.doing[id].recovers && !in_the_air;
        if wants.filter(|_| can).is_some_and(|way| self.ready(id, way)) {
            return;
        }
        let doing = &mut self.agents.doing[id];
        if doing.channels[1].action().is_none() {
            (doing.attack, doing.direction) = (Attack::None, -1);
        }
    }

    /// Readies a strike. False if he cannot do that with what he holds, or if he does something more important.
    fn ready(&mut self, id: AgentId, way: Way) -> bool {
        let Some(grip) = self.grip(id, way) else { return false };
        if !self.begin(id, 1, self.rules.blows.strike(grip, way).ready) {
            return false;
        }
        let doing = &mut self.agents.doing[id];
        (doing.attack, doing.direction) = (Attack::Readying, way as i32);
        (doing.strikes, doing.chosen_at) = (Some((way, grip)), self.time);
        (doing.held, doing.left) = (0.0, 1.0);
        (doing.has_hit, doing.through_horse, doing.blade) = (false, false, None);
        doing.begun = doing.begun.wrapping_add(1);
        true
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
}
