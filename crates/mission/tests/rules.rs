//! What others decide in a mission in the place of the engine.

use glam::Vec3;
use openwarband_mission::{
    Able, Actions, AgentId, Arrival, Attack, Frame, Gear, Item, ItemKind, Kind, Level, Mission,
    Origin, Question, RULES, Rule, Rulebook, STEP, Side, Way,
};
use std::sync::Arc;

const KEEPS: u32 = 0x0420_000a;
const ONCE: u32 = 0x0220_000a;
const LIST: [(&str, u32, f32); 8] = [
    ("stand_single", 0, 1.0),
    ("run_forward", 0, 1.0),
    ("ready_overswing_onehanded", KEEPS, 0.35),
    ("release_overswing_onehanded", ONCE, 0.7),
    ("ready_slashright_onehanded", KEEPS, 0.35),
    ("release_slashright_onehanded", ONCE, 0.7),
    ("parry_onehanded_top", KEEPS, 0.2),
    ("parry_onehanded_left", KEEPS, 0.2),
];

const SWORD: &str = "itemsfile version 3
1
 itm_sword Sword Swords 1 sword 0 2 9223388529554358286 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 
 0
0
";

/// A man for each of these places, of one team after the other, with a sword in his hand.
fn field(places: &[Vec3]) -> Mission {
    let mut text = format!("{}\n", LIST.len());
    for (name, master, seconds) in LIST {
        let part = if master == 0 { 0x1000_0000 } else { 0 };
        text +=
            &format!(" {name} 0 {master}  1\n  {seconds} clip 0 30 {part} 0 0.0 0.0 0.0 0.0 \n");
    }
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", &text)).unwrap();
    let rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", SWORD)));
    let mut mission = Mission::new(Arc::new(rules), 0, 0);
    mission.set_relation(0, 1, -1);
    for (n, at) in places.iter().enumerate() {
        let team = n as i32 % 2;
        let mut gear = Gear::default();
        gear.items[0] = Some(Item::new(&mission.rules.items, 0, 0));
        let who = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
            able: Able::default(),
            at: Frame::upright(*at, if team == 0 { 0.0 } else { std::f32::consts::PI }),
            health: 50.0,
            side: Side { team, group: team, ..Side::default() },
            gear,
            scale: 1.0,
        };
        let id = mission.arrive(who).unwrap();
        mission.hold(id, Some(0));
    }
    mission
}

/// Lets the mission go on for so long while somebody else decides. Gives what he was asked.
fn go(
    mission: &mut Mission,
    seconds: f32,
    decides: impl Fn(&Question) -> Option<Vec<f64>>,
) -> Vec<Question> {
    let mut all = vec![];
    for _ in 0..(seconds / STEP).round() as usize {
        mission.step(&Level);
        for question in mission.take_questions() {
            let answer = decides(&question).unwrap_or_default();
            mission.answer(&question, &answer);
            all.push(question);
        }
    }
    all
}

fn target(mission: &Mission, id: AgentId) -> Option<AgentId> {
    mission.agents.minds[id].behavior_target
}

#[test]
fn every_rule_has_its_place_and_its_name() {
    for (n, about) in RULES.iter().enumerate() {
        assert_eq!((about.rule as usize, Rule::named(about.name)), (n, Some(about.rule)));
        assert!(!about.gives.is_empty() && !(about.says)().zh.is_empty());
    }
    assert_eq!(Rule::named("nothing"), None);
}

#[test]
fn nobody_is_asked_unless_he_wants_to_decide() {
    let mut mission = field(&[Vec3::ZERO, Vec3::Y * 10.0]);
    assert!(go(&mut mission, 1.0, |_| None).is_empty());
    mission.leave_to_others([Rule::Target]);
    let asked = go(&mut mission, 1.0, |_| None);
    assert!(!asked.is_empty() && asked.iter().all(|question| question.rule == Rule::Target));
    // Who, and whom he would go for by himself.
    assert!(asked.iter().all(|question| question.values[0] + question.values[1] == 1.0));
}

