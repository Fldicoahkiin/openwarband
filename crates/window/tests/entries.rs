//! Who stands where at the beginning of missions of Native, and what he has in his hands, beside what the rules say.
//!
//! `OPENWARBAND_GAME` names the folder of the game.

use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_mission::{AgentId, Kind, Mission};
use openwarband_play::{Folder, Language, Ticks};
use openwarband_render::DeviceOptions;
use openwarband_script::{Handed, Machine, Stack, Thing};
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    session::{Campaign, Session, Setup},
    sound::Listening,
};
use std::{collections::BTreeMap, path::PathBuf};

/// `mtef_`, as far as the test works with them.
const DEFENDERS: i64 = 0x40;
const ATTACKERS: i64 = 0x80;
const EXACT: i64 = 0x200_0000;
const TEAMS: i64 = 0x7000;

/// Metres to the right and back to the next one, and how many are in a row.
const APART: f32 = 1.2;
const BEHIND: f32 = 1.8;
const ROW: usize = 11;

fn setup(game: PathBuf) -> Setup {
    let module = game.join("Modules").join("Native");
    let files = std::env::temp_dir().join("openwarband-entries");
    Setup {
        plugins: vec![],
        only: vec![],
        language: Language::English,
        settings: None,
        over: None,
        campaign: Some(Campaign {
            module: Folder::new(module),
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
        performance: None,
        agent: None,
    }
}

fn with<T>(session: &Session, does: impl FnOnce(&mut Machine) -> T) -> T {
    does(&mut session.play.plugins.world_mut().module.as_mut().unwrap().machine)
}

fn call(machine: &mut Machine, name: &str, values: &[i64]) {
    machine.call(name, &values.iter().copied().map(Handed::Number).collect::<Vec<_>>()).unwrap();
}

fn number(machine: &Machine, wanted: &str) -> i64 {
    let data = machine.data();
    let missions = data.missions.iter().position(|own| own.id == wanted);
    let others = [&data.names.scenes, &data.names.troops].map(|names| {
        let wanted = |own: &String| own == wanted;
        names.iter().position(wanted)
    });
    missions.or(others[0]).or(others[1]).expect(wanted) as i64
}

fn next(session: &mut Session) {
    session.play.frame(Ticks::STEP);
    session.follow_mission();
    session.report(None);
}

/// Goes into a mission that `before` makes ready, and holds it at the moment when it has begun.
fn begin(session: &mut Session, (mission, scene): (&str, &str), before: impl FnOnce(&mut Machine)) {
    with(session, |machine| {
        let (mission, scene) = (number(machine, mission), number(machine, scene));
        call(machine, "modify_visitors_at_site", &[scene]);
        call(machine, "reset_visitors", &[]);
        before(machine);
        call(machine, "set_jump_mission", &[mission]);
        call(machine, "jump_to_scene", &[scene, 0]);
        call(machine, "change_screen_mission", &[]);
        // Nobody moves before somebody has looked.
        call(machine, "sleep_ms", &[250]);
    });
    for _ in 0..4 {
        next(session);
        if with(session, |machine| machine.mission.is_some()) {
            return;
        }
    }
    panic!("{mission} does not begin in {scene}");
}

fn people(mission: &Mission) -> Vec<AgentId> {
    let agents = &mission.agents;
    agents.iter().filter(|id| agents.kinds[*id] == Kind::Human).collect()
}

/// Tells who has come, and looks whether everybody stands where the next one of his point has to stand. The answer is how
/// many have come by each record, and how many of them stand exactly in their rows.
fn stand(machine: &Machine, name: &str) -> (BTreeMap<i64, usize>, [usize; 2]) {
    let mission = machine.mission.as_ref().unwrap();
    let agents = &mission.agents;
    let records = &machine.data().missions[mission.template as usize].records;
    let mut lines: BTreeMap<i64, usize> = BTreeMap::new();
    let mut points: BTreeMap<i64, Vec<Vec3>> = BTreeMap::new();
    let (mut exact, mut all) = (0, 0);
    println!("{name}: {} people", people(mission).len());
    for id in people(mission) {
        let (own, at) = (agents.origins[id], agents.bodies[id].at);
        *lines.entry(own.entry).or_default() += 1;
        let point = records[own.entry as usize].entry;
        let first = mission.entry(point).unwrap().frame;
        let before = points.entry(point).or_default();
        let (n, row) = (before.len() % ROW, before.len() / ROW);
        let left = if row % 2 == 1 { 0.6 } else { 0.0 };
        let wanted = Vec3::new(n as f32 * APART - left, row as f32 * -BEHIND, 0.0);
        let off = (at - first.at - first.axes * wanted).xy().length();
        all += 1;
        exact += usize::from(off < 0.01);
        // Whoever cannot stand there is close to the one before him, or at the beginning of a row behind him.
        if let Some(last) = before.last().filter(|_| off >= 0.01) {
            let step = at - *last;
            let is_close = step.xy().abs().cmple(Vec2::splat(0.601)).all();
            let goes_on = (step.xy().length() - APART).abs() < 0.01;
            let back = (first.axes.transpose() * (at - before[0])).y;
            let rows = -back / BEHIND;
            let is_row = before.iter().any(|one| {
                let off = first.axes.transpose() * (at - *one);
                let rows = (-off.y / BEHIND).round();
                (off.y + rows * BEHIND).abs() < 0.01 && off.x.abs() < 0.61 && rows <= 9.0
            });
            assert!(is_close || goes_on || is_row, "{name}: {id} at {at}, {rows} rows behind");
            assert!(step.z.abs() < 2.0 || is_row, "{name}: {id} is {} higher", step.z);
        }
        before.push(at);
        if all <= 3 || machine.state.campaign.player_troop == own.troop {
            println!(
                "  {id}: {} by record {} at point {point}, team {}, {:.1} {:.1} {:.1}, holds {:?}",
                machine.data().names.troops[own.troop as usize],
                own.entry,
                agents.sides[id].team,
                at.x,
                at.y,
                at.z,
                agents.gear[id].held
            );
        }
    }
    for (line, count) in &lines {
        let record = &records[*line as usize];
        let point = mission.entry(record.entry).unwrap().frame.at;
        println!(
            "  record {line}: {count} at point {} ({:.1} {:.1})",
            record.entry, point.x, point.y
        );
    }
    println!("  {exact} of {all} stand exactly in their rows");
    (lines, [exact, all])
}

/// Everybody who has come by himself has empty hands. The player has his weapon only where he fights.
fn hands(machine: &Machine, player_is_armed: bool) {
    let mission = machine.mission.as_ref().unwrap();
    for id in people(mission) {
        let held = mission.agents.gear[id].held;
        let is_armed = held != [None; 2];
        assert_eq!(is_armed, player_is_armed && mission.player == Some(id), "{id}: {held:?}");
    }
}

fn stack(troop: i64, count: i64) -> Stack {
    Stack { troop, count, ..Stack::default() }
}

/// Puts an enemy in front of the player, both with soldiers of these troops. The answer is the number of his party.
fn meet(machine: &mut Machine, own: &[(&str, i64)], theirs: &[(&str, i64)], attacks: bool) -> i64 {
    let player = machine.state.campaign.player_troop;
    let members = |machine: &Machine, all: &[(&str, i64)]| {
        all.iter().map(|(name, count)| stack(number(machine, name), *count)).collect::<Vec<_>>()
    };
    let [own, theirs] = [own, theirs].map(|all| members(machine, all));
    machine.state.campaign.parties[0].members = [vec![stack(player, 1)], own].concat();
    let looters = machine.data().names.templates.iter().position(|own| own == "pt_looters");
    call(machine, "spawn_around_party", &[0, looters.unwrap() as i64]);
    let enemy = machine.state.registers[0];
    machine.state.campaign.parties[enemy as usize].members = theirs;
    machine.state.campaign.shown.met.attacks = !attacks;
    call(machine, "set_encountered_party", &[enemy]);
    call(machine, "select_enemy", &[0]);
    enemy
}

/// How many a record brings by the rule for battles.
fn by_rule(machine: &Machine, number: i64, is_enemy: bool, left: i64) -> usize {
    let advantage = machine.mission.as_ref().unwrap().advantage as f64;
    let advantage = if is_enemy { -advantage } else { advantage };
    let share = ((15.0 + advantage) / 15.0).clamp(0.2, 2.5);
    let size = machine.options.battle_size as f64 / 1000.0;
    let count = (number as f64 * share * (1.25 + 4.0 * size)).round() as i64;
    count.max(1).min(left) as usize
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn missions_of_native_begin_as_the_rules_say() {
    let game: PathBuf =
        std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game").into();
    let mut setup = setup(game);
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    session.drawer.hurry();
    with(&session, |machine| {
        machine.quick_start();
        // A sword and a shield for the player.
        let player = machine.state.campaign.player_troop as usize;
        let item = |name: &str| {
            let item = machine.data().names.items.iter().position(|own| own == name).unwrap();
            Some(Thing { item: item as i64, modifier: 0, amount: 0 })
        };
        let things = [item("itm_sword_medieval_a"), item("itm_tab_shield_heater_a")];
        machine.state.campaign.troops[player].things = things.into();
    });

    // A battle on the map, 60 against 90. The player attacks.
    begin(&mut session, ("mst_lead_charge", "scn_random_scene_plain"), |machine| {
        let own = [("trp_swadian_knight", 20), ("trp_swadian_crossbowman", 39)];
        meet(machine, &own, &[("trp_looter", 60), ("trp_mountain_bandit", 30)], true);
    });
    with(&session, |machine| {
        let (lines, [exact, all]) = stand(machine, "a battle");
        // 1 − 90 / 60, and no tactics.
        assert_eq!(machine.mission.as_ref().unwrap().advantage, -1);
        let wanted = [(0, by_rule(machine, 12, true, 90)), (2, by_rule(machine, 12, false, 60))];
        assert_eq!(wanted.map(|own| own.1), [34, 29]);
        // Chance may leave somebody out for a step or two.
        for (line, count) in wanted {
            assert!((count - 3..=count).contains(&lines[&line]), "{line}: {lines:?}");
        }
        // The ground is steep there.
        assert!(exact * 2 > all);
        hands(machine, true);
        let mission = machine.mission.as_ref().unwrap();
        let [one, other] = [1, 4].map(|point| mission.entry(point).unwrap().frame);
        // Along the way from one side to the other, whatever lies beside it: 218.6 metres, give or take 4.2.
        let apart = (other.at - one.at).dot(one.axes * Vec3::Y);
        println!("  {apart:.1} metres between both sides");
        assert!((214.4..222.8).contains(&apart));
    });
    for _ in 0..120 {
        next(&mut session);
    }
    with(&session, |machine| {
        let mission = machine.mission.as_ref().unwrap();
        let all = people(mission);
        let armed = all.iter().filter(|id| mission.agents.gear[**id].held != [None; 2]).count();
        println!(
            "  after two seconds {} have come, and {armed} have a weapon in their hands",
            all.len()
        );
        assert_eq!((all.len(), armed), (63, 63));
    });

    // A castle whose walls are stormed with ladders, 100 against 60.
    begin(&mut session, ("mst_castle_attack_walls_ladder", "scn_castle_1_exterior"), |machine| {
        let own = [("trp_swadian_footman", 99)];
        meet(machine, &own, &[("trp_nord_footman", 40), ("trp_nord_archer", 20)], true);
    });
    with(&session, |machine| {
        let (lines, _) = stand(machine, "a siege");
        // round(100 / 60 − 1).
        assert_eq!(machine.mission.as_ref().unwrap().advantage, 1);
        assert_eq!(by_rule(machine, 12, false, 100), 34);
        assert!((32..=34).contains(&lines[&0]), "{lines:?}");
        // Seven at point 11, and one each on the wall, each of them by the same rule. Those are archers.
        let records = &machine.data().missions[machine.mission.as_ref().unwrap().template as usize];
        let archer = number(machine, "trp_nord_archer");
        let mission = machine.mission.as_ref().unwrap();
        let mut left = 60;
        for (line, record) in (0..).zip(&records.records) {
            let came = lines.get(&line).copied().unwrap_or(0);
            if record.flags & (DEFENDERS | EXACT) != DEFENDERS || record.most == 0 {
                assert!(record.flags & ATTACKERS != 0 || came == 0);
                continue;
            }
            let count = by_rule(machine, record.most, true, left);
            left -= came as i64;
            assert!(came <= count && came + 3 > count, "{line}: {came} of {count}");
        }
        let on_the_wall = people(mission).into_iter().filter(|id| {
            let line = mission.agents.origins[*id].entry;
            line >= 5 && records.records[line as usize].flags & 0x2_0000 != 0
        });
        let on_the_wall: Vec<_> = on_the_wall.collect();
        assert!(!on_the_wall.is_empty());
        assert!(on_the_wall.iter().all(|id| mission.agents.origins[*id].troop == archer));
        hands(machine, true);
    });

    // A town with some people in its streets, and the player at its gate.
    let mut streets = vec![];
    begin(&mut session, ("mst_town_center", "scn_town_1_center"), |machine| {
        call(machine, "set_jump_entry", &[1]);
        for (line, troop) in (9..13).zip(["trp_town_walker_1", "trp_town_walker_2"].repeat(2)) {
            let troop = number(machine, troop);
            call(machine, "set_visitors", &[line, troop, 3]);
            streets.push((line, troop));
        }
    });
    with(&session, |machine| {
        let (lines, [exact, all]) = stand(machine, "a town");
        assert!(streets.iter().all(|(line, _)| lines[line] == 3), "{lines:?}");
        assert!(exact * 10 > all * 8);
        let mission = machine.mission.as_ref().unwrap();
        let player = mission.player.unwrap();
        assert_eq!(mission.agents.origins[player].entry, 1);
        // Each one has another face, and the same one the next time.
        let (seed, scene) = (machine.state.campaign.seed, mission.scene);
        for id in people(mission) {
            let own = mission.agents.origins[id];
            if streets.contains(&(own.entry, own.troop)) {
                let first = 147 * seed + 79 * scene + 37 * own.entry;
                assert!((0..3).any(|n| i64::from(own.dna) == first + 19 * n), "{own:?}");
            }
        }
        hands(machine, false);
    });

    // A tavern with those who live there by `troops.txt`.
    begin(&mut session, ("mst_town_default", "scn_town_1_tavern"), |machine| {
        call(machine, "set_jump_entry", &[0]);
    });
    with(&session, |machine| {
        let (lines, _) = stand(machine, "a tavern");
        let mission = machine.mission.as_ref().unwrap();
        let records = &machine.data().missions[mission.template as usize].records;
        let mut wanted = BTreeMap::from([(0, 1)]);
        for (line, record) in (0..).zip(records) {
            let lives = |site: &&i64| {
                **site & 0xffff == mission.scene && **site >> 16 & 0xff == record.entry
            };
            let count = machine.data().sites.iter().filter(lives).count() as i64;
            if record.flags & 4 != 0 && count > 0 && line != 0 {
                wanted.insert(line, count.min(record.most) as usize);
            }
        }
        assert!(wanted.len() > 1, "{wanted:?}");
        assert_eq!(lines, wanted);
        hands(machine, false);
    });
    for _ in 0..120 {
        next(&mut session);
    }
    // Nobody is alarmed there, so that nobody takes a weapon.
    with(&session, |machine| hands(machine, false));

    // An arena, where everybody gets his weapons from the record.
    begin(&mut session, ("mst_arena_melee_fight", "scn_town_1_arena"), |machine| {
        let player = machine.state.campaign.player_troop;
        let fighter = number(machine, "trp_regular_fighter");
        call(machine, "set_visitor", &[0, player]);
        for line in 1..16 {
            call(machine, "set_visitor", &[line, fighter]);
        }
    });
    with(&session, |machine| {
        let (lines, [exact, all]) = stand(machine, "an arena");
        // Somebody lives there who looks after it.
        assert_eq!((lines.len(), lines.keys().last(), exact, all), (17, Some(&52), 17, 17));
        let mission = machine.mission.as_ref().unwrap();
        let records = &machine.data().missions[mission.template as usize].records;
        for id in people(mission) {
            let record = &records[mission.agents.origins[id].entry as usize];
            let team = (record.flags & TEAMS) >> 12;
            assert_eq!(i64::from(mission.agents.sides[id].team), team - 1);
            // Everything that the record has fits somewhere, and the weapons are in its order.
            let agents = &mission.agents;
            let horse = agents.riding[id].horse.and_then(|horse| agents.gear[horse].items[8]);
            let gear: Vec<i64> = (agents.gear[id].items.iter().flatten().chain(&horse))
                .map(|own| own.kind.into())
                .collect();
            let has = |item: &i64| gear.contains(item);
            assert!(record.items.iter().all(has), "{id}: {:?} {gear:?}", record.items);
        }
        hands(machine, true);
    });
}
