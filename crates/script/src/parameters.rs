//! Rules of the engine that modules, plugins and players can change.

use crate::levels::HIGHEST;
use openwarband_table::{Origin, Parameter, Parameters, say};

pub static PARAMETERS: [Parameter; 39] = [
    Parameter::whole("troop.health", 35.0, [1.0, 10000.0], Origin::Program, || {
        say!(
            "Health of somebody without any strength or skill. Each point of strength adds one.",
            "没有任何力量和技能时的生命值。每点力量加一。"
        )
    }),
    Parameter::whole("troop.health_strength", 50.0, [0.0, 10000.0], Origin::Measured, || {
        say!("Strength beyond this adds no more health.", "力量超过这个数，生命值不再增加。")
    }),
    Parameter::number(
        "troop.experience_of_player",
        2.0,
        [1.0, 10.0],
        Origin::File("module.ini", "player_xp_multiplier"),
        || {
            say!(
                "What the experience of the player for bringing down an enemy is multiplied by.",
                "玩家打倒敌人得到的经验乘多少。"
            )
        },
    ),
    Parameter::number(
        "troop.experience_of_heroes",
        2.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "hero_xp_multiplier"),
        || say!("The same for other heroes.", "其他英雄的乘多少。"),
    ),
    Parameter::number(
        "troop.experience_of_soldiers",
        3.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "regulars_xp_multiplier"),
        || say!("The same for ordinary soldiers.", "普通士兵的乘多少。"),
    ),
    Parameter::whole(
        "troop.health_by_ironflesh",
        2.0,
        [0.0, 1000.0],
        Origin::File("skills.txt", "skl_ironflesh"),
        || say!("What each level of ironflesh adds to it.", "铁骨每一级加多少生命值。"),
    ),
    Parameter::whole("troop.baggage", 30.0, [0.0, 1000.0], Origin::Program, || {
        say!("Places for baggage without any skill.", "没有技能时随身能放多少格物品。")
    }),
    Parameter::whole("troop.baggage_of_soldiers", 90.0, [0.0, 1000.0], Origin::Program, || {
        say!("Places for baggage of a troop that is no hero.", "不是英雄的兵种随身能放多少格物品。")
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
    Parameter::whole("troop.first_attributes", 4.0, [0.0, 1000.0], Origin::Program, || {
        say!(
            "Points for attributes that a new character has. For skills he has as many as his intelligence.",
            "新人物有几点属性点。技能点和他的智力一样多。"
        )
    }),
    Parameter::whole("troop.first_proficiencies", 10.0, [0.0, 1000.0], Origin::Program, || {
        say!("Weapon points that a new character has.", "新人物有几点武器点。")
    }),
    Parameter::whole(
        "troop.attribute_by_skill",
        3.0,
        [1.0, 1000.0],
        Origin::File("ui.csv", "ui_explanation_strength"),
        || {
            say!(
                "How much of its attribute each level of a skill needs, where points are spent.",
                "用技能点加技能时，每一级要有几点对应的属性。"
            )
        },
    ),
    Parameter::whole(
        "troop.skills_by_intelligence",
        1.0,
        [0.0, 1000.0],
        Origin::File("ui.csv", "ui_explanation_intelligence"),
        || {
            say!(
                "Points for skills that come with a point spent on intelligence.",
                "用属性点加一点智力，另外得几点技能点。"
            )
        },
    ),
    Parameter::whole(
        "troop.proficiencies_by_agility",
        5.0,
        [0.0, 1000.0],
        Origin::File("ui.csv", "ui_explanation_agility"),
        || {
            say!(
                "Weapon points that come with a point spent on agility.",
                "用属性点加一点敏捷，另外得几点武器点。"
            )
        },
    ),
    Parameter::whole("troop.experience", 100.0, [1.0, 1e6], Origin::Engine, || {
        say!(
            "Hundredths of the experience that levels need, for all of them at once.",
            "所有等级要的经验一起按百分之多少算。"
        )
    }),
    Parameter::whole("troop.gold_teaches_least", 75.0, [0.0, 10000.0], Origin::Unknown, || {
        say!(
            "Hundredths of the gold that `add_gold_as_xp` makes into experience, at least.",
            "`add_gold_as_xp` 至少把百分之多少的钱换成经验。"
        )
    }),
    Parameter::whole("troop.gold_teaches_most", 114.0, [0.0, 10000.0], Origin::Unknown, || {
        say!("The same at most.", "最多换百分之多少。")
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
    Parameter::whole(
        "party.companions",
        20.0,
        [0.0, 1e6],
        Origin::File("module.ini", "base_companion_limit"),
        || {
            say!(
                "How many people the player's party can have before charisma and leadership add to it, if no script of the module says how many.",
                "模组没有脚本给出部队上限时，不算魅力和统御，玩家的部队能有多少人。"
            )
        },
    ),
    Parameter::whole(
        "party.companions_by_leadership",
        3.0,
        [0.0, 1e6],
        Origin::File("module.ini", "skill_leadership_bonus"),
        || say!("What each level of leadership adds to it.", "统御每一级加多少人。"),
    ),
    Parameter::whole(
        "party.prisoners_by_skill",
        5.0,
        [0.0, 1e6],
        Origin::File("module.ini", "skill_prisoner_management_bonus"),
        || {
            say!(
                "How many prisoners each level of prisoner management allows, if no script of the module says how many.",
                "模组没有脚本给出俘虏上限时，俘虏管理每一级能带多少俘虏。"
            )
        },
    ),
    Parameter::whole("party.wage", 25.0, [0.0, 1e6], Origin::Program, || {
        say!(
            "The wage of a soldier before his level adds to it, if no script of the module says it. Heroes get none.",
            "模组没有脚本给出工资时，士兵不算等级的工资。英雄不拿工资。"
        )
    }),
    Parameter::whole("party.wage_by_level", 20.0, [1.0, 1e6], Origin::Program, || {
        say!(
            "His level, multiplied by itself and divided by this, is added to the wage.",
            "工资再加上等级的平方除以这个数。"
        )
    }),
    Parameter::whole("party.join_wages", 5.0, [0.0, 1e6], Origin::Program, || {
        say!(
            "How many wages it costs to hire somebody, if no script of the module says the price.",
            "模组没有脚本给出价钱时，雇一个人要付几份工资。"
        )
    }),
    Parameter::whole("party.join", 2.0, [0.0, 1e6], Origin::Program, || {
        say!("What is added to these wages.", "在这几份工资之外再加多少。")
    }),
    Parameter::whole("party.prisoner_price", 20.0, [0.0, 1e6], Origin::Program, || {
        say!(
            "What a prisoner brings, if no script of the module says it.",
            "模组没有脚本给出价钱时，一个俘虏卖多少钱。"
        )
    }),
    Parameter::number("trade.margin", 1.25, [0.0, 1000.0], Origin::Program, || {
        say!(
            "What a merchant puts on the value of a thing, as a share of it, if no script of the module says the price.",
            "模组没有脚本给出价钱时，商人在物品价值上加几成。"
        )
    }),
    Parameter::number("trade.margin_by_skill", 0.06, [0.0, 1.0], Origin::Program, || {
        say!(
            "The share of that which each level of trade takes away.",
            "交易技能每一级让这个加价少几成。"
        )
    }),
    Parameter::number("trade.margin_selling", 1.9, [0.0, 1000.0], Origin::Program, || {
        say!(
            "How many times as large it is when the player sells.",
            "玩家卖东西时，这个加价是几倍。"
        )
    }),
    Parameter::number("trade.margin_goods", 0.25, [0.0, 1000.0], Origin::Program, || {
        say!(
            "What a merchant puts on the value of trade goods and food instead.",
            "货物和食物改用这个加价。"
        )
    }),
    Parameter::number("trade.margin_goods_by_skill", 0.01, [0.0, 1.0], Origin::Program, || {
        say!(
            "What each level of trade takes away from that.",
            "交易技能每一级从货物的加价里减去多少。"
        )
    }),
    Parameter::number("trade.margin_liked", 0.5, [0.0, 1.0], Origin::Program, || {
        say!(
            "The share of what he puts on that goes away with a faction that likes the player as much as it can.",
            "阵营对玩家的好感到顶时，加价减去几成。"
        )
    }),
    Parameter::number("trade.margin_disliked", 3.0, [0.0, 1000.0], Origin::Program, || {
        say!(
            "How many times that is added with a faction that hates him as much as it can.",
            "阵营对玩家的恶感到顶时，再加上加价的几倍。"
        )
    }),
];

/// Makes a parameter for each value of a proficiency at which the price of one more was looked up, and the list of
/// these values with their names.
macro_rules! prices {
    ($($value:literal $points:literal,)*) => {
        pub static PRICES: [Parameter; 12] = [$(
            Parameter::whole(
                concat!("proficiency_costs.", $value),
                $points as f64,
                [0.0, 1e6],
                Origin::Measured,
                || say!(
                    "Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line.",
                    "熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。"
                ),
            ),
        )*];

        const PRICE_NAMES: [(i64, &str); 12] = [$(($value, concat!("proficiency_costs.", $value)),)*];
    };
}

// Seen in WSE2 1.1.5.9, one point of proficiency at a time.
prices! {
    20 1,
    40 1,
    60 2,
    74 2,
    75 2,
    100 3,
    125 4,
    150 6,
    200 11,
    250 20,
    300 35,
    400 105,
}

/// Makes a parameter for each level behind the first one, and the list of their names.
macro_rules! levels {
    ($($level:literal $experience:literal,)*) => {
        pub static LEVELS: [Parameter; 62] = [$(
            Parameter::whole(
                concat!("level.", $level),
                $experience as f64,
                [0.0, 1e15],
                Origin::Program,
                || say!("The experience that this level needs.", "升到这一级要多少经验。"),
            ),
        )*];

        const LEVEL_NAMES: [&str; 62] = [$(concat!("level.", $level),)*];
    };
}

// The table of the program, as the running game gives it. From level 53 on its numbers are those of the table rounded to 32
// bits, which is 32 more at most.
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

/// What counts on the map.
pub static MAP: [Parameter; 26] = [
    Parameter::number("map.speed", 2.6, [0.01, 100.0], Origin::Program, || {
        say!(
            "How fast parties are on the map. How that hangs on their people is said in [the map](map.md#speed).",
            "队伍在大地图上走多快。和人数、骑术等的关系见[大地图](map.md#speed)。"
        )
    }),
    Parameter::number("map.speed_load", 0.007, [0.0, 10.0], Origin::Program, || {
        say!(
            "How much slower a party gets with each kilogram of goods that one of its people has to carry.",
            "队伍里每个人每多背一千克货物慢多少。"
        )
    }),
    Parameter::number("map.speed_ship", 15.0, [0.01, 1000.0], Origin::Program, || {
        say!("Units that a ship goes in an hour.", "船一小时走多远。")
    }),
    Parameter::number("map.speed_night", 0.6, [0.01, 10.0], Origin::Program, || {
        say!("The share of the speed that is left at night.", "夜里的速度是白天的几成。")
    }),
    Parameter::number(
        "map.speed_pathfinding",
        0.03,
        [0.0, 1.0],
        Origin::File("skills.txt", "skl_pathfinding"),
        || say!("What each level of path-finding adds.", "向导每一级快多少。"),
    ),
    Parameter::number(
        "map.sight",
        6.5,
        [0.1, 1000.0],
        Origin::File("module.ini", "seeing_range"),
        || say!("How far a party sees, in units of the map.", "队伍能看多远，按地图的单位。"),
    ),
    Parameter::number(
        "map.sight_spotting",
        0.1,
        [0.0, 1.0],
        Origin::File("skills.txt", "skl_spotting"),
        || say!("What each level of spotting adds.", "侦察每一级多看多少。"),
    ),
    Parameter::number("map.sight_night", 0.5, [0.01, 10.0], Origin::Program, || {
        say!("The share of that which is left at night.", "夜里能看到白天的几成远。")
    }),
    Parameter::number("map.battle_first", 0.1, [0.0, 1000.0], Origin::Program, || {
        say!(
            "Hours until the first round of a battle among others.",
            "别人之间的战斗开始后几小时打第一轮。"
        )
    }),
    Parameter::number("map.battle_round", 0.36, [0.01, 1000.0], Origin::Program, || {
        say!("Hours from one round to the next, at least.", "以后两轮之间最少隔几小时。")
    }),
    Parameter::number("map.battle_round_varies", 0.36, [0.0, 1000.0], Origin::Program, || {
        say!("How many more it can be.", "最多再多几小时。")
    }),
    Parameter::number("map.battle_falls", 3.0, [0.0, 1000.0], Origin::Program, || {
        say!(
            "How easily a blow in such a battle fells somebody: the chance is this, divided by 15 and three quarters of his level. For heroes it is divided by 10 more.",
            "这种战斗里一次打击打倒人的机会，等于这个数除以“15 加上四分之三的等级”，英雄再加 10。"
        )
    }),
    Parameter::number("map.begins", 6.0, [0.0, 24.0], Origin::Program, || {
        say!("The hour of the day at which a campaign begins.", "战役从一天的几点开始。")
    }),
    Parameter::number(
        "map.dawn",
        4.0,
        [0.0, 24.0],
        Origin::File("module_config.ini", "fDayStartHour"),
        || say!("The hour at which the night ends.", "夜晚几点结束。"),
    ),
    Parameter::number(
        "map.dusk",
        20.0,
        [0.0, 24.0],
        Origin::File("module_config.ini", "fDayEndHour"),
        || say!("The hour at which it begins.", "夜晚几点开始。"),
    ),
    Parameter::number(
        "map.hours_by_second",
        0.25,
        [0.001, 100.0],
        Origin::File("module.ini", "time_multiplier"),
        || say!("Hours that pass on the map in a second.", "大地图上一秒过几个小时。"),
    ),
    Parameter::number("map.ground.steppe", 1.0, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in steppe.", "在草原上是几成速度。")
    }),
    Parameter::number("map.ground.plain", 1.0, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in plains.", "在平原上是几成速度。")
    }),
    Parameter::number("map.ground.snow", 1.0, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in snow.", "在雪地上是几成速度。")
    }),
    Parameter::number("map.ground.desert", 1.0, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in desert.", "在沙漠上是几成速度。")
    }),
    Parameter::number("map.ground.bridge", 1.0, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in bridges.", "在桥上是几成速度。")
    }),
    Parameter::number("map.ground.mountain_forest", 0.0, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "The share of the speed in woods in the mountains. Nobody can go where it is 0.",
            "在山林上是几成速度。0 是走不进去。"
        )
    }),
    Parameter::number("map.ground.steppe_forest", 0.7, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in woods in the steppe.", "在草原上的树林上是几成速度。")
    }),
    Parameter::number("map.ground.forest", 0.7, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in woods.", "在树林上是几成速度。")
    }),
    Parameter::number("map.ground.snow_forest", 0.7, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in woods in the snow.", "在雪地里的树林上是几成速度。")
    }),
    Parameter::number("map.ground.desert_forest", 0.7, [0.0, 10.0], Origin::Program, || {
        say!("The share of the speed in woods in the desert.", "在沙漠里的树林上是几成速度。")
    }),
];

