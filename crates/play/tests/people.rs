//! People who follow graphs, as plugins see them: the man of blocks from `examples/figure`.

#[allow(dead_code)]
mod support;

use glam::Vec3;
use serde_json::{Value, json};
use std::{cell::RefCell, path::Path};
use support::{Folder, deep, log, no_problems, steps, texts};
use wse3_play::{FUNCTIONS, Host, Language, Options, Play};

const FIGURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/figure");

/// Level ground, and the man of blocks in the folder of the plugin `test`.
fn folder(name: &str, main: &str) -> Folder {
    let folder = Folder::new(name);
    support::copy(Path::new(FIGURE), &folder.0.join("test/man"));
    let ground =
        "plugin.scene.add_shape({ -40,-40,0, 40,-40,0, 40,40,0, -40,-40,0, 40,40,0, -40,40,0 })\n";
    folder
        .write("test/plugin.lua", "return { id = 'test', version = '1' }")
        .write("test/main.lua", &format!("{ground}{main}"));
    folder
}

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
        let folder = folder(
            "people-names",
            r#"
            local man = plugin.person("man/man.lua", 0, 0, 0, 0)
            local gone = plugin.person("man/man.lua", 5, 0, 0, 0)
            gone:remove()
            local tries = {
                function() man:set("sped", 1) end,
                function() man:send("atack") end,
                function() man:can("jump") end,
                function() man:state(nil, "legs") end,
                function() man:bone("hed") end,
                function() man:set("alive", 1) end,
                function() man:set("speed", true) end,
                function() man:send("struck", { x = 1, pusch = 3 }) end,
                function() plugin.person("man/man.lua", 0, 0, 0, 0, { size = 2 }) end,
                function() plugin.person("man/nobody.lua", 0, 0, 0, 0) end,
                function() plugin.scene.people(0, 0, 0, 1, 0, 0, 0, { except = {} , into = man }) end,
                function() gone:place() end,
                function() gone:set("speed", 1) end,
                function() plugin.sound({}) end,
            }
            for _, try in ipairs(tries) do
                local _, why = pcall(try)
                plugin.log(why)
            end
            "#,
        );
        for (language, wanted) in [
            (
                Language::English,
                [
                    r#"his graph has no value called "sped"; it has "speed", "given", "alive""#,
                    r#"his graph has no event called "atack"; it has "attack", "struck""#,
                    r#"his graph has no event called "jump""#,
                    r#"his graph has no layer called "legs"; it has "upper""#,
                    r#"he has no bone the text "hed"; he has "#,
                    "alive is true or false",
                    "speed takes a number",
                    "blow.pusch means nothing here; there are blow, dx, dy, hold, lift, push, x, y, z",
                    "options.size means nothing here; there are model",
                    "man/nobody.lua",
                    "options.into has to be a list",
                    "this person has been removed",
                    "this person has been removed",
                    "files has 0 paths",
                ],
            ),
            (
                Language::Chinese,
                [
                    r#"他的动画图里没有叫 "sped" 的数值，有的是 "speed", "given", "alive""#,
                    r#"没有叫 "atack" 的事件，有的是 "attack", "struck""#,
                    r#"没有叫 "jump" 的事件"#,
                    r#"没有叫 "legs" 的层，有的是 "upper""#,
                    "他没有这根骨头：",
                    "alive 只能是 true 或 false",
                    "speed 要数字",
                    "这里没有 blow.pusch",
                    "这里没有 options.size",
                    "man/nobody.lua",
                    "options.into 要是一个列表",
                    "这个人已经移除",
                    "这个人已经移除",
                    "files 有 0 个路径",
                ],
            ),
        ] {
            // Messages of the engine are in the language of the program.
            language.speak();
            let options = Options { language, ..folder.options() };
            let mut play = Play::new(Host::new(options).unwrap());
            no_problems(&mut play);
            let log = log(&mut play);
            assert_eq!(log.len(), wanted.len(), "{log:#?}");
            for (said, wanted) in log.iter().zip(wanted) {
                assert!(said.contains(wanted), "{said}\n  has no: {wanted}");
            }
        }
        Language::English.speak();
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
            ..Options::default()
        };
        let ground = [(-40, -40), (40, -40), (40, 40), (-40, -40), (40, 40), (-40, 40)];
        let ground = ground.map(|(x, y)| Vec3::new(x as f32, y as f32, 0.0));
        let host = Host::with_world(options, |world| _ = world.scene.add_shape(&ground, "stone"));
        let mut play = Play::new(host.unwrap());
        let (mut flew, mut lowest) = (0.0f32, 0.0f32);
        for _ in 0..3600 {
            steps(&mut play, 1);
            for (_, body) in play.plugins.world().bodies() {
                let head = body.figure.names.iter().position(|name| name == "head").unwrap();
                let at = body.bones()[head].place;
                assert!(at.is_finite() && at.truncate().length() < 60.0, "{at}");
                (flew, lowest) = (flew.max(at.z), lowest.min(at.z));
            }
        }
        no_problems(&mut play);
        assert_eq!(play.plugins.world().bodies().count(), 6);
        // Somebody has been thrown higher than anybody can stand, and nobody is in the ground.
        assert!(flew > 1.9 && lowest > -0.05, "from {lowest} to {flew} m");
    });
}
