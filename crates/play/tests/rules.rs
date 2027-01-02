//! Rules of the engine that plugins and modules decide.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use glam::{Vec3, Vec3Swizzles};
use openwarband_mission::{
    Able, Actions, Arrival, Blow, Defence, Frame, Gear, Hurts, Item, ItemKind, Kind, Mission,
    Origin, Rule, Rulebook, Side, Way,
};
use openwarband_play::{Host, Module, Play, Ticks, World};
use openwarband_script::Decider;
use small::Module as Small;
use std::sync::Arc;
use support::{Folder, log, steps, texts};

const ACTIONS: &str = "2
 stand_single 0 0  1
  1.0 clip 0 30 268435456 0 0.0 0.0 0.0 0.0 
 run_forward 0 0  1
  1.0 clip 0 30 268435456 0 0.0 0.0 0.0 0.0 
";
const SWORD: &str = "itemsfile version 3
1
 itm_sword Sword Swords 1 sword 0 2 14 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 
 0
0
";

/// Two enemies 60 metres from each other, who go for each other. Those of team 0 have 50 points, and armor of 0.
fn mission() -> Mission {
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", ACTIONS)).unwrap();
    let rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", SWORD)));
    let mut mission = Mission::new(Arc::new(rules), 0, 0);
    mission.set_relation(0, 1, -1);
    for team in [0, 1] {
        let mut gear = Gear::default();
        gear.items[0] = Some(Item::new(&mission.rules.items, 0, 0));
        let who = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
            able: Able::default(),
            at: Frame::upright(Vec3::new(10.0, 60.0, 0.0) * team as f32, 0.0),
            health: 50.0,
            side: Side { team, group: team, ..Side::default() },
            gear,
            scale: 1.0,
        };
        let id = mission.arrive(who).unwrap();
        mission.agents.minds[id].alarmed = true;
    }
    mission
}

fn game(folder: &Folder, module: Small, plugin: &str) -> Play {
    module.write(&folder.0.join("modules/Small"));
    folder.write("plugins/test/main.lua", plugin);
    let mut options = folder.options();
    options.folders = vec![folder.0.join("plugins")];
    let mut module = Module::open(&folder.0.join("modules/Small")).unwrap();
    module.machine.mission = Some(Box::new(mission()));
    let enter = |world: &mut World| {
        world.enter(module);
        let corners = [[-90.0, -90.0], [90.0, -90.0], [0.0, 200.0]];
        world.scene.add_shape(&corners.map(|[x, y]| Vec3::new(x, y, 0.0)), "grass");
    };
    let mut play = Play::new(Host::with_world(options, enter).unwrap());
    steps(&mut play, 1);
    play
}

/// How fast both go.
fn fast(play: &Play) -> [f32; 2] {
    let world = play.plugins.world();
    let mission = world.mission().unwrap();
    [0, 1].map(|id| mission.agents.bodies[id].speed.xy().length())
}

fn deciders(play: &Play, rule: Rule) -> Vec<Decider> {
    play.plugins.world().module.as_ref().unwrap().machine.deciders(rule)
}

#[test]
fn a_plugin_decides_how_fast_people_go_and_can_ask_the_game_meanwhile() {
    let folder = Folder::new("rules-speed");
    let plugin = "game.rules.speed = function(agent, usual)
	if game.op.agent_get_team(agent) == 0 then return 1.5 end
end
print(game.rules.speed ~= nil, game.rules.damage)";
    let mut play = game(&folder, Small::default(), plugin);
    assert_eq!(log(&mut play), ["true\tnil"]);
    assert_eq!(deciders(&play, Rule::Speed), [Decider::Plugin("test".into()), Decider::Engine]);
    steps(&mut play, 180);
    let [own, other] = fast(&play);
    assert!((own - 1.5).abs() < 0.01 && other > 2.8, "{own} and {other}");
}

#[test]
fn a_function_with_a_mistake_is_left_out_from_then_on_and_the_log_says_where_it_is() {
    let folder = Folder::new("rules-mistake");
    let plugin = "local count = 0
game.rules.speed = function(agent, usual)
	count = count + 1
	if count > 50 then return usual + nothing end
	return 1
end
plugin.on_step(function(step) if step.number == 200 then print(count) end end)";
    let mut play = game(&folder, Small::default(), plugin);
    steps(&mut play, 20);
    assert!(fast(&play)[0] <= 1.01);
    steps(&mut play, 180);
    let lines = log(&mut play);
    let problems = play.plugins.problems();
    let [mistake] = &problems[..] else { panic!("{}", texts(&problems)) };
    assert_eq!((mistake.file.as_deref(), mistake.line), (Some("test/main.lua"), Some(4)));
    assert!(mistake.what.contains("nothing"), "{}", mistake.what);
    // It was not called again, and both run as usual.
    assert!(lines.iter().any(|line| line == "51"), "{lines:?}");
    assert!(fast(&play)[0] > 3.0);
    assert_eq!(deciders(&play, Rule::Speed), [Decider::Engine]);
}

#[test]
fn a_rule_has_a_name_and_is_a_function() {
    let folder = Folder::new("rules-names");
    let plugin = "print(pcall(function() game.rules.sped = print end))
print(pcall(function() game.rules.speed = 5 end))
game.rules.target = function() return -1 end
game.rules.target = nil
print(game.rules.target)";
    let mut play = game(&folder, Small::default(), plugin);
    let lines = log(&mut play);
    assert!(lines[0].contains("main.lua:1: ") && lines[0].contains("Did you mean `speed`"));
    assert!(lines[1].contains("main.lua:2: ") && lines[1].contains("a rule is a function"));
    assert_eq!(lines[2], "nil");
    assert_eq!(deciders(&play, Rule::Target), [Decider::Engine]);
}

