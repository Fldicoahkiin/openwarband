//! Rules of the engine that modules, plugins and players can change.

use crate::levels::HIGHEST;
use openwarband_table::{Origin, Parameter, Parameters, say};

pub static PARAMETERS: [Parameter; 13] = [
    Parameter::whole("troop.health", 35.0, [1.0, 10000.0], Origin::Measured, || {
        say!(
            "Health of somebody without any strength or skill. Each point of strength adds one.",
            "没有任何力量和技能时的生命值。每点力量加一。"
        )
    }),
    Parameter::whole("troop.health_strength", 50.0, [0.0, 10000.0], Origin::Measured, || {
        say!("Strength beyond this adds no more health.", "力量超过这个数，生命值不再增加。")
    }),
    Parameter::whole(
        "troop.health_by_ironflesh",
        2.0,
        [0.0, 1000.0],
        Origin::File("skills.txt", "skl_ironflesh"),
        || say!("What each level of ironflesh adds to it.", "铁骨每一级加多少生命值。"),
    ),
    Parameter::whole("troop.baggage", 30.0, [0.0, 1000.0], Origin::Measured, || {
        say!("Places for baggage without any skill.", "没有技能时随身能放多少格物品。")
    }),
    Parameter::whole(
        "troop.baggage_by_skill",
        6.0,
        [0.0, 100.0],
        Origin::File("skills.txt", "skl_inventory_management"),
        || say!("What each level of inventory management adds to it.", "物品管理每一级加多少格。"),
    ),
    Parameter::whole(
        "troop.proficiency",
        60.0,
        [0.0, 1000.0],
        Origin::File("skills.txt", "skl_weapon_master"),
        || {
            say!(
                "How far a proficiency can rise without weapon master.",
                "没有武器掌握时，熟练度最高能升到多少。"
            )
        },
    ),
    Parameter::whole(
        "troop.proficiency_by_skill",
        40.0,
        [0.0, 1000.0],
        Origin::File("skills.txt", "skl_weapon_master"),
        || say!("What each level of weapon master adds to it.", "武器掌握每一级加多少。"),
    ),
    Parameter::whole("troop.experience", 100.0, [1.0, 1e6], Origin::Engine, || {
        say!(
            "Hundredths of the experience that levels need, for all of them at once.",
            "所有等级要的经验一起按百分之多少算。"
        )
    }),
    Parameter::whole(
        "troop.attributes_by_level",
        1.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "attribute_points_per_level"),
        || {
            say!(
                "Points for attributes that a hero gets with each level.",
                "英雄每升一级得几点属性点。"
            )
        },
    ),
    Parameter::whole(
        "troop.skills_by_level",
        1.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "skill_points_per_level"),
        || say!("The same for skills.", "得几点技能点。"),
    ),
    Parameter::whole(
        "troop.proficiencies_by_level",
        10.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "weapon_points_per_level"),
        || say!("The same for proficiencies.", "得几点熟练度。"),
    ),
    Parameter::whole(
        "troop.wounded_hero",
        15.0,
        [0.0, 100.0],
        Origin::File("module.ini", "hero_wounded_treshold"),
        || {
            say!(
                "Hundredths of health below which a companion or a lord counts as wounded.",
                "同伴和领主的生命低于百分之多少算受伤。"
            )
        },
    ),
    Parameter::whole(
        "troop.wounded_player",
        5.0,
        [0.0, 100.0],
        Origin::File("module.ini", "player_wounded_treshold"),
        || say!("The same for the player.", "玩家低于百分之多少算受伤。"),
    ),
];

/// Makes a parameter for each level behind the first one, and the list of their names.
macro_rules! levels {
    ($($level:literal $experience:literal,)*) => {
        pub static LEVELS: [Parameter; 62] = [$(
            Parameter::whole(
                concat!("level.", $level),
                $experience as f64,
                [0.0, 1e15],
                Origin::Measured,
                || say!("The experience that this level needs.", "升到这一级要多少经验。"),
            ),
        )*];

        const LEVEL_NAMES: [&str; 62] = [$(concat!("level.", $level),)*];
    };
}

levels! {
    2 600,
    3 1_360,
    4 2_296,
    5 3_426,
    6 4_768,
    7 6_345,
    8 8_179,
    9 10_297,
    10 13_010,
    11 16_161,
    12 19_806,
    13 24_007,
    14 28_832,
    15 34_362,
    16 40_682,
    17 47_892,
    18 56_103,
    19 65_441,
    20 77_233,
    21 90_809,
    22 106_425,
    23 124_371,
    24 144_981,
    25 168_636,
    26 195_769,
    27 226_879,
    28 262_533,
    29 303_381,
    30 350_164,
    31 412_091,
    32 484_440,
    33 568_947,
    34 667_638,
    35 782_877,
    36 917_424,
    37 1_074_494,
    38 1_257_843,
    39 1_471_851,
    40 1_721_626,
    41 2_070_551,
    42 2_489_361,
    43 2_992_033,
    44 3_595_340,
    45 4_319_408,
    46 5_188_389,
    47 6_231_267,
    48 7_482_821,
    49 8_984_785,
    50 11_236_531,
    51 14_051_314,
    52 17_569_892,
    53 21_968_216,
    54 27_466_220,
    55 34_338_824,
    56 42_929_680,
    57 53_668_348,
    58 67_091_784,
    59 83_871_184,
    60 160_204_608,
    61 320_304_608,
    62 644_046_016,
    63 2_050_460_032,
}

/// The present values, as scripts use them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub health: i64,
    pub health_strength: i64,
    pub health_by_ironflesh: i64,
    pub baggage: i64,
    pub baggage_by_skill: i64,
    pub proficiency: i64,
    pub proficiency_by_skill: i64,
    pub wounded_hero: i64,
    pub wounded_player: i64,
    /// Hundredths of [`Self::boundaries`].
    pub experience: i64,
    /// Attributes, skills and proficiencies.
    pub points_by_level: [i64; 3],
    /// The experience that each level needs, from the first one on.
    pub boundaries: [i64; HIGHEST as usize],
}

impl Rules {
    /// Takes them from a list that has [`PARAMETERS`] and [`LEVELS`].
    pub fn of(parameters: &Parameters) -> Self {
        let whole = |name| parameters.value(name) as i64;
        Self {
            health: whole("troop.health"),
            health_strength: whole("troop.health_strength"),
            health_by_ironflesh: whole("troop.health_by_ironflesh"),
            baggage: whole("troop.baggage"),
            baggage_by_skill: whole("troop.baggage_by_skill"),
            proficiency: whole("troop.proficiency"),
            proficiency_by_skill: whole("troop.proficiency_by_skill"),
            wounded_hero: whole("troop.wounded_hero"),
            wounded_player: whole("troop.wounded_player"),
            experience: whole("troop.experience"),
            points_by_level: [
                "troop.attributes_by_level",
                "troop.skills_by_level",
                "troop.proficiencies_by_level",
            ]
            .map(whole),
            boundaries: std::array::from_fn(|at| {
                at.checked_sub(1).map_or(0, |at| whole(LEVEL_NAMES[at]))
            }),
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        let mut parameters = Parameters::of(&PARAMETERS);
        parameters.add(&LEVELS);
        Self::of(&parameters)
    }
}
