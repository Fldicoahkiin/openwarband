//! Surfaces that plugins have written, as plugins put them on models.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Options, Play, Wearer, World};
use support::{Folder, no_problems, steps, texts};

const EMBER: &str = include_str!("../../../examples/plugins/ember/surfaces/ember.wgsl");

/// Two blocks of the materials "black" and "skin", each a figure of its own.
const TWO: &str = r#"
    local side = { 0, 0, 0,  0, 0, 1,  1, 1, 1,   1, 0, 0,  0, 0, 1,  1, 1, 1,   0, 1, 0,  0, 0, 1,  1, 1, 1 }
    local model = { bones = { { name = "root" } }, parts = { { corners = side, material = "black" }, { corners = side, material = "skin" } } }
    local rest = { 0, 0, 0,  0, 0, 0, 1,  1, 1, 1 }
    local one, two = plugin.body(model), plugin.body(model)
"#;

fn folder(name: &str, main: &str) -> Folder {
    let folder = Folder::new(name);
    folder.write("a/ember.wgsl", EMBER).write("a/main.lua", &format!("{TWO}{main}"));
    folder
}

/// The numbers of the surfaces on each body, in a picture between the last two steps.
fn numbers(world: &World, step: u64, part: f64) -> Vec<Vec<f32>> {
    let of = |id| world.worn(Wearer::Body(id)).iter().flat_map(|worn| worn.numbers(step, part));
    world.bodies().map(|(id, _)| of(id).flatten().collect()).collect()
}

#[test]
fn each_body_has_values_of_its_own() {
    let folder = folder(
        "surface-own",
        r#"
        one:set_surface("ember", "black")
        two:set_surface("ember.wgsl")
        plugin.on_step(function(step)
            if step.number == 2 then
                one:set("charge", 0.5)
                one:set("ember", { 0.25, 0.5, 1 })
                two:set("swell", 7)
            end
        end)
        "#,
    );
    let mut play = folder.play();
    steps(&mut play, 1);
    let start = vec![0.0, 1.0, 0.25, 0.02, 0.05, 0.0, 0.0, 0.0];
    assert_eq!(numbers(&play.plugins.world(), 1, 1.0), [start.clone(), start.clone()]);
    steps(&mut play, 1);
    no_problems(&mut play);
    let world = play.plugins.world();
    // `swell` ends at 0.15.
    let [mut one, mut two] = [start.clone(), start.clone()];
    one[..4].copy_from_slice(&[0.5, 0.25, 0.5, 1.0]);
    two[4] = 0.15;
    assert_eq!(numbers(&world, 2, 1.0), [one.clone(), two]);
    // Halfway from the step before, and in later steps that say nothing.
    assert_eq!(numbers(&world, 2, 0.5)[0][..2], [0.25, 0.625]);
    assert_eq!(numbers(&world, 3, 0.5)[0], one);
    let materials = world.bodies().map(|(id, _)| world.worn(Wearer::Body(id))[0].material.clone());
    assert_eq!(materials.collect::<Vec<_>>(), [Some("black".to_owned()), None]);
}

#[test]
fn a_value_that_is_set_before_a_picture_is_in_it() {
    let main = r#"
        one:set_surface("ember", "black")
        plugin.on_frame(function(frame) one:set("charge", 0.75) end)
    "#;
    let folder = folder("surface-frame", main);
    let mut play = folder.play();
    steps(&mut play, 2);
    no_problems(&mut play);
    assert_eq!(numbers(&play.plugins.world(), 2, 0.25)[0][0], 0.75);
}

#[test]
fn models_and_removed_things() {
    let folder = folder(
        "surface-model",
        r#"
        local model = plugin.scene.add_model("flag.glb", 0, 0, 0, 0)
        model:set_surface("ember", "cloth")
        model:set("charge", 1)
        one:set_surface("ember")
        one:set_surface("ember", "skin")
        one:remove()
        local _, why = pcall(one.set, one, "charge", 1)
        plugin.log(why)
        "#,
    );
    folder.write("a/flag.glb", "");
    let mut play = folder.play();
    no_problems(&mut play);
    let world = play.plugins.world();
    let (id, _) = world.models().next().unwrap();
    assert_eq!(world.worn(Wearer::Model(id))[0].numbers(0, 1.0)[0][0], 1.0);
    drop(world);
    let log = support::log(&mut play);
    assert!(log[0].contains("removed"), "{log:?}");
}