#[test]
fn a_script_of_the_module_decides_and_plugins_come_before_it() {
    let folder = Folder::new("rules-script");
    // In hundredths. For the other one it fails, so that he goes as usual.
    let module = Small::default().script(
        "cf_rule_speed",
        "store_script_param :agent 1\nstore_script_param $usual 2\nassign reg0 200\neq :agent 0",
    );
    let plugin = "plugin.on_step(function(step)
	if step.number == 200 then game.rules.speed = function(agent) if agent == 1 then return 1 end end end
end)";
    let mut play = game(&folder, module, plugin);
    let script = Decider::Script("cf_rule_speed".into());
    assert_eq!(deciders(&play, Rule::Speed), [script.clone(), Decider::Engine]);
    steps(&mut play, 180);
    let [own, other] = fast(&play);
    assert!((own - 2.0).abs() < 0.01 && other > 2.8, "{own} and {other}");
    // What the script leaves in a register is not seen elsewhere.
    let first = play.plugins.world().module.as_ref().unwrap().machine.state.registers[0];
    assert_eq!(first, 0);
    steps(&mut play, 100);
    let [own, other] = fast(&play);
    assert!((own - 2.0).abs() < 0.01 && (other - 1.0).abs() < 0.01, "{own} and {other}");
    let plugin = Decider::Plugin("test".into());
    assert_eq!(deciders(&play, Rule::Speed), [plugin, script, Decider::Engine]);
}

#[test]
fn a_plugin_decides_what_a_strike_does() {
    let folder = Folder::new("rules-damage");
    let plugin = "game.rules.damage = function(by, to, weapon, way, points, hurts)
	print(by, to, weapon, way, points, hurts)
	return points * 2, 2
end";
    let mut play = game(&folder, Small::default(), plugin);
    let blow = Blow {
        by: 1,
        to: 0,
        weapon: Some(Item::new(&mission().rules.items, 0, 0)),
        missile: None,
        horse: None,
        way: Way::Over,
        hurts: Hurts::Cut,
        raw: 12.0,
        damage: 12.0,
        at: Vec3::Z,
        from: Vec3::Y,
        along: Vec3::NEG_Y,
        bone: 8,
        blocked: false,
        beyond: 0.0,
        met: Defence::None,
        pierces: false,
        how: Default::default(),
    };
    play.plugins
        .world_mut()
        .module
        .as_mut()
        .unwrap()
        .machine
        .mission
        .as_mut()
        .unwrap()
        .add_blow(blow);
    steps(&mut play, 1);
    assert_eq!(log(&mut play), ["1\t0\t0\t3\t12\t0"]);
    let world = play.plugins.world();
    // Of the 24 points, one without armor feels nine tenths or more.
    let left = world.mission().unwrap().agents.lives[0].health;
    assert!((26.0..28.4).contains(&left), "{left}");
}

#[test]
fn rules_that_take_too_long_together_are_taken_back() {
    let folder = Folder::new("rules-late");
    // Each call is short, and all of them in a step are not.
    let plugin = "local calls = 0
game.rules.speed = function()
	calls = calls + 1
	local x = 0
	for i = 1, 3e6 do x = (x + i * 1.5) % 7 end
	return 1 + x * 0
end
plugin.on_step(function(step) if step.number == 60 then print(calls < 100, game.rules.speed) end end)";
    let module = Small::default();
    module.write(&folder.0.join("modules/Small"));
    folder.write("plugins/test/main.lua", plugin);
    let mut options = folder.options();
    options.folders = vec![folder.0.join("plugins")];
    options.step_limit = std::time::Duration::from_millis(1);
    let mut module = Module::open(&folder.0.join("modules/Small")).unwrap();
    module.machine.mission = Some(Box::new(mission()));
    let mut play =
        Play::new(Host::with_world(options, |world: &mut World| world.enter(module)).unwrap());
    steps(&mut play, 61);
    let lines = log(&mut play);
    assert!(lines.iter().any(|line| line == "true\tnil"), "{lines:?}");
    let problems = play.plugins.problems();
    let [late] = &problems[..] else { panic!("{}", texts(&problems)) };
    assert_eq!(late.plugin, "test");
    assert!(late.what.contains("too long") || late.what.contains("took longer"), "{}", late.what);
    assert_eq!(deciders(&play, Rule::Speed), [Decider::Engine]);
}

#[test]
fn a_plugin_that_is_stopped_gives_all_of_its_rules_back() {
    let folder = Folder::new("rules-stopped");
    // Nothing of the game may be changed while a picture is made, so that one rule cannot be replaced.
    let plugin = "game.rules.speed = function() return 1 end
game.rules.flee = function() return 0 end
plugin.on_frame(function()
	print(pcall(function() game.rules.speed = function() return 2 end end))
end)";
    let mut play = game(&folder, Small::default(), plugin);
    play.plugins.frame(Ticks(0), Ticks::from_seconds(0.02), 0.0, [0.0; 2]);
    let lines = log(&mut play);
    assert!(lines.iter().any(|line| line.starts_with("false")), "{lines:?}");
    let own = [Decider::Plugin("test".into()), Decider::Engine];
    assert_eq!(
        (deciders(&play, Rule::Speed), deciders(&play, Rule::Flee)),
        (own.to_vec(), own.to_vec())
    );
    std::fs::write(folder.0.join("plugins/test/main.lua"), "").unwrap();
    play.plugins.reload("test");
    steps(&mut play, 1);
    assert_eq!(deciders(&play, Rule::Speed), [Decider::Engine]);
    assert_eq!(deciders(&play, Rule::Flee), [Decider::Engine]);
}