/// The kinds of ground that somebody can walk on, by `header_terrain_types.py`.
const GROUND: [(usize, &str); 10] = [
    (2, "map.ground.steppe"),
    (3, "map.ground.plain"),
    (4, "map.ground.snow"),
    (5, "map.ground.desert"),
    (7, "map.ground.bridge"),
    (9, "map.ground.mountain_forest"),
    (10, "map.ground.steppe_forest"),
    (11, "map.ground.forest"),
    (12, "map.ground.snow_forest"),
    (13, "map.ground.desert_forest"),
];

/// The present values, as scripts use them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub health: i64,
    pub health_strength: i64,
    /// What the experience for bringing down an enemy is multiplied by: for the player, for other heroes and for soldiers.
    pub experience_by_blows: [f32; 3],
    pub health_by_ironflesh: i64,
    pub baggage: i64,
    pub baggage_of_soldiers: i64,
    pub baggage_by_skill: i64,
    pub proficiency: i64,
    pub proficiency_by_skill: i64,
    /// Values of a proficiency, and the weapon points that one more costs there.
    pub proficiency_prices: [[i64; 2]; 12],
    /// Of its attribute, each level of a skill.
    pub attribute_by_skill: i64,
    pub skills_by_intelligence: i64,
    /// Points of a new character for attributes and for proficiencies.
    pub first_points: [i64; 2],
    pub proficiencies_by_agility: i64,
    pub wounded_hero: i64,
    pub wounded_player: i64,
    /// Hundredths of [`Self::boundaries`].
    pub experience: i64,
    /// The least and the most.
    pub gold_as_experience: [i64; 2],
    /// Attributes, skills and proficiencies.
    pub points_by_level: [i64; 3],
    /// The experience that each level needs, from the first one on.
    pub boundaries: [i64; HIGHEST as usize],
    pub map: MapRules,
    pub people: PeopleRules,
    pub trade: TradeRules,
}

