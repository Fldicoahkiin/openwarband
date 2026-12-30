//! People who come into a mission while it goes on are drawn, and those who go are not.
//!
//! `OPENWARBAND_GAME` names the folder of the game.

use openwarband_play::Language;
use openwarband_render::DeviceOptions;
use openwarband_script::Handed;
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    session::{Campaign, Session, Setup},
    sound::Listening,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    time::{Duration, Instant},
};

fn setup(game: PathBuf) -> Setup {
    let module = game.join("Modules").join("Native");
    let files = std::env::temp_dir().join("openwarband-arrivals");
    Setup {
        plugins: vec![],
        only: vec![],
        language: Language::English,
        settings: None,
        over: None,
        campaign: Some(Campaign {
            module,
            files,
            saves: None,
            language: "en".into(),
            first_menu: true,
            online: None,
            join: None,
        }),
        visit: Some(Visit { game, module: "Native".into(), place: Place::default() }),
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: DeviceOptions::default(),
        visuals: None,
        remaster: vec![],
        size: [320, 180],
        listening: Listening::default(),
        agent: None,
    }
}

/// Runs an operation of the module, as a script does.
fn call(session: &Session, name: &str, values: &[i64]) {
    let mut world = session.play.plugins.world_mut();
    let machine = &mut world.module.as_mut().unwrap().machine;
    machine.call(name, &values.iter().copied().map(Handed::Number).collect::<Vec<_>>()).unwrap();
}

/// Agents who are in the mission, and those of them who can be seen.
fn agents(session: &mut Session) -> [BTreeSet<usize>; 2] {
    let there: BTreeSet<usize> = {
        let world = session.play.plugins.world();
        world.mission().unwrap().agents.iter().collect()
    };
    let stage = session.drawer.stage_mut().unwrap();
    let seen = there.iter().copied().filter(|agent| stage.is_dressed(*agent)).collect();
    [there, seen]
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn whoever_comes_into_a_battle_is_drawn() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game");
    let mut setup = setup(game.into());
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    session.drawer.hurry();
    let number = |session: &Session, wanted: &str| {
        let world = session.play.plugins.world();
        let data = world.module.as_ref().unwrap().machine.data();
        let missions = data.missions.iter().position(|own| own.id == wanted);
        missions.or(data.names.scenes.iter().position(|own| own == wanted)).expect(wanted) as i64
    };
    // Nobody comes by the records of this one.
    let (mission, scene) =
        (number(&session, "mst_multiplayer_dm"), number(&session, "scn_multi_scene_1"));
    session.play.plugins.world_mut().module.as_mut().unwrap().machine.quick_start();
    call(&session, "set_jump_mission", &[mission]);
    call(&session, "jump_to_scene", &[scene, 0]);
    call(&session, "change_screen_mission", &[]);
    let next = |session: &mut Session| {
        session.play.frame(openwarband_play::Ticks::STEP);
        session.follow_mission();
        session.report(None);
        session.draw(1.0).unwrap();
    };
    next(&mut session);
    next(&mut session);
    assert_eq!(agents(&mut session), [BTreeSet::new(), BTreeSet::new()]);

    // Reinforcements: forty people of twenty troops, some of them on horses, in two waves.
    for wave in 0..2i64 {
        for n in 0..40i64 {
            call(&session, "entry_point_get_position", &[1, n % 32]);
            call(&session, "set_spawn_position", &[1]);
            call(&session, "spawn_agent", &[40 + n % 20 + wave * 20]);
        }
        let [there, seen] = agents(&mut session);
        assert!(there.len() >= 40 && seen.len() < there.len());
        let (mut pictures, mut longest) = (0, Duration::ZERO);
        loop {
            let begun = Instant::now();
            next(&mut session);
            longest = longest.max(begun.elapsed());
            pictures += 1;
            let [there, seen] = agents(&mut session);
            if there == seen {
                break;
            }
            assert!(pictures < 2000, "{} of {} are drawn", seen.len(), there.len());
        }
        println!("wave {wave}: {pictures} pictures, the longest took {longest:?}");
        // They have come one after the other, and no picture has waited for all of them.
        assert!(pictures > 1);
        // Whoever goes is not drawn any more, and whoever has fallen still is.
        let [there, _] = agents(&mut session);
        let (gone, fallen) = (*there.first().unwrap(), *there.last().unwrap());
        {
            let mut world = session.play.plugins.world_mut();
            let mission = world.module.as_mut().unwrap().machine.mission.as_mut().unwrap();
            mission.agents.there[gone] = false;
            mission.hurt(fallen, 1e6, false);
        }
        next(&mut session);
        let [_, seen] = agents(&mut session);
        assert!(!seen.contains(&gone) && seen.contains(&fallen));
        assert!(!session.drawer.stage_mut().unwrap().is_dressed(gone));
    }
}
