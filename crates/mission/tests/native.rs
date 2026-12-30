//! A fight with the tables, movements and bodies of the original. `OPENWARBAND_GAME` names its folder.

use glam::Vec3;
use openwarband_assets::Library;
use openwarband_mission::{
    Actions, Arrival, Clips, FIGHTING, Fighting, Figure, Frame, Gear, Item, ItemKind, Kind, Level,
    Mission, Origin, Rulebook, STEP, Side, Skeleton, Way, capsules,
};
use openwarband_module::Settings;
use openwarband_table::Parameters;
use std::{path::PathBuf, sync::Arc};

/// Strikes of all four ways with these weapons, at somebody without armor who stands still, from so many
/// metres away: which bone each of them hits.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn weapons_of_the_original_hit_where_they_should() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let module = game.join("Modules/Native");
    let library = Library::open(&game, "Native").unwrap();
    let table = |name: &str| {
        openwarband_module::read(name, std::fs::read(module.join(name)).unwrap()).unwrap()
    };
    let actions = Actions::new(&table("actions.txt")).unwrap();
    let (clips, _) = Clips::new(&actions, |name| library.clip(name).ok());
    let mut rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt")));
    let bodies = std::fs::read_to_string(game.join("Data/skeleton_bodies.xml")).unwrap();
    rules.figure = Some(Figure {
        skeleton: Skeleton::new(library.skeleton("skel_human").unwrap()),
        clips,
        capsules: capsules(&bodies, "skel_human"),
        item: 19,
        hands: [13, 18],
    });
    let rules = Arc::new(rules);

    let mut parameters = Parameters::of(&FIGHTING);
    let settings = Settings::read(&std::fs::read(module.join("module.ini")).unwrap());
    assert!(settings.tune("module.ini", "Native", &mut parameters).is_empty());
    assert_eq!(Fighting::of(&parameters), Fighting::default());

    let hit = |weapon: Option<&str>, way: Way, far: f32| {
        let mut mission = Mission::new(rules.clone(), 0, 0);
        for team in 0..2 {
            let mut gear = Gear::default();
            let wanted = weapon.filter(|_| team == 0);
            gear.items[0] = wanted.map(|name| {
                let kind = rules.items.iter().position(|kind| kind.id == name).expect(name);
                Item::new(&rules.items, kind as u32, 0)
            });
            let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
                able: Default::default(),
                at: Frame::upright(Vec3::Y * far * team as f32, yaw),
                health: 1000.0,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            mission.arrive(who).unwrap();
        }
        if weapon.is_some() {
            mission.hold(0, Some(0));
        }
        mission.set_relation(0, 1, -1);
        mission.agents.controls[0].attack = Some(way);
        for n in 0..(3.0 / STEP) as usize {
            if n == (1.0 / STEP) as usize {
                mission.agents.controls[0].attack = None;
            }
            mission.step(&Level);
            if let Some(blow) = mission.take_blows().first() {
                let when = mission.agents.doing[0].channels[1].progress;
                return Some((blow.bone, blow.at.z, blow.raw, when));
            }
        }
        None
    };
    // Not every weapon can strike every way.
    let can = |weapon: Option<&str>, way: Way| {
        let kind = weapon.and_then(|name| rules.items.iter().find(|kind| kind.id == name));
        let bits = [0x111, 0x444, 0x888, 0x222][way as usize];
        kind.is_none_or(|kind| kind.capabilities & bits != 0)
    };
    let mut wrong = vec![];
    for (weapon, near, beyond) in [
        (Some("itm_sword_medieval_a"), 1.0, 2.6),
        (Some("itm_two_handed_axe"), 1.1, 2.8),
        (Some("itm_quarter_staff"), 1.2, 3.2),
        (None, 0.75, 2.0),
    ] {
        for way in Way::ALL.into_iter().filter(|way| can(weapon, *way)) {
            let name = weapon.unwrap_or("fists");
            match hit(weapon, way, near) {
                Some((bone, height, raw, when)) => {
                    println!(
                        "{name} {way:?}: bone {bone}, {height:.2} m, {raw} points, at {when:.2}"
                    );
                    // Above the knees, and with some damage.
                    if !(0.5..2.0).contains(&height) || raw <= 0.0 {
                        wrong.push(format!("{name} {way:?} at {height} m with {raw}"));
                    }
                }
                None => wrong.push(format!("{name} {way:?} does not hit")),
            }
            if hit(weapon, way, beyond).is_some() {
                wrong.push(format!("{name} {way:?} hits from {beyond} m"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