#[test]
fn somebody_else_says_whom_he_goes_for_and_how_fast() {
    let mut mission = field(&[Vec3::ZERO, Vec3::Y * 5.0, Vec3::X * 90.0, Vec3::Y * 40.0]);
    mission.leave_to_others([Rule::Target, Rule::Speed]);
    let decides = |question: &Question| match (question.rule, question.values[0] as usize) {
        (Rule::Target, 0) => Some(vec![3.0]),
        // Nobody at all, and somebody who is not there.
        (Rule::Target, 1) => Some(vec![-1.0]),
        (Rule::Speed, 0) => Some(vec![2.0]),
        // An answer that is none.
        (Rule::Speed, 3) => Some(vec![f64::NAN]),
        _ => None,
    };
    go(&mut mission, 2.0, decides);
    assert_eq!((target(&mission, 0), target(&mission, 1)), (Some(3), None));
    let fast = |mission: &Mission, id: AgentId| mission.agents.bodies[id].speed.length();
    assert!((fast(&mission, 0) - 2.0).abs() < 0.05, "{}", fast(&mission, 0));
    assert!(fast(&mission, 3) > 2.5, "{}", fast(&mission, 3));
    // As soon as nobody else decides, it is as usual.
    mission.leave_to_others([]);
    go(&mut mission, 2.0, |_| None);
    assert_eq!(target(&mission, 0), Some(1));
}

#[test]
fn somebody_else_says_when_he_strikes_and_how_he_parries() {
    let mut mission = field(&[Vec3::ZERO, Vec3::Y * 1.2]);
    mission.leave_to_others([Rule::Strike, Rule::Parry]);
    // The first one never strikes, and always parries at the top. The other one strikes from the right.
    let decides = |question: &Question| match (question.rule, question.values[0] as usize) {
        (Rule::Strike, 0) => Some(vec![-1.0]),
        (Rule::Strike, _) => Some(vec![Way::Right as u8 as f64]),
        (Rule::Parry, 0) => Some(vec![Way::Over as u8 as f64]),
        _ => None,
    };
    let (mut strikes, mut parries) = (vec![], vec![]);
    for _ in 0..240 {
        for question in go(&mut mission, STEP, decides) {
            if question.rule == Rule::Parry {
                assert_eq!(question.values[..3], [0.0, 1.0, 1.0]);
            }
        }
        let control = mission.agents.controls[0];
        assert_eq!((control.attack, mission.agents.doing[0].attack), (None, Attack::None));
        parries.extend(control.parry);
        strikes.extend(mission.agents.controls[1].attack);
    }
    assert!(!strikes.is_empty() && strikes.iter().all(|way| *way == Way::Right), "{strikes:?}");
    assert!(!parries.is_empty() && parries.iter().all(|way| *way == Way::Over), "{parries:?}");
}

#[test]
fn somebody_else_says_how_a_division_stands_and_who_flees() {
    let places: Vec<Vec3> =
        (0..12).map(|n| Vec3::new(n as f32, (n % 2) as f32 * 150.0, 0.0)).collect();
    let mut mission = field(&places);
    mission.leave_to_others([Rule::Rows, Rule::Flee]);
    let decides = |question: &Question| match question.rule {
        Rule::Rows => Some(vec![3.0, 4.0]),
        // Agent 1 runs away.
        Rule::Flee => Some(vec![f64::from(question.values[0] == 1.0)]),
        _ => None,
    };
    let asked = go(&mut mission, 8.0, decides);
    let rows = asked.iter().find(|question| question.rule == Rule::Rows).unwrap();
    // The first team, its first division, six men, and what is usual.
    assert_eq!(rows.values, [0.0, 0.0, 6.0, 10.0, 1.0]);
    let mut x: Vec<f32> = (0..12).step_by(2).map(|id| mission.agents.bodies[id].at.x).collect();
    x.sort_by(f32::total_cmp);
    assert!((x[5] - x[0] - 8.0).abs() < 1.0, "{x:?}");
    assert!(mission.agents.minds[1].flees && mission.agents.bodies[1].at.y > 160.0);
    assert!(!mission.agents.minds[3].flees);
}
