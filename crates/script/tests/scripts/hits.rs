//! What the triggers are told of blows, of steps and of things that are made, and what they can say about them.

use crate::{
    agents::{SWORD, battle, field, rules},
    campaign::open,
    shown::call,
    support::Module,
};
use glam::Vec3;
use openwarband_mission::{Blow, Defence, Hurts, Item, Level, Way};
use openwarband_script::Machine;

const SHIELD: usize = 2;
const BOW: u32 = 3;
const ARROWS: u32 = 4;

/// Operations that write down the number of a trigger with so many of its values, and what they answer.
fn told(kind: i64, count: usize, answer: Option<i64>) -> String {
    let mut script = format!("assign reg60 {kind}\nstr_store_string s50 \"{{s50}} {{reg60}}:\"\n");
    for n in 1..=count {
        script += &format!("store_trigger_param reg61 {n}\n");
        script += "str_store_string s50 \"{s50}{reg61},\"\n";
    }
    script + &answer.map_or(String::new(), |answer| format!("set_trigger_result {answer}"))
}

/// Items like those of [`rules`], where shields, arrows and helmets have triggers.
fn items(module: Module) -> Module {
    module.file("item_kinds1.txt", |module| {
        let item = |n: usize| {
            let own = |names: &[(i64, &str)]| {
                let line = |(kind, name): &(i64, &str)| {
                    format!("{kind}.000000  {}\n", module.operations(name))
                };
                format!("{}\n{}", names.len(), names.iter().map(line).collect::<String>())
            };
            let triggers = match n {
                2 => own(&[(-80, "shield"), (-107, "pierced")]),
                4 => own(&[(-52, "lands")]),
                5 => own(&[(-50, "made")]),
                _ => "0\n".into(),
            };
            format!(" itm_{n} Thing Things 1 thing 0 5 0 100 0 1.0 100 0 0 0 0 0 0 0 0 30 257 0 \n 0\n{triggers}\n")
        };
        format!("itemsfile version 3\n8\n{}", (0..8).map(item).collect::<String>())
    })
}

/// What the triggers of blows answer: -111, -80, -107 and -28, or nothing.
type Answers = [Option<i64>; 4];

/// A field on which whoever is hit, agent 0, holds a shield, with triggers that write down what they are told.
fn fight(answers: Answers) -> (Machine, impl Fn(&Machine, &str) -> i64) {
    let [crushed, shield, pierced, hit] = answers;
    let module = Module::default()
        .script("crushed", &told(-111, 5, crushed))
        .script("blocked", &told(-103, 4, None))
        .script("hit", &told(-28, 9, hit))
        .script("shield", &told(-80, 7, shield))
        .script("pierced", &told(-107, 7, pierced))
        .script("lands", &told(-52, 1, None))
        .script("made", &told(-50, 4, None));
    let triggers = [(-111, "crushed"), (-103, "blocked"), (-28, "hit")];
    let (mut machine, global) = open("hits", items(battle(module, &triggers)));
    let mut mission = field(rules());
    mission.template = 0;
    mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
    machine.mission = Some(Box::new(mission));
    (machine, global)
}

/// A blow at agent 0, who loses 15 points if nothing is in its way. It would do 20 to somebody without armor.
fn blow() -> Blow {
    Blow {
        by: 2,
        to: 0,
        weapon: Some(Item::new(&rules().items, SWORD, 3)),
        missile: None,
        horse: None,
        way: Way::Over,
        hurts: Hurts::Cut,
        raw: 20.0,
        damage: 15.0,
        at: Vec3::Z,
        from: Vec3::Y,
        bone: 8,
        beyond: 15.0,
        met: Defence::None,
        blocked: false,
        pierces: false,
    }
}

