//! The same with the scenes of whole modules.
//!
//! `OPENWARBAND_SCENES` names folders with scene files, with `;` between them. They are only read.
//! `OPENWARBAND_GAME` is the folder of the game and `OPENWARBAND_GROUNDS` that of the measured heights.

use openwarband_assets::{Grid, LayerId, ObjectKind, SceneDocument, SceneFile};
use openwarband_edit::{Command, Draft, Line, Names, Site, diff, write};
use openwarband_stage::ground::Heights;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::{Duration, Instant},
};

fn folders() -> Vec<Vec<PathBuf>> {
    let folders = std::env::var("OPENWARBAND_SCENES")
        .expect("OPENWARBAND_SCENES names folders with scene files");
    let files = |folder: &str| {
        let entries = std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{folder}: {e}"));
        let paths = entries.map(|entry| entry.unwrap().path());
        let mut paths: Vec<PathBuf> = paths
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sco")))
            .collect();
        paths.sort();
        paths
    };
    folders.split(';').filter(|folder| !folder.is_empty()).map(files).collect()
}

/// Knows the names that these scenes have, and that their grounds are flat.
fn site(documents: &[&SceneDocument]) -> Site {
    let scenes: Vec<SceneFile> = documents.iter().map(|document| document.scene()).collect();
    let mut names: BTreeMap<u32, BTreeSet<&str>> = BTreeMap::new();
    for object in scenes.iter().flat_map(|scene| &scene.objects) {
        names.entry(object.kind as u32).or_default().insert(&object.name);
    }
    let list = |kind: ObjectKind| {
        let names = names.get(&(kind as u32)).into_iter().flatten();
        names.map(|name| (*name).to_owned()).collect::<Vec<String>>()
    };
    // The kinds of ground that the files have, and those of the game where they have none.
    let known = [
        "gray_stone",
        "brown_stone",
        "turf",
        "steppe",
        "snow",
        "earth",
        "desert",
        "forest",
        "pebbles",
        "village",
        "path",
    ];
    let mut grounds: Vec<String> = known.map(Into::into).into();
    for layer in documents.iter().filter_map(|d| d.ground.as_ref()).flat_map(|g| g.layers()) {
        if let LayerId::Ground(number) = layer.id() {
            let number = number as usize;
            grounds.resize(grounds.len().max(number + 1), "none".into());
            grounds[number] = layer.name().to_owned();
        }
    }
    let paint = scenes.iter().find_map(|scene| scene.paint.as_ref());
    let grid = paint.map(|p| Grid { cell: 3.0, columns: p.columns, rows: p.rows });
    Site {
        names: Names {
            props: list(ObjectKind::Prop),
            items: list(ObjectKind::Item),
            plants: list(ObjectKind::Plant),
            grounds,
        },
        grid,
        heights: grid.map(|g| Heights::flat(g.cell, g.columns, g.rows, 1.0)),
    }
}

/// Numbers that are the same every time.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }

    fn metres(&mut self) -> f32 {
        self.below(12_000) as f32 / 97.0
    }
}

/// One line that can be done to this scene.
fn line(draft: &Draft, numbers: &mut Numbers) -> String {
    let count = draft.document().objects.len();
    let ground = draft.document().ground.is_some();
    let version = draft.document().version();
    let (x, y, z) = (numbers.metres(), numbers.metres(), numbers.metres() / 9.0);
    let target = draft
        .objects()
        .nth(numbers.below(count))
        .map(|(id, object)| format!("{id} {}", draft.names().what(object)));
    let names = &draft.names().props;
    let name = names.get(numbers.below(names.len())).map(|name| format!("prop:{name}"));
    let (kind, dice) = (numbers.below(6), numbers.below(if ground { 14 } else { 9 }));
    let scale = if version > 2 { format!(" scaled {}", 0.5 + z) } else { String::new() };
    match (dice, target, name) {
        (0..=1, _, Some(name)) => format!("place {name} at {x} {y} {z} turned {x} {z}{scale}"),
        (2, Some(target), _) => format!("move {target} to {x} {y} {z}"),
        (3, Some(target), _) => format!("move {target} by 0.1 0 -0.3"),
        (4, Some(target), _) => format!("turn {target} by {x}"),
        (5, Some(target), _) if version > 2 => format!("scale {target} to {}", 0.1 + z),
        (6, Some(target), Some(name)) => format!("replace {target} with {name}"),
        (7, Some(target), _) => format!("set {target} var1 {kind} var2 {dice}"),
        (8, Some(target), _) => format!("delete {target}"),
        (9..=10, ..) => format!("raise at {x} {y} radius {} soft 0.5 by {}", 3.5 + z, z - 5.0),
        (11, ..) => format!("paint turf at {x} {y} radius {}", 3.5 + z),
        (12, ..) => format!("paint path along {x} {y} {y} {x} radius 3.5 share {}", 40 * kind),
        (13, ..) => format!("color at {x} {y} radius {} to ff{:06x}", 3.5 + z, dice * 77_777),
        _ => format!("place entry:{kind} at {x} {y} {z}"),
    }
}

