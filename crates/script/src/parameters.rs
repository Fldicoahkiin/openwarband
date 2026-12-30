//! Rules of the engine that modules, plugins and players can change.

use openwarband_table::{Origin, Parameter, Parameters, say};

pub static PARAMETERS: [Parameter; 9] = [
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
}

impl Rules {
    /// Takes them from a list that has [`PARAMETERS`].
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
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::of(&Parameters::of(&PARAMETERS))
    }
}