/// What people cost and how many a party can have, where no script of the module says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeopleRules {
    pub companions: i64,
    pub companions_by_leadership: i64,
    pub prisoners_by_skill: i64,
    pub wage: i64,
    /// The square of a level is divided by this.
    pub wage_by_level: i64,
    /// Wages for somebody who joins, and what is added to them.
    pub join: [i64; 2],
    pub prisoner_price: i64,
}

/// What a merchant puts on the value of a thing where no script of the module says the price, as a share of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TradeRules {
    /// And the share of that which each level of trade takes away.
    pub margin: [f64; 2],
    pub selling: f64,
    /// The same for goods, and how much of it each level takes away.
    pub goods: [f64; 2],
    pub liked: f64,
    pub disliked: f64,
}

/// How parties move and see on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapRules {
    /// Units an hour, and what makes it more or less.
    pub speed: f32,
    pub load: f32,
    pub ship: f32,
    pub night: f32,
    pub pathfinding: f32,
    /// Share of the speed on each kind of ground, by its number.
    pub ground: [f32; 14],
    pub sight: f32,
    pub spotting: f32,
    pub sight_night: f32,
    /// Hours until the first round of a battle, and from one to the next. A blow fells one of so many.
    pub round_first: f32,
    pub round: f32,
    pub round_varies: f32,
    pub falls: f32,
    /// Hours of the day.
    pub begins: f32,
    pub dawn: f32,
    pub dusk: f32,
    /// Hours that pass on the map in a second.
    pub hours_by_second: f32,
}

