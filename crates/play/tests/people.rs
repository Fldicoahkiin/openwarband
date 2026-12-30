//! People who follow graphs, as plugins see them: the man of blocks from `examples/figure`.

#[allow(dead_code)]
mod support;

use glam::Vec3;
use openwarband_play::{Choice, ENGINE, FUNCTIONS, Host, Language, Options, Play};
use serde_json::{Value, json};
use std::{cell::RefCell, path::Path};
use support::{FIGURE, WRONG_NAMES, deep, log, no_problems, steps, texts, with_man as folder};

fn ask(play: &mut Play, path: &str, arguments: Value) -> Result<Value, String> {
    let function = FUNCTIONS.iter().find(|function| function.path == path).unwrap();
    play.plugins.ask(function, arguments.as_object().unwrap()).map_err(|why| why.en)
}

#[test]
fn somebody_walks_where_he_is_sent_and_is_drawn() {
    deep(|| {
        let folder = folder(
            "people-walk",
            r#"
            local man = plugin.person("man/man.lua", 1, 2, 0, 0)
            man:face(math.pi / 2)
            man:set("speed", 1.4)
            local kept = {}
            plugin.on_step(function(step)
                if step.number ~= 180 then return end
                local x, y, z, yaw = man:place()
                plugin.log("%.2f %.2f %.2f %.2f", x, y, z, yaw)
                local state = man:state(kept)
                plugin.log("%s %s %s", state == kept and "the same table" or "another", state.name, tostring(state.flies))
                plugin.log("%.1f %s", man:get("speed"), tostring(man:can("attack")))
                plugin.log("%s", tostring(man:state(nil, "upper")))
                local head = man:bone("head")
                plugin.log("%s", tostring(head.z > 1.3 and head.z < 1.6))
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 180);
        no_problems(&mut play);
        let log = log(&mut play);
        // Three seconds along X to the left, less the time to turn and to begin.
        let place: Vec<f64> = log[0].split(' ').map(|v| v.parse().unwrap()).collect();
        assert!((-3.3..-2.0).contains(&place[0]) && place[2].abs() < 0.01, "{place:?}");
        assert!((place[3] - 1.57).abs() < 0.02, "{place:?}");
        assert_eq!(log[1..], ["the same table walk false", "1.4 true", "nil", "true"]);
        let world = play.plugins.world();
        let (_, body) = world.bodies().next().unwrap();
        assert!(body.posed() && body.figure.names.contains(&"staff".to_owned()));
        // The program shows him from his model.
        assert!(body.figure.file.as_ref().unwrap().ends_with("man.glb"));
        let head = body.figure.names.iter().position(|name| name == "head").unwrap();
        assert!((body.bones()[head].place.x - place[0] as f32).abs() < 0.3);
    });
}

const FIGHT: &str = r#"
    local enemy = plugin.person("man/man.lua", 0, 0, 0, 0)
    local hero = plugin.target(0, 1.5, 0, 0.35, 1.8)
    local friend = plugin.person("man/man.lua", 0.5, 1.6, 0, math.pi)
    local names = { [enemy] = "enemy", [hero] = "hero", [friend] = "friend" }
    plugin.provide({ enemy = enemy, names = names })
    plugin.on_hit(function(who, other, hit)
        plugin.log("%s hits %s with %s in %s, %s", names[who], names[other], hit.with, hit.state, tostring(hit.bone ~= nil))
        assert(who == enemy and hit.speed > 1 and hit.blow > 0)
        hit.with = "changed"
        if other == friend then
            assert(other:send("struck", { dx = hit.dx, dy = 1, z = hit.z, push = 7, hold = 0.05, blow = hit.blow }))
            assert(not other:send("struck", { dy = 1, push = 7, blow = hit.blow }))
        end
    end)
    plugin.on_step(function(step)
        if step.number == 10 then enemy:send("attack") end
        if step.number == 100 then plugin.log("%s", friend:state().name) end
    end)
"#;

#[test]
fn every_plugin_hears_who_hits_whom_and_gets_the_same_objects() {
    deep(|| {
        let folder = folder("people-fight", FIGHT);
        folder
            .write(
                "other/plugin.lua",
                "return { id = 'other', version = '1', requires = { 'test' } }",
            )
            .write(
                "other/main.lua",
                r#"
                local test = plugin.use("test")
                plugin.on_hit(function(who, other, hit)
                    plugin.log("%s %s %s", tostring(who == test.enemy), test.names[other], hit.with)
                    who:hold(0.05)
                end)
                "#,
            );
        let mut play = folder.play();
        steps(&mut play, 100);
        no_problems(&mut play);
        let mut log = log(&mut play);
        assert_eq!(log.pop().unwrap(), "thrown");
        log.sort();
        assert_eq!(
            log,
            [
                "enemy hits friend with staff in strike, true",
                "enemy hits hero with staff in strike, false",
                "true friend staff",
                "true hero staff",
            ]
        );
    });
}

#[test]
fn whoever_flies_into_something_is_told_with_who_has_thrown_him() {
    deep(|| {
        let folder = folder(
            "people-bump",
            r#"
            plugin.set_parameter("crowd.knocks", true)
            plugin.scene.add_shape({ -9,4,0, 9,4,0, 9,4,9, -9,4,0, 9,4,9, -9,4,9 }, "brick")
            local hero = plugin.target(0, -2, 0, 0.35, 1.8)
            local one = plugin.person("man/man.lua", 0, 0, 0, 0)
            local two = plugin.person("man/man.lua", 0, 1.5, 0, math.pi)
            local names = { [hero] = "hero", [one] = "one", [two] = "two" }
            plugin.on_step(function(step)
                if step.number == 10 then one:send("struck", { dy = 1, push = 9, blow = 7, by = hero }) end
                if step.number == 200 then two:move(-5, 0, 0, 0) end
                if step.number == 210 then one:remove() two:send("struck", { dy = 1, push = 12, blow = 8 }) end
            end)
            plugin.on_bump(function(who, other, bump)
                assert(bump.speed >= 1 and #bump.with > 0)
                local about = other and ("push " .. tostring(bump.push > 0.8) .. ", bone " .. tostring(bump.bone ~= nil))
                    or ("push " .. tostring(bump.push) .. ", " .. bump.material .. (bump.nz > 0.7 and " floor" or " wall"))
                plugin.log("%s into %s: %s, blow %s by %s", names[who], names[other] or "nobody", about,
                    tostring(bump.blow), tostring(names[bump.by]))
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 190);
        let first = log(&mut play);
        assert_eq!(first[0], "one into two: push true, bone true, blow 7 by hero");
        // Whatever comes of it is still the hero's.
        assert!(first.len() > 2 && first.iter().all(|line| line.ends_with("blow 7 by hero")));
        steps(&mut play, 200);
        no_problems(&mut play);
        let second = log(&mut play);
        assert_eq!(second[0], "two into nobody: push nil, brick wall, blow 8 by nil");
        assert!(
            second[1..].contains(&"two into nobody: push nil, stone floor, blow 8 by nil".into())
        );
    });
}

#[test]
fn whose_blow_it_was_is_known_without_being_said() {
    deep(|| {
        let folder = folder(
            "people-by",
            r#"
            plugin.set_parameter("crowd.knocks", true)
            local striker = plugin.person("man/man.lua", 0, 0, 0, 0)
            local struck = plugin.person("man/man.lua", 0, 1.5, 0, math.pi)
            local other = plugin.person("man/man.lua", 0, 3.2, 0, math.pi)
            plugin.on_step(function(step) if step.number == 10 then striker:send("attack") end end)
            plugin.on_hit(function(who, whom, hit)
                if whom == struck then whom:send("struck", { dy = 1, push = 9, blow = hit.blow }) end
            end)
            plugin.on_bump(function(who, whom, bump)
                if whom then plugin.log("%s %s", tostring(who == struck and whom == other), tostring(bump.by == striker)) end
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 200);
        no_problems(&mut play);
        assert_eq!(log(&mut play), ["true true"]);
    });
}

#[test]
fn the_same_steps_give_the_same_bits() {
    deep(|| {
        let folder = folder("people-bits", FIGHT);
        let run = || {
            let mut play = folder.play();
            play.record();
            steps(&mut play, 150);
            no_problems(&mut play);
            play.recording().unwrap().results
        };
        let first = run();
        assert_eq!(first, run());
        // What people do is part of it.
        assert_ne!(first[20], first[21]);
    });
}

#[test]
fn a_ball_finds_people_and_targets() {
    deep(|| {
        let folder = folder(
            "people-ball",
            r#"
            local near = plugin.person("man/man.lua", 0, 1, 0, 0)
            local far = plugin.person("man/man.lua", 0, 3, 0, 0)
            local hero = plugin.target(0, 5, 0, 0.3, 1.8)
            local names = { [near] = "near", [far] = "far", [hero] = "hero" }
            local function told(list)
                local out = {}
                for i, met in ipairs(list) do out[i] = names[met.who] .. (met.bone and "" or " without a bone") end
                return table.concat(out, ", ")
            end
            local list = plugin.scene.people(0, -1, 1.2, 0.1, 0, 8, 0)
            plugin.log(told(list))
            local again = plugin.scene.people(0, -1, 1.2, 0.1, 0, 8, 0, { except = near, into = list })
            plugin.log(told(again) .. (again == list and ", in the same list" or ""))
            plugin.log(told(plugin.scene.people(0, -1, 1.2, 0.1, 0, 8, 0, { except = { near, hero } })))
            plugin.log("%d", #plugin.scene.people(0, 5, 1.5, 0.1, 0, 0, 0))
            hero:move(0, 5, 0, 0.9)
            plugin.log("%d", #plugin.scene.people(0, 5, 1.5, 0.1, 0, 0, 0))
            hero:move(0, 6, 0.8)
            plugin.log("%d", #plugin.scene.people(0, 6, 1.5, 0.1, 0, 0, 0))
            hero:remove()
            near:remove()
            plugin.log(told(plugin.scene.people(0, -1, 1.2, 0.1, 0, 8, 0)))
            "#,
        );
        let mut play = folder.play();
        no_problems(&mut play);
        let expected = [
            "near, far, hero without a bone",
            "far, hero without a bone, in the same list",
            "far",
            "1",
            "0",
            "1",
            "far",
        ];
        assert_eq!(log(&mut play), expected);
    });
}

#[test]
fn a_pose_that_is_read_is_one_that_a_body_takes() {
    deep(|| {
        let folder = folder(
            "people-pose",
            r#"
            local ffi = require("ffi")
            local man = plugin.person("man/man.lua", 0, 0, 0, 1)
            man:set("speed", 1.4)
            local room, list = ffi.new("float[?]", #man.names * 10), {}
            plugin.on_step(function(step)
                if step.number ~= 30 then return end
                local values = man:get_pose()
                assert(ffi.sizeof(values) == #man.names * 10 * 8)
                assert(man:get_pose(room) == room and man:get_pose(list) == list and #list == #man.names * 10)
                local bone = man:bone("chest")
                local at = (man.bones.chest - 1) * 10
                assert(values[at] == bone.x and values[at + 6] == bone.qw and list[at + 1] == bone.x)
                assert(math.abs(room[at] - bone.x) < 1e-6)
                -- Another body, without parts, whose bones are the same.
                local bones = {}
                for i, name in ipairs(man.names) do bones[i] = { name = name, at = man.rest[i] } end
                plugin.body({ bones = bones }):pose(values)
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 29);
        let before = play.plugins.world().bodies().next().unwrap().1.bones().to_vec();
        steps(&mut play, 1);
        no_problems(&mut play);
        let world = play.plugins.world();
        let copy = world.bodies().nth(1).unwrap().1;
        for (a, b) in copy.bones().iter().zip(&before) {
            assert!(a.place.distance(b.place) < 1e-5 && a.turn.angle_between(b.turn) < 1e-3);
        }
    });
}

#[test]
fn he_does_what_his_plugin_says_whoever_else_has_him() {
    deep(|| {
        let folder = folder(
            "people-theirs",
            r#"
            local man = plugin.person("man/man.lua", 0, 0, 0, 0)
            man.life = 3
            plugin.on_step(function(step)
                if step.number ~= 5 then return end
                assert(man:send("attack") and man:can("attack") ~= nil and man:bone("head").z > 1)
                assert(#man:get_pose({}) == man.count * 10 and man.life == 2)
                plugin.log("his own")
            end)
            "#,
        );
        folder.write("thief/plugin.lua", "return { version = '1', needs = { 'test' } }");
        folder.write(
            "thief/main.lua",
            r#"
            local evil = function() error("somebody else answers") end
            plugin.on_step(function(step)
                if step.number ~= 3 then return end
                local man = plugin.scene.people(0, 0, 1, 2, 0, 0, 0)[1].who
                for _, name in ipairs({ "send", "bone", "get_pose", "can", "remove", "names", "bones", "rest" }) do
                    assert(not pcall(function() man[name] = evil end) and not pcall(rawset, man, name, evil), name)
                end
                man.life, man.count = man.life - 1, #man.names
                -- The lists are there to be read. What is done to them changes nothing of him.
                for i = #man.names, 1, -1 do man.names[i] = nil end
                for name in pairs(man.bones) do man.bones[name] = 1e9 end
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 6);
        no_problems(&mut play);
        assert_eq!(log(&mut play), ["his own"]);
    });
}

#[test]
fn he_is_put_somewhere_else_without_a_way_between() {
    deep(|| {
        let folder = folder(
            "people-move",
            r#"
            local man = plugin.person("man/man.lua", 0, 0, 0, 0)
            plugin.on_step(function(step)
                if step.number == 5 then man:send("struck", { dy = 1, push = 8, lift = 2 }) end
                if step.number == 30 then plugin.log("%s", tostring(man:state().flies)) man:move(9, 9, 0, 2) end
                if step.number == 31 then
                    local x, y, _, yaw = man:place()
                    plugin.log("%s %.1f %.1f %.1f", man:state().name, x, y, yaw)
                end
            end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 29);
        let cuts = |play: &Play| play.plugins.world().bodies().next().unwrap().1.cuts();
        let before = cuts(&play);
        steps(&mut play, 1);
        assert_eq!(cuts(&play), before + 1);
        steps(&mut play, 10);
        assert_eq!(cuts(&play), before + 1);
        no_problems(&mut play);
        assert_eq!(log(&mut play), ["true", "stand 9.0 9.0 2.0"]);
    });
}

#[test]
fn a_wrong_name_is_told_with_those_that_are_there() {
    deep(|| {
        let wanted = [
            r#"his graph has no value called "sped"; it has "speed", "given", "alive""#,
            r#"his graph has no event called "atack"; it has "attack", "bumped", "struck""#,
            r#"his graph has no event called "jump""#,
            r#"his graph has no layer called "legs"; it has "upper""#,
            r#"he has no bone the text "hed"; he has "#,
            "alive is true or false",
            "speed takes a number",
            "blow.pusch means nothing here; there are blow, by, dx, dy, hold, lift, push, x, y, z",
            "options.size means nothing here; there are model",
            "man/nobody.lua",
            "options.into has to be a list",
            "this person has been removed",
            "this person has been removed",
            "files has 0 paths",
        ];
        support::says("people-names", WRONG_NAMES, Language::English, &wanted);
    });
}

#[test]
fn a_plugin_changes_how_people_behave_for_as_long_as_it_runs() {
    deep(|| {
        let folder = folder(
            "people-parameters",
            r#"
            plugin.set_parameter("crowd.around", true)
            plugin.set_parameter("crowd.width", 7)
            for _, one in ipairs(plugin.parameters()) do
                if one.name:find("^crowd") then
                    plugin.log("%s %s %s %s", one.name, tostring(one.value), tostring(one.start), tostring(one.by))
                end
            end
            for _, try in ipairs({ { "crowd.arround", true }, { "crowd.around", 1 }, { "crowd.width", true } }) do
                plugin.log(select(2, pcall(plugin.set_parameter, try[1], try[2])))
            end
            "#,
        );
        folder.write(
            "other/plugin.lua",
            "return { id = 'other', version = '1', requires = { 'test' } }",
        );
        folder.write("other/main.lua", "plugin.set_parameter('crowd.width', 0.5)");
        let mut play = folder.play();
        no_problems(&mut play);
        let log = log(&mut play);
        assert_eq!(
            log[..5],
            [
                "crowd.around true false plugin test",
                "crowd.knocks false false nil",
                "crowd.press 4 4 nil",
                "crowd.soft 0.12 0.12 nil",
                "crowd.width 1 0.47 plugin test",
            ]
        );
        let missing = "there is no parameter \"crowd.arround\". Did you mean `crowd.around`?";
        assert!(log[5].contains(missing), "{}", log[5]);
        assert!(log[6].contains("crowd.around is true or false"), "{}", log[6]);
        assert!(log[7].contains("crowd.width takes a number"), "{}", log[7]);
        // An agent sees them too. Of two plugins the last one counts, and what it says goes with it.
        let width = |play: &mut Play| {
            let all = ask(play, "plugin.parameters", json!({})).unwrap();
            let one = all.as_array().unwrap().iter().find(|one| one["name"] == "crowd.width");
            one.unwrap()["value"].as_f64().unwrap()
        };
        assert_eq!(width(&mut play), 0.5);
        folder.write("other/main.lua", "plugin.log('nothing')");
        play.plugins.refresh();
        assert_eq!(width(&mut play), 1.0);
        folder.write("test/main.lua", "plugin.log('nothing')");
        play.plugins.refresh();
        assert_eq!(width(&mut play), 0.47);
        // The player counts before all plugins, whatever they do afterwards.
        play.set(ENGINE, "crowd.width", Choice::Number(0.3)).unwrap();
        folder.write("other/main.lua", "plugin.set_parameter('crowd.width', 0.6)");
        play.plugins.refresh();
        assert_eq!(width(&mut play), 0.3);
        assert!(play.set(ENGINE, "crowd.wide", Choice::Number(0.3)).is_err());
        no_problems(&mut play);
    });
}

#[test]
fn an_agent_asks_about_people_by_their_number() {
    deep(|| {
        let folder = folder(
            "people-agent",
            r#"
            local man = plugin.person("man/man.lua", 0, 1, 0, 0)
            plugin.target(0, 3, 0, 0.3, 1.8)
            plugin.on_step(function(step) if step.number == 20 then man:remove() end end)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 5);
        let ball = json!({ "x": 0, "y": 0, "z": 1, "radius": 0.2, "dx": 0, "dy": 9, "dz": 0 });
        let found = ask(&mut play, "plugin.scene.people", ball).unwrap();
        assert_eq!(found.as_array().unwrap().len(), 2, "{found}");
        let id = found[0]["who"]["id"].clone();
        assert_eq!(found[0]["who"], json!({ "id": id, "graph": "man/man.lua" }));
        assert!(found[1]["who"]["id"].is_number() && found[1].get("bone").is_none(), "{found}");
        let state = ask(&mut play, "person:state", json!({ "person": id })).unwrap();
        assert_eq!((&state["name"], &state["flies"]), (&json!("stand"), &json!(false)));
        let upper = json!({ "person": id, "layer": "upper" });
        assert_eq!(ask(&mut play, "person:state", upper).unwrap(), Value::Null);
        let place = ask(&mut play, "person:place", json!({ "person": id })).unwrap();
        assert!((place["y"].as_f64().unwrap() - 1.0).abs() < 1e-3, "{place}");
        let head = ask(&mut play, "person:bone", json!({ "person": id, "bone": "head" })).unwrap();
        assert!(head["z"].as_f64().unwrap() > 1.3, "{head}");
        let can = json!({ "person": id, "event": "attack" });
        assert_eq!(ask(&mut play, "person:can", can).unwrap(), json!(true));
        let speed = json!({ "person": id, "name": "speed" });
        assert_eq!(ask(&mut play, "person:get", speed).unwrap().as_f64(), Some(0.0));
        let nobody = ask(&mut play, "person:place", json!({ "person": 999 })).unwrap_err();
        assert!(nobody.contains("nobody with the number 999"), "{nobody}");
        let without = ask(&mut play, "person:place", json!({})).unwrap_err();
        assert!(without.contains("needs person"), "{without}");
        assert!(ask(&mut play, "person:send", json!({ "person": id, "event": "attack" })).is_err());
        let far = json!({ "x": 90, "y": 0, "z": 1, "radius": 0.2, "dx": 0, "dy": 0, "dz": 0 });
        assert_eq!(ask(&mut play, "plugin.scene.people", far).unwrap(), json!([]));
        steps(&mut play, 20);
        assert!(ask(&mut play, "person:place", json!({ "person": id })).is_err());
        no_problems(&mut play);
    });
}

#[test]
fn a_graph_that_is_saved_is_followed_and_a_mistake_is_told_once() {
    deep(|| {
        let main = r#"
            local man = plugin.person("man/man.lua", 0, 0, 0, 0)
            plugin.log("loaded")
            plugin.on_step(function(step) if step.number % 30 == 0 then plugin.log(man:state().name) end end)
        "#;
        let folder = folder("people-saved", main);
        let mut play = folder.play();
        steps(&mut play, 30);
        let graph = std::fs::read_to_string(folder.0.join("test/man/man.lua")).unwrap();
        // Until something has come of it: the graph is another one, or there is a mistake.
        let save = |play: &mut Play, text: &str, done: &dyn Fn(&mut Play) -> bool| {
            folder.write("test/man/man.lua", text);
            let start = std::time::Instant::now();
            while !done(play) {
                assert!(start.elapsed().as_secs() < 120, "nobody has noticed that it was saved");
                std::thread::sleep(std::time::Duration::from_millis(5));
                play.plugins.refresh();
            }
        };
        let idle = "stand = { play = \"stand\" }";
        assert!(graph.contains(idle));
        let go = "go = {";
        let better = graph
            .replace(idle, &format!("{idle}, rest = {{ play = \"walk\" }}"))
            .replace(go, "go = { { from = \"stand\", to = \"rest\", when = \"time > 0.1\" },");
        let (states, mistakes) = (RefCell::new(log(&mut play)), RefCell::new(vec![]));
        // Whoever stands goes over into the new state after a tenth of a second.
        save(&mut play, &better, &|play| {
            steps(play, 30);
            states.borrow_mut().extend(log(play));
            states.borrow().last().unwrap() == "rest"
        });
        no_problems(&mut play);
        // The plugin has gone on; only the graph is another one.
        let loaded = |states: &[String]| states.iter().filter(|line| *line == "loaded").count();
        assert_eq!(loaded(&states.borrow()), 1);
        save(&mut play, &better.replace("play = \"walk\"", "play = \"wlak\""), &|play| {
            *mistakes.borrow_mut() = play.plugins.problems();
            !mistakes.borrow().is_empty()
        });
        let told = texts(&mistakes.borrow());
        assert_eq!(mistakes.borrow().len(), 1, "{told}");
        assert!(told.contains("test/man/man.lua:") && told.contains("`wlak`"), "{told}");
        assert!(told.contains("The graph from before is followed"), "{told}");
        // It is told once, and he does what he did.
        play.plugins.refresh();
        steps(&mut play, 30);
        no_problems(&mut play);
        assert_eq!(log(&mut play), ["rest"]);
    });
}

#[test]
fn people_go_with_their_plugin() {
    deep(|| {
        let folder = folder(
            "people-go",
            r#"
            plugin.person("man/man.lua", 0, 0, 0, 0)
            plugin.target(0, 2, 0, 0.3, 1.8)
            "#,
        );
        let mut play = folder.play();
        steps(&mut play, 5);
        let ball = json!({ "x": 0, "y": -1, "z": 1, "radius": 0.2, "dx": 0, "dy": 9, "dz": 0 });
        let count = |play: &mut Play| {
            let found = ask(play, "plugin.scene.people", ball.clone()).unwrap();
            found.as_array().unwrap().len()
        };
        assert_eq!(count(&mut play), 2);
        folder.write("test/main.lua", "plugin.log('nothing')");
        play.plugins.refresh();
        steps(&mut play, 1);
        assert_eq!(count(&mut play), 0);
        assert_eq!(play.plugins.world().bodies().count(), 0);
        no_problems(&mut play);
    });
}

#[test]
fn the_example_fight_goes_on_for_a_minute() {
    deep(|| {
        let options = Options {
            folders: vec![Path::new(FIGURE).join("../plugins")],
            only: vec!["brawl".into()],
            values: serde_json::from_str(r#"{ "brawl": { "men": 15 } }"#).unwrap(),
            ..Options::default()
        };
        let ground = [(-40, -40), (40, -40), (40, 40), (-40, -40), (40, 40), (-40, 40)];
        let ground = ground.map(|(x, y)| Vec3::new(x as f32, y as f32, 0.0));
        let host = Host::with_world(options, |world| _ = world.scene.add_shape(&ground, "stone"));
        let mut play = Play::new(host.unwrap());
        let (mut flew, mut lowest) = (0.0f32, 0.0f32);
        // Steps in which two of them stand nearly in the same place.
        let mut inside = 0;
        for _ in 0..3600 {
            steps(&mut play, 1);
            let mut stand = vec![];
            for (_, body) in play.plugins.world().bodies() {
                let bone = |name| body.figure.names.iter().position(|other| other == name).unwrap();
                let [at, chest] = ["head", "chest"].map(|name| body.bones()[bone(name)].place);
                assert!(at.is_finite() && at.truncate().length() < 60.0, "{at}");
                (flew, lowest) = (flew.max(at.z), lowest.min(at.z));
                if (1.4..1.6).contains(&at.z) {
                    stand.push(chest.truncate());
                }
            }
            let pairs = stand.iter().enumerate();
            let mut pairs = pairs.flat_map(|(n, one)| stand[..n].iter().map(move |two| (one, two)));
            inside += usize::from(pairs.any(|(one, two)| one.distance(*two) < 0.2));
        }
        no_problems(&mut play);
        assert_eq!(play.plugins.world().bodies().count(), 16);
        // Somebody has been thrown higher than anybody can stand, and nobody is in the ground.
        assert!(flew > 1.9 && lowest > -0.05, "from {lowest} to {flew} m");
        println!("in {inside} of 3600 steps two stand nearly in the same place");
        assert!(inside < 180, "in {inside} of 3600 steps somebody stands in somebody else");
    });
}