#[test]
fn a_blow_goes_through_its_triggers_one_after_the_other() {
    let held = Blow { met: Defence::Blocking, blocked: true, damage: 0.0, ..blow() };
    let arrow = Blow {
        weapon: Some(Item::new(&rules().items, BOW, 2)),
        missile: Some(Item::new(&rules().items, ARROWS, 1)),
        ..held
    };
    let pierces = Blow { pierces: true, ..arrow };
    let none = [None; 4];
    // What is told, and what the one who is hit and his shield lose by it.
    let all: [(&str, Blow, Answers, &str, [i32; 2]); 12] = [
        ("bare", blow(), none, " -28:0,2,15,8,-1,20,3,-1,0,", [15, 0]),
        ("fist", Blow { weapon: None, ..blow() }, none, " -28:0,2,15,8,-1,20,-1,-1,0,", [15, 0]),
        ("less", blow(), [None, None, None, Some(4)], " -28:0,2,15,8,-1,20,3,-1,0,", [4, 0]),
        ("held", held, none, " -111:0,2,20,0,3, -80:0,2,20,0,-1,3,-1, -103:0,2,0,-1,", [0, 20]),
        (
            "crushed by a trigger",
            held,
            [Some(1), None, None, None],
            " -111:0,2,20,0,3, -103:0,2,0,-1, -28:0,2,15,8,-1,20,3,-1,0,",
            [15, 0],
        ),
        (
            "held by a trigger",
            Blow { met: Defence::Parrying, ..blow() },
            [Some(0), None, None, None],
            " -111:0,2,20,0,3, -103:0,2,0,-1,",
            [0, 0],
        ),
        (
            "a harder shield",
            held,
            [None, Some(5), None, None],
            " -111:0,2,20,0,3, -80:0,2,20,0,-1,3,-1, -103:0,2,0,-1,",
            [0, 5],
        ),
        ("arrow", arrow, none, " -52:2, -80:0,2,20,3,4,2,1, -103:0,2,3,4,", [0, 20]),
        (
            "too weak to go through",
            pierces,
            none,
            " -52:2, -80:0,2,20,3,4,2,1, -107:0,2,20,3,2,4,1, -103:0,2,3,4,",
            [0, 20],
        ),
        (
            "strong enough",
            pierces,
            [None, Some(900), None, None],
            " -52:2, -80:0,2,20,3,4,2,1, -107:0,2,900,3,2,4,1, -28:0,2,15,8,4,20,2,1,0,",
            [15, 200],
        ),
        (
            "let through by a trigger",
            pierces,
            [None, None, Some(1), None],
            " -52:2, -80:0,2,20,3,4,2,1, -107:0,2,20,3,2,4,1, -28:0,2,15,8,4,20,2,1,0,",
            [15, 20],
        ),
        (
            "kept by a trigger",
            pierces,
            [None, Some(900), Some(0), None],
            " -52:2, -80:0,2,20,3,4,2,1, -107:0,2,900,3,2,4,1, -103:0,2,3,4,",
            [0, 200],
        ),
    ];
    let found = all.map(|(name, blow, answers, ..)| {
        let (mut machine, _) = fight(answers);
        let left = |machine: &Machine| {
            let agents = &machine.mission.as_ref().unwrap().agents;
            let shield = agents.gear[0].items[1].map_or(0, |shield| shield.hit_points);
            [agents.lives[0].health as i32, shield]
        };
        let before = left(&machine);
        machine.mission.as_mut().unwrap().add_blow(blow);
        assert!(machine.go_on(&Level));
        let after = left(&machine);
        let lost = [0, 1].map(|at| before[at] - after[at]);
        (name, machine.state.strings[50].clone(), lost)
    });
    let wanted = all.map(|(name, _, _, told, lost)| (name, told.to_owned(), lost));
    assert_eq!(found, wanted);
}

#[test]
fn what_the_trigger_of_a_blow_does_to_the_same_one_does_not_run_it_again() {
    let hit =
        "val_add $hits 1\nagent_deliver_damage_to_agent 2 1 5\nagent_deliver_damage_to_agent 2 3 5";
    let module = battle(Module::default().script("hit", hit), &[(-28, "hit")]);
    let (mut machine, global) = open("own-hits", module);
    let mut mission = field(rules());
    mission.template = 0;
    mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
    let before = [1, 3].map(|id| mission.agents.lives[id].health);
    mission.add_blow(Blow { to: 1, ..blow() });
    machine.mission = Some(Box::new(mission));
    assert!(machine.go_on(&Level));
    // The other one is hit by the trigger that runs for him, which hits both once more.
    let agents = &machine.mission.as_ref().unwrap().agents;
    let lost = [1, 3].map(|id| before[usize::from(id == 3)] - agents.lives[id].health);
    assert!(global(&machine, "$hits") == 2 && lost[0] >= 20.0 && lost[1] >= 5.0, "{lost:?}");
}