#[test]
fn a_mistake_in_a_call_says_what_there_is() {
    let cases = [
        (r#"one:set_surface("amber")"#, "amber.wgsl is not in the folder of the plugin"),
        (r#"one:set_surface("../b/ember")"#, "outside the folder of the plugin"),
        (
            r#"one:set_surface("ember", "blak")"#,
            r#"no material called "blak"; it has "black", "skin""#,
        ),
        (r#"one:set("charge", 1)"#, "nothing here has one with values"),
        (
            r#"one:set_surface("ember") one:set("chrage", 1)"#,
            r#""chrage"; there are "charge", "ember", "swell""#,
        ),
        (r#"one:set_surface("ember") one:set("ember", 1)"#, "ember takes 3 numbers, not 1"),
        (r#"one:set_surface("ember") one:set("charge", "much")"#, "charge takes a number"),
        (r#"one:set_surface("ember") one:set("charge", 0 / 0)"#, "charge takes a number"),
        (r#"one:set_surface("bad")"#, "bad.wgsl:3: "),
    ];
    for (n, (call, wanted)) in cases.into_iter().enumerate() {
        let folder = folder(&format!("surface-call-{n}"), call);
        folder
            .write("a/bad.wgsl", "// one\n\nfn surface(p: Point) -> Surface { return p.look; }\n");
        let mut play = folder.play();
        let told = texts(&play.plugins.problems());
        assert!(told.contains(wanted), "{call}: {told}");
    }
}

#[test]
fn a_value_that_a_saved_file_leaves_out_comes_back_with_it() {
    let main = r#"
        one:set_surface("ember", "black")
        plugin.on_step(function(step) one:set("charge", 0.5) end)
    "#;
    let folder = folder("surface-left-out", main);
    let mut play = folder.play();
    steps(&mut play, 1);
    save(&folder, "fn surface(p: Point) -> Surface { return p.material; }", 10);
    play.plugins.refresh();
    steps(&mut play, 10);
    no_problems(&mut play);
    assert_eq!(numbers(&play.plugins.world(), 11, 1.0)[0], [0.0; 0]);
    save(&folder, EMBER, 20);
    play.plugins.refresh();
    steps(&mut play, 1);
    no_problems(&mut play);
    assert_eq!(numbers(&play.plugins.world(), 12, 1.0)[0][0], 0.5);
}

/// Saves a file with another time than before.
fn save(folder: &Folder, text: &str, seconds: u64) {
    folder.write("a/ember.wgsl", text);
    let file = std::fs::File::options().write(true).open(folder.0.join("a/ember.wgsl")).unwrap();
    let time = std::time::SystemTime::now() + std::time::Duration::from_secs(seconds);
    file.set_modified(time).unwrap();
}

#[test]
fn a_saved_file_is_worn_at_once_and_a_mistake_changes_nothing() {
    let folder = folder(
        "surface-saved",
        r#"
        one:set_surface("ember", "black")
        one:set("charge", 0.5)
        plugin.log("loaded")
        "#,
    );
    let mut play = Play::new(Host::new(Options { ..folder.options() }).unwrap());
    let first = |play: &Play| {
        let world = play.plugins.world();
        let (id, _) = world.bodies().next().unwrap();
        let worn = &world.worn(Wearer::Body(id))[0];
        (worn.file.reach, worn.numbers(1, 1.0)[0][0])
    };
    assert_eq!(first(&play), (0.15, 0.5));
    save(&folder, &EMBER.replace("reach = 0.15", "reach = 0.12"), 10);
    play.plugins.refresh();
    no_problems(&mut play);
    // The body keeps what it was told.
    assert_eq!(first(&play), (0.12, 0.5));

    save(&folder, &EMBER.replace("s.roughness = mix(", "s.roughness = blend("), 20);
    play.plugins.refresh();
    let told = texts(&play.plugins.problems());
    assert!(told.contains("a/ember.wgsl:22") && told.contains("blend"), "{told}");
    assert!(told.contains("The surface from before is drawn"), "{told}");
    assert_eq!(first(&play), (0.12, 0.5));
    play.plugins.refresh();
    no_problems(&mut play);

    save(&folder, EMBER, 30);
    play.plugins.refresh();
    no_problems(&mut play);
    assert_eq!(first(&play), (0.15, 0.5));
    // The plugin itself was never loaded again.
    assert_eq!(support::log(&mut play), ["loaded"]);
}