#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn random_changes_are_taken_back_and_done_again_in_every_scene() {
    let (mut scenes, mut commands, mut skipped) = (0, 0, 0);
    for (i, path) in folders().iter().flatten().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let document = SceneDocument::parse(&bytes).unwrap();
        if document.version() < 2 {
            skipped += 1;
            continue;
        }
        let site = site(&[&document]);
        let mut draft = Draft::open(&bytes, site.clone()).unwrap();
        let mut numbers = Numbers(i as u64);
        let mut states = vec![];
        for step in 0..12 {
            let mut script = format!("step {step}\n");
            for _ in 0..=numbers.below(3) {
                script += &format!("{}\n", line(&draft, &mut numbers));
                commands += 1;
            }
            // Lines of one step can stand in each other's way, such as two that delete the same.
            if draft.run_script(&script).is_ok() {
                states.push(draft.bytes().unwrap());
            }
        }
        let last = states.last().expect("some of them can be done").clone();
        let script = write(&draft.script());
        while draft.undo().is_some() {}
        assert!(draft.bytes().unwrap() == bytes, "{path:?} was not brought back");
        for state in &states {
            draft.redo().unwrap();
            assert!(draft.bytes().unwrap() == *state, "{path:?} was not done again");
        }
        let mut again = Draft::open(&bytes, Site { heights: None, ..site }).unwrap();
        again.run_script(&script).unwrap_or_else(|problem| panic!("{path:?}: {problem}\n{script}"));
        assert!(again.bytes().unwrap() == last, "{path:?}: the script gives something else");
        assert!(SceneDocument::parse(&last).unwrap().write().unwrap() == last);
        scenes += 1;
    }
    println!("{commands} commands in {scenes} scenes; {skipped} of version 1 left out");
}

/// All that a scene says, without the numbers of the tables, which nobody goes by.
fn said(mut scene: SceneFile) -> SceneFile {
    scene.objects.iter_mut().for_each(|object| object.number = 0);
    if let Some(paint) = &mut scene.paint {
        paint.grounds.retain(|layer| layer.values.iter().any(|value| *value != 0));
        paint.grounds.sort_by(|a, b| a.name.cmp(&b.name));
        paint.heights = paint.heights.take().filter(|v| v.iter().any(|v| v.to_bits() != 0));
        paint.colors = paint.colors.take().filter(|values| values.iter().any(|v| *v != 0));
    }
    scene
}