#[test]
fn things_are_made_for_somebody_or_lie_on_the_ground() {
    let (mut machine, _) = fight([None; 4]);
    let spawn = Module::default().script("go", "agent_equip_item 1 itm_5 1\nspawn_item itm_5 3");
    _ = spawn;
    let numbers = |values: &[i64]| -> Vec<_> {
        values.iter().copied().map(openwarband_script::Handed::Number).collect()
    };
    machine.call("agent_equip_item", &numbers(&[1, 5])).unwrap();
    machine.call("spawn_item", &numbers(&[5, 3])).unwrap();
    assert_eq!(machine.state.strings[50], " -50:1,5,0,0, -50:-1,-1,3,0,");
}

#[test]
fn a_step_has_the_sound_that_a_script_or_its_trigger_has_given() {
    let steps = told(-113, 3, None)
        + "store_trigger_param_1 :who\ntry_begin\neq :who 2\nset_trigger_result -1\nelse_try\neq :who 3\nset_trigger_result 9\ntry_end";
    let module = Module::default()
        .script("steps", &steps)
        .script("go", "agent_set_footstep_sound 1 0 4\nagent_set_footstep_sound 2 0 4")
        .file("sounds.txt", |_| {
            format!("soundsfile version 3\n1\n a.ogg 0\n10\n{}", "snd_a 0 1 0 0 \n".repeat(10))
        });
    let (mut machine, _) = open("steps", battle(module, &[(-113, "steps")]));
    let mut mission = field(rules());
    mission.template = 0;
    machine.mission = Some(Box::new(mission));
    call(&mut machine, "go");
    assert!(machine.step_mission(&Level));
    let mission = machine.mission.as_mut().unwrap();
    for doing in &mut mission.agents.doing[1..4] {
        doing.happens[0].steps = true;
    }
    machine.take_events();
    assert!(machine.tell_mission());
    assert_eq!(machine.state.strings[50], " -113:1,4,1, -113:2,4,1, -113:3,-1,0,");
    let sounds: Vec<_> = (machine.take_events().into_iter())
        .filter_map(|event| match event {
            openwarband_script::Event::Sound { sound, from, .. } => Some((sound, from)),
            _ => None,
        })
        .collect();
    let of = openwarband_script::Source::Agent;
    assert_eq!(sounds, [(Some(4), of(1)), (Some(9), of(3))]);
}

#[test]
fn a_trigger_says_where_somebody_can_be_hit() {
    let hull = "store_trigger_param_1 :who\nstore_trigger_param_2 $usual\nposition_get_z $low pos0\nposition_get_z $high pos1\ntry_begin\neq :who 1\nposition_set_z pos0 500\nposition_set_z pos1 600\nset_trigger_result 25\ntry_end";
    let (mut machine, global) =
        open("hull", battle(Module::default().script("hull", hull), &[(-109, "hull")]));
    let mut mission = field(rules());
    mission.template = 0;
    machine.mission = Some(Box::new(mission));
    assert!(machine.go_on(&Level));
    let agents = &machine.mission.as_ref().unwrap().agents;
    let (ends, radius) = agents.extras(1).unwrap().hull.unwrap();
    assert_eq!((ends.map(|end| end.z), radius), ([5.0, 6.0], 0.25));
    assert!(agents.extras(3).is_none_or(|own| own.hull.is_none()));
    // The last one who was asked about is the horse.
    assert_eq!(global(&machine, "$usual"), 60);
    assert!(global(&machine, "$low") == global(&machine, "$high"));
    assert!(machine.mistakes().count() == 0 && SHIELD == 2);
}
