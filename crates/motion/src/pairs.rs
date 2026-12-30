//! Every movement followed by every other one, judged by a program that shares no code with this one.
//!
//! The test only writes down where the bones are. `tests/reference/pairs.py` reads the movements from
//! the model by itself and says how far the joints leave their course.

use crate::{Figure, Graph, Level, Person, PersonId, STEP, Told, crowd::Crowd, person::Broken};
use glam::Vec3;
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

const MAN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/figure/man.glb");

/// When the first movement gives way, as a share of its length.
const MOMENTS: [f32; 5] = [0.15, 0.5, 0.85, 1.04, 1.6];
/// Joints that are watched, by their names in the model.
const WATCHED: [&str; 13] = [
    "pelvis",
    "chest",
    "head",
    "forearm.R",
    "forearm.L",
    "hand.R",
    "hand.L",
    "shin.R",
    "shin.L",
    "foot.R",
    "foot.L",
    "toe.R",
    "toe.L",
];

/// A graph in which every movement is a state, and an event with its name leads to it.
fn every_movement(figure: &Figure) -> Graph {
    let first = &figure.movements[0].name;
    let mut text = format!("return {{\n\tstart = \"{first}\",\n\tstates = {{\n");
    for movement in &figure.movements {
        let feet = if movement.name == "thrown" { ", feet = \"free\"" } else { "" };
        writeln!(text, "\t\t{0} = {{ play = \"{0}\"{feet} }},", movement.name).unwrap();
    }
    text += "\t},\n\tgo = {\n";
    for movement in &figure.movements {
        writeln!(text, "\t\t{{ from = \"any\", to = \"{0}\", on = \"{0}\" }},", movement.name)
            .unwrap();
    }
    text += "\t},\n}\n";
    Graph::read(&text, "every.lua", figure).unwrap_or_else(|p| panic!("{}", p[0]))
}

/// Plays all pairs and has them judged. The answer is what the judge prints, and whether it is
/// content.
fn judge(path: &Path, broken: Option<Broken>, every: usize) -> (String, bool) {
    let figure = Arc::new(Figure::open(path).unwrap());
    let name = path.file_stem().unwrap().display();
    let graph = Arc::new(every_movement(&figure));
    let bones: Vec<usize> = WATCHED.iter().map(|name| figure.bone(name).unwrap()).collect();
    let (mut numbers, mut index) = (Vec::<u8>::new(), String::from("["));
    let mut plays = 0;
    for (a, first) in figure.movements.iter().enumerate() {
        for (b, second) in figure.movements.iter().enumerate() {
            for (m, moment) in MOMENTS.iter().enumerate() {
                if (a * 7 + b * 5 + m) % every != 0 {
                    continue;
                }
                let mut person = Person::new(figure.clone(), graph.clone(), Vec3::ZERO, 0.0);
                person.broken = broken;
                let before = ((first.length.max(0.5) * moment + 0.8) / STEP).round() as usize;
                let after = ((second.length.clamp(0.5, 2.5) + 0.6) / STEP).round() as usize;
                let from = numbers.len() / 4;
                for step in 0..before + after {
                    if step == 48 {
                        person.send(&first.name, Told::default());
                    }
                    if step == before {
                        person.send(&second.name, Told::default());
                    }
                    person.step(PersonId(0), &Level, &Crowd::default());
                    let stands = [0, 1].map(|leg| f32::from(person.standing(leg).is_some()));
                    let (movement, _, time) = person.movements()[0];
                    let root = person.root;
                    let own = [root.at.x, root.at.y, root.at.z, root.yaw(), movement as f32, time];
                    let places = bones.iter().flat_map(|bone| person.bones()[*bone].at.to_array());
                    for number in own.into_iter().chain(stands).chain(places) {
                        numbers.extend(number.to_le_bytes());
                    }
                }
                let comma = if plays == 0 { "" } else { "," };
                write!(
                    index,
                    "{comma}{{\"first\":\"{}\",\"second\":\"{}\",\"moment\":{moment},\"from\":{from},\"steps\":{},\"change\":{before}}}",
                    first.name, second.name, before + after
                )
                .unwrap();
                plays += 1;
            }
        }
    }
    index.push(']');
    let folder = std::env::temp_dir()
        .join(format!("openwarband-pairs-{name}-{broken:?}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("places.bin"), numbers).unwrap();
    fs::write(folder.join("plays.json"), index).unwrap();
    let python = std::env::var_os("OPENWARBAND_PYTHON").unwrap_or_else(|| "python".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/pairs.py");
    let done = Command::new(python)
        .args(["-B", script])
        .arg(&folder)
        .arg(path)
        .args(WATCHED)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(done.stderr.is_empty(), "{}", String::from_utf8_lossy(&done.stderr));
    let _ = fs::remove_dir_all(&folder);
    println!("{said}");
    (said, done.status.success())
}

#[test]
#[ignore = "needs Python with numpy"]
fn any_movement_goes_over_into_any_other_without_a_jump() {
    // `OPENWARBAND_FIGURES` may name a folder with more models whose bones have the same names.
    let more = std::env::var_os("OPENWARBAND_FIGURES").map(|folder| fs::read_dir(folder).unwrap());
    let more = more.into_iter().flatten().map(|file| file.unwrap().path());
    let paths: Vec<PathBuf> = [PathBuf::from(MAN)].into_iter().chain(more).collect();
    let content: Vec<bool> = paths.iter().map(|path| judge(path, None, 1).1).collect();
    assert!(content.iter().all(|c| *c), "{paths:?}: {content:?}");
}

#[test]
#[ignore = "needs Python with numpy"]
fn a_change_that_loses_the_speed_is_found() {
    let (said, content) = judge(Path::new(MAN), Some(Broken::Speed), 1);
    assert!(!content && said.contains("WRONG speed"), "{said}");
}

#[test]
#[ignore = "needs Python with numpy"]
fn feet_that_slide_are_found() {
    let (said, content) = judge(Path::new(MAN), Some(Broken::Feet), 1);
    assert!(!content && said.contains("WRONG slip"), "{said}");
}