impl Rules {
    /// The weapon points that one more of a proficiency costs. Beyond the last price it goes on as before that.
    pub fn proficiency_cost(&self, now: i64) -> i64 {
        let prices = &self.proficiency_prices;
        let above = prices.iter().position(|[value, _]| now < *value).unwrap_or(prices.len() - 1);
        let Some(below) = above.checked_sub(1) else { return prices[0][1] };
        let ([from, low], [to, high]) = (prices[below], prices[above]);
        let share = (now - from) as f64 / (to - from) as f64;
        (low as f64 + share * (high - low) as f64).round().max(0.0) as i64
    }

    /// Takes them from a list that has [`PARAMETERS`], [`PRICES`], [`LEVELS`] and [`MAP`].
    pub fn of(parameters: &Parameters) -> Self {
        let whole = |name| parameters.value(name) as i64;
        let real = |name| parameters.value(name) as f32;
        Self {
            health: whole("troop.health"),
            health_strength: whole("troop.health_strength"),
            experience_by_blows: [
                "troop.experience_of_player",
                "troop.experience_of_heroes",
                "troop.experience_of_soldiers",
            ]
            .map(real),
            health_by_ironflesh: whole("troop.health_by_ironflesh"),
            baggage: whole("troop.baggage"),
            baggage_of_soldiers: whole("troop.baggage_of_soldiers"),
            baggage_by_skill: whole("troop.baggage_by_skill"),
            proficiency: whole("troop.proficiency"),
            proficiency_by_skill: whole("troop.proficiency_by_skill"),
            proficiency_prices: PRICE_NAMES.map(|(value, name)| [value, whole(name)]),
            attribute_by_skill: whole("troop.attribute_by_skill"),
            skills_by_intelligence: whole("troop.skills_by_intelligence"),
            first_points: ["troop.first_attributes", "troop.first_proficiencies"].map(whole),
            proficiencies_by_agility: whole("troop.proficiencies_by_agility"),
            wounded_hero: whole("troop.wounded_hero"),
            wounded_player: whole("troop.wounded_player"),
            experience: whole("troop.experience"),
            gold_as_experience: ["troop.gold_teaches_least", "troop.gold_teaches_most"].map(whole),
            points_by_level: [
                "troop.attributes_by_level",
                "troop.skills_by_level",
                "troop.proficiencies_by_level",
            ]
            .map(whole),
            people: PeopleRules {
                companions: whole("party.companions"),
                companions_by_leadership: whole("party.companions_by_leadership"),
                prisoners_by_skill: whole("party.prisoners_by_skill"),
                wage: whole("party.wage"),
                wage_by_level: whole("party.wage_by_level").max(1),
                join: ["party.join_wages", "party.join"].map(whole),
                prisoner_price: whole("party.prisoner_price"),
            },
            trade: TradeRules {
                margin: ["trade.margin", "trade.margin_by_skill"].map(|n| parameters.value(n)),
                selling: parameters.value("trade.margin_selling"),
                goods: ["trade.margin_goods", "trade.margin_goods_by_skill"]
                    .map(|n| parameters.value(n)),
                liked: parameters.value("trade.margin_liked"),
                disliked: parameters.value("trade.margin_disliked"),
            },
            map: MapRules {
                speed: real("map.speed"),
                load: real("map.speed_load"),
                ship: real("map.speed_ship"),
                night: real("map.speed_night"),
                pathfinding: real("map.speed_pathfinding"),
                ground: std::array::from_fn(|at| {
                    let name = GROUND.iter().find(|(number, _)| *number == at);
                    name.map_or(1.0, |(_, name)| real(name))
                }),
                sight: real("map.sight"),
                spotting: real("map.sight_spotting"),
                sight_night: real("map.sight_night"),
                round_first: real("map.battle_first"),
                round: real("map.battle_round"),
                round_varies: real("map.battle_round_varies"),
                falls: real("map.battle_falls"),
                begins: real("map.begins"),
                dawn: real("map.dawn"),
                dusk: real("map.dusk"),
                hours_by_second: real("map.hours_by_second"),
            },
            boundaries: std::array::from_fn(|at| {
                at.checked_sub(1).map_or(0, |at| whole(LEVEL_NAMES[at]))
            }),
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        let mut parameters = Parameters::of(&PARAMETERS);
        parameters.add(&PRICES);
        parameters.add(&LEVELS);
        parameters.add(&MAP);
        Self::of(&parameters)
    }
}
