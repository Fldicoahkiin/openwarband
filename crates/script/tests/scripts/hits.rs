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
        along: Vec3::NEG_Y,
        bone: 8,
        beyond: 15.0,
        met: Defence::None,
        blocked: false,
        pierces: false,
        how: Default::default(),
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
fn the_player_chooses_how_well_others_fight() {
    let choose = "options_get_combat_ai $was\noptions_set_combat_ai 0";
    let (mut machine, global) = open("poor-soldiers", Module::default().script("choose", choose));
    machine.mission = Some(Box::new(field(rules())));
    assert!(machine.go_on(&Level));
    assert_eq!(machine.mission.as_ref().unwrap().ease, 2);
    let part = machine.program().named("choose").unwrap();
    assert!(machine.run(part, &[]) && machine.go_on(&Level));
    assert_eq!((global(&machine, "$was"), machine.mission.as_ref().unwrap().ease), (2, 0));
}

#[test]
fn the_player_chooses_how_much_blows_cost_him_and_his_party() {
    let lost = |to: usize, player: i64, party: i64| {
        let (mut machine, _) = open("eased", Module::default());
        let mut mission = field(rules());
        mission.template = 0;
        mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
        // Agents 0 and 1 are of his party, and agent 4 is his horse.
        for id in [0, 1] {
            mission.agents.origins[id].party = 0;
        }
        mission.agents.origins[2].party = 7;
        machine.mission = Some(Box::new(mission));
        (machine.options.damage_to_player, machine.options.damage_to_friends) = (player, party);
        assert!(machine.go_on(&Level));
        let mission = machine.mission.as_mut().unwrap();
        mission.hurts(to, 8, (40.0, Hurts::Blunt), None)
    };
    for (to, hundredths) in [(0, [50, 100]), (4, [50, 100]), (1, [100, 75]), (2, [100, 100])] {
        let (usual, eased) = (lost(to, 100, 100), lost(to, 50, 75));
        let wanted = hundredths.into_iter().min().unwrap() as f32 / 100.0;
        assert!(usual > 20.0 && (eased / usual - wanted).abs() < 1e-3, "{to}: {eased} of {usual}");
    }
}

#[test]
fn whoever_brings_somebody_down_learns_from_it_and_practises_his_weapon() {
    let learns = |by: i64, arena: bool| {
        let (mut machine, _) = open("learns", Module::default());
        let mut mission = field(rules());
        (mission.template, mission.arena) = (0, arena);
        mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
        mission.agents.minds[2].level = 20;
        mission.agents.origins[0].troop = by;
        machine.mission = Some(Box::new(mission));
        let who = &mut machine.state.campaign.troops[by as usize];
        (who.proficiencies, who.experience, who.level) = (vec![100; 7], 0, 1);
        who.attributes = vec![10; 4];
        machine.mission.as_mut().unwrap().agents.lives[2].health = 30.0;
        let blow = Blow { by: 0, to: 2, damage: 40.0, raw: 40.0, ..blow() };
        machine.mission.as_mut().unwrap().add_blow(blow);
        assert!(machine.go_on(&Level));
        let who = &machine.state.campaign.troops[by as usize];
        (who.experience, who.proficiencies[0], who.practice[0])
    };
    // Level 20 is worth 90 points, and the player gets them twice. With a proficiency of 100, 40 points of damage are
    // 0.04 · 40 · 30 · 0.05 · 70 / 170 · 0.65, of which a master of weapons would get more.
    let (experience, points, rest) = learns(0, false);
    assert_eq!(experience, 180);
    assert!(points == 100 && (0.2..0.7).contains(&rest), "{points} and {rest}");
    let (experience, _, less) = learns(0, true);
    assert_eq!(experience, 18);
    assert!((less / rest - 0.33).abs() < 0.01);
}

#[test]
fn things_are_made_for_somebody_or_lie_on_the_ground() {
    let (mut machine, _) = fight([None; 4]);
    let numbers = |values: &[i64]| -> Vec<_> {
        values.iter().copied().map(openwarband_script::Handed::Number).collect()
    };
    machine.call("agent_equip_item", &numbers(&[1, 5])).unwrap();
    machine.call("spawn_item", &numbers(&[5, 3])).unwrap();
    assert_eq!(machine.state.strings[50], " -50:1,5,0,0, -50:-1,-1,3,0,");
    // Whoever draws him asks as often as he likes, and the trigger has run.
    let place = machine.mission.as_ref().unwrap().agents.gear[1].items.iter();
    let place = place.take_while(|item| item.is_none_or(|item| item.kind != 5)).count();
    (0..3).for_each(|_| assert_eq!(machine.dress_worn(1, place), Default::default()));
    assert_eq!(machine.state.strings[50], " -50:1,5,0,0, -50:-1,-1,3,0,");
}

#[test]
fn scripts_give_things_other_meshes_materials_and_colours() {
    let made = "cur_item_add_mesh \"wide brim\" 1 3
        cur_item_add_mesh \"feather\" 0 0 2147483647
        cur_item_add_mesh \"tint\" 0 0 2147483648
        cur_item_add_mesh_with_material \"badge\" \"gold\" 99
        cur_item_add_mesh_with_material \"badge\" \"gold\" 2 0 16711680
        cur_item_set_material \"iron\"
        cur_item_set_material \"rust\" 2 1 2
        cur_item_set_material \"none\" -2
        cur_item_mesh_set_color 1 -16776961
        cur_item_set_tableau_material 3 9
        set_forced_lod 5 2";
    let module = Module::default().script("go", "cur_item_add_mesh \"lost\"").script("made", made);
    let helmet = module.file("item_kinds1.txt", |module| {
        let made = module.operations("made");
        let line = format!("1\n-50.000000  {made}\n");
        let item = |n: usize| {
            let triggers = if n == 5 { line.as_str() } else { "0\n" };
            format!(" itm_{n} Thing Things 1 thing 0 5 0 100 0 1.0 100 0 0 0 0 0 0 0 0 30 257 0 \n 0\n{triggers}\n")
        };
        format!("itemsfile version 3\n8\n{}", (0..8).map(item).collect::<String>())
    });
    let (mut machine, _) = open("dressed", helmet);
    machine.mission = Some(Box::new(field(rules())));
    machine.mission.as_mut().unwrap().agents.gear[1].items[4] =
        Some(Item::new(&rules().items, 5, 0));
    // Outside of the trigger there is nothing to change.
    call(&mut machine, "go");
    let dress = machine.dress_worn(1, 4);
    let more: Vec<_> = (dress.more.iter())
        .map(|own| (&*own.mesh, own.material.as_deref(), own.levels, own.color))
        .collect();
    // A colour that covers half or more is none, and the 99th level is not there.
    let wanted = [
        ("wide_brim", None, [1, 3], None),
        ("feather", None, [0, 16], Some(0x7fff_ffff)),
        ("tint", None, [0, 16], None),
        ("badge", Some("gold"), [2, 16], Some(0xff_0000)),
    ];
    assert_eq!(more, wanted);
    let materials: Vec<_> =
        dress.materials.iter().map(|own| (own.part, &*own.material, own.levels)).collect();
    assert_eq!(materials, [(Some(0), "iron", [0, 16]), (Some(2), "rust", [1, 2])]);
    assert_eq!(
        (dress.colors, dress.tableau, dress.level),
        (vec![(1, 0xff00_00ff)], Some((3, 9)), 2)
    );
    assert_eq!(machine.mistakes().count(), 0);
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
