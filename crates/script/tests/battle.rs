//! The custom battle of the original from its beginning to its end, with its own scripts and triggers, on level
//! ground. `OPENWARBAND_GAME` names the folder of the game.

use glam::{Vec2, Vec3};
use openwarband_assets::Library;
use openwarband_mission::{Frame, Level, Rulebook, STEP};
use openwarband_script::{Machine, Stage};
use std::{collections::BTreeMap, f32::consts::PI, path::PathBuf, sync::Arc};

/// `sizes` are the values of the two sliders: up to 25, as many people.
fn custom_battle(machine: &mut Machine, shares: [i64; 3], sizes: [i64; 2]) {
    let run = |machine: &mut Machine, name: &str, values: &[i64]| {
        let part = machine.program().named(name).unwrap_or_else(|| panic!("no script {name}"));
        machine.run(part, values);
    };
    run(machine, "game_quick_start", &[]);
    let place = |machine: &Machine, name: &str| {
        machine.data().names.globals.iter().position(|own| own == name).expect(name)
    };
    for (n, size) in (1..).zip(sizes) {
        let place = place(machine, &format!("g_quick_battle_army_{n}_size"));
        machine.state.globals[place] = size;
    }
    let get = |machine: &Machine, name: &str| machine.state.globals[place(machine, name)];
    let scene = get(machine, "g_quick_battle_map");
    machine.state.campaign.visited = scene;
    let [infantry, archers, cavalry] = shares;
    for (entry, faction, plays) in [(0, 1, 1), (16, 2, 0)] {
        let faction = get(machine, &format!("g_quick_battle_team_{faction}_faction"));
        let values = [entry, faction, infantry, archers, cavalry, 0, plays];
        run(machine, "spawn_quick_battle_army", &values);
    }
    let missions = &machine.data().missions;
    let mission = missions.iter().position(|own| own.id.ends_with("quick_battle_battle")).unwrap();
    machine.state.campaign.next.mission = mission as i64;
    machine.state.campaign.next.scene = scene;
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn the_custom_battle_of_the_original_is_fought_to_its_end() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let library = Library::open(&game, "Native").unwrap();
    let rules = Arc::new(Rulebook::open(&game, "Native", &library).unwrap());
    // Both sides face each other from 60 m away.
    let entry = |n: i64| {
        let (side, own) = (n / 16, n % 16);
        let at = Vec3::new(own as f32 * 4.0 - 32.0, side as f32 * 60.0, 0.0);
        (n, Frame::upright(at, side as f32 * PI))
    };
    let entries: BTreeMap<i64, Frame> = (0..32).map(entry).collect();
    let stage =
        Stage { entries, bounds: [Vec2::splat(-150.0), Vec2::splat(200.0)], ..Stage::default() };
    // With one man against 25 the player falls, and it is lost. If he stays behind an army twice as large as
    // the other one, it is won.
    for (name, shares, sizes, ahead) in [
        ("lost", [100, 0, 0], [1, 25], true),
        ("infantry", [100, 0, 0], [37, 25], false),
        ("all kinds", [50, 25, 25], [37, 25], false),
        ("many", [50, 25, 25], [100, 60], false),
    ] {
        let mut machine = Machine::open(&game.join("Modules/Native")).unwrap();
        custom_battle(&mut machine, shares, sizes);
        machine.begin_mission(rules.clone(), &stage).unwrap();
        let mission = machine.mission.as_mut().unwrap();
        let player = mission.player.unwrap();
        mission.agents.minds[player].steered = !ahead;
        // Riders get to him wherever he stands, and the battle is lost when he falls.
        mission.agents.lives[player].cannot_die = !ahead;
        let count = |machine: &Machine, team: i32| {
            let mission = machine.mission.as_ref().unwrap();
            let alive = mission.agents.iter().filter(|id| mission.agents.is_alive(*id));
            alive.filter(|id| mission.agents.sides[*id].team == team).count()
        };
        let mut left = [0, 1].map(|team| count(&machine, team));
        println!("{name}: {left:?}, player {:?}", machine.mission.as_ref().unwrap().player);
        let (mut steps, mut decided) = (0, None);
        // The triggers of the module let a minute pass after the last enemy has fallen.
        while machine.go_on(&Level) {
            steps += 1;
            let seconds = steps as f32 * STEP;
            left = [0, 1].map(|team| machine.mission.as_ref().map_or(0, |_| count(&machine, team)));
            if steps % 600 == 0 && decided.is_none() {
                println!("  {seconds:.0} s: {left:?}");
            }
            if decided.is_none() && left.contains(&0) {
                decided = Some(seconds);
                println!("  decided after {seconds:.1} s: {left:?}");
            }
            assert!(seconds < 900.0, "it does not end: {left:?}");
        }
        let result = machine.state.campaign.mission_result;
        println!("  over after {:.1} s with the result {result}", steps as f32 * STEP);
        assert_eq!(result, i64::from(!ahead), "{name}");
        let missing: Vec<_> = machine.missing().map(|missing| missing.name()).collect();
        let mistakes: Vec<_> =
            machine.mistakes().map(|own| (own.operation, own.why.en.clone())).collect();
        println!("  not there yet: {missing:?}\n  mistakes: {mistakes:?}");
        assert!(machine.stopped().is_none(), "{:?}", machine.stopped());
    }
}