#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn the_difference_leads_from_every_scene_to_its_namesake() {
    let folders = folders();
    let named = |i: usize| -> BTreeMap<String, &PathBuf> {
        let name = |path: &PathBuf| path.file_stem().unwrap().to_string_lossy().to_lowercase();
        folders[i].iter().map(|path| (name(path), path)).collect()
    };
    let first = named(0);
    let (mut pairs, mut whole, mut lines, mut longest) = (0, 0, 0, Duration::ZERO);
    for other in 1..folders.len() {
        for (name, to) in named(other) {
            let Some(from) = first.get(&name) else { continue };
            let [a, b] = [*from, to].map(|path| std::fs::read(path).unwrap());
            let [one, two] = [&a, &b].map(|bytes| SceneDocument::parse(bytes).unwrap());
            if one.version() < 3 || two.version() < 3 {
                continue;
            }
            let site = site(&[&one, &two]);
            let start = Instant::now();
            let diff = diff(&one, &two, &site.names);
            longest = longest.max(start.elapsed());
            let mut draft = Draft::open(&a, site).unwrap();
            let commands: Vec<Line> = diff.commands.iter().cloned().map(Line::Command).collect();
            draft
                .run_script(&write(&commands))
                .unwrap_or_else(|e| panic!("{from:?} to {to:?}: {e}"));
            let (mut result, mut wanted) = (said(draft.scene()), said(two.scene()));
            let same_ground = |a: &SceneFile, b: &SceneFile| {
                let size = |s: &SceneFile| s.paint.as_ref().map(|p| (p.columns, p.rows));
                size(a) == size(b)
            };
            if !same_ground(&result, &wanted) {
                (result.paint, wanted.paint) = (None, None);
                assert!(!diff.left.is_empty());
            }
            wanted.version = result.version;
            assert!(result == wanted, "{from:?} to {to:?}");
            (pairs, lines) = (pairs + 1, lines + commands.len());
            whole += usize::from(diff.left.is_empty());
        }
    }
    println!("{pairs} pairs, {whole} without anything left; {lines} commands; at most {longest:?}");
}

#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn five_hundred_objects_are_fast() {
    let largest = folders().into_iter().flatten().max_by_key(|path| path.metadata().unwrap().len());
    let bytes = std::fs::read(largest.unwrap()).unwrap();
    let document = SceneDocument::parse(&bytes).unwrap();
    let site = site(&[&document]);
    let name = site.names.props[0].clone();
    let mut draft = Draft::open(&bytes, site).unwrap();
    let line = |i: usize| format!("place {name} at {} {} 0 turned {i}\n", 20 + i % 40, 20 + i / 40);
    let script: String = (0..500).map(line).collect();
    let timed = |what: &str, f: &mut dyn FnMut()| {
        let start = Instant::now();
        f();
        println!("{what}: {:.2} ms", start.elapsed().as_secs_f64() * 1e3);
    };
    println!("{} objects, {} bytes", document.objects.len(), bytes.len());
    timed("500 are placed", &mut || assert_eq!(draft.run_script(&script), Ok(1)));
    timed("taken back", &mut || assert!(draft.undo().is_some()));
    timed("done again", &mut || assert!(draft.redo().is_some()));
    timed("made ready for the file", &mut || _ = draft.bytes().unwrap());
    let ids: Vec<Command> = draft.done()[0]
        .objects()
        .into_iter()
        .map(|id| Command::MoveBy { object: id.into(), by: [1.0, 0.0, 0.0] })
        .collect();
    timed("moved", &mut || _ = draft.run("all of them", &ids).unwrap());
    timed("one more is placed", &mut || _ = draft.run_script(&line(1)).unwrap());
}

/// The squares of a ground follow from its code. They have to be those that were measured.
#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_GROUNDS"]
fn the_squares_of_every_ground_are_those_that_were_measured() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let library = openwarband_assets::Library::open(&folder("OPENWARBAND_GAME"), "Native").unwrap();
    let grounds = folder("OPENWARBAND_GROUNDS");
    let (mut measured, mut fits, mut others) = (0, 0, vec![]);
    for scene in library.scenes.iter().filter(|scene| scene.generated()) {
        let heights = Heights::read(&grounds, &scene.name).unwrap();
        let Some(grid) = scene.grid() else {
            // Places that the module keeps for later have no code of a ground.
            println!("{} has the code {} and no squares", scene.name, scene.terrain);
            continue;
        };
        if let Some(heights) = heights {
            let found = (heights.cell, heights.columns, heights.rows);
            assert_eq!((grid.cell, grid.columns, grid.rows), found, "{}", scene.name);
            measured += 1;
        }
        let paint = library.scene_file(&scene.name).ok().and_then(|scene| scene.paint);
        match paint {
            Some(paint) if (paint.columns, paint.rows) == (grid.columns, grid.rows) => fits += 1,
            Some(_) => others.push(scene.name.clone()),
            None => {}
        }
    }
    println!("{measured} measured; paint fits in {fits} and not in {}: {others:?}", others.len());
    assert!(measured > 300);
}
