//! Lists what is in models and motions, how long they take to read, and how long one pose of the
//! skeleton takes.
//!
//! inspect [--losses] [--bones] <file or folder>...

use openwarband_model::{Constraint, Model, Readers, Rig};
use std::{path::PathBuf, time::Instant};

fn main() {
    let mut paths = Vec::new();
    let (mut losses, mut bones) = (false, false);
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--losses" => losses = true,
            "--bones" => bones = true,
            path => find(path.into(), &mut paths),
        }
    }
    let readers = Readers::default();
    println!(
        "| File | Size | Read in | Nodes | Triangles | Vertices | Materials | Images | Morphs | IK | Motions | Pose |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut listed = Vec::new();
    for path in paths {
        let known = path.extension().is_some_and(|extension| {
            let extension = extension.to_string_lossy().to_lowercase();
            readers.iter().any(|reader| reader.extensions().contains(&extension.as_str()))
        });
        if !known {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let size = path.metadata().map_or(0, |file| file.len());
        // The first time, the file may not be in memory yet.
        let mut best = f32::MAX;
        let mut read = readers.open(&path);
        for _ in 0..4 {
            let start = Instant::now();
            read = readers.open(&path);
            best = best.min(start.elapsed().as_secs_f32());
        }
        match read {
            Ok(model) => {
                println!("{}", row(&name, size, best, &model));
                listed.push((name, model));
            }
            Err(error) => println!("| {name} | {:.1} MB | {error} |", size as f32 / 1e6),
        }
    }
    for (name, model) in &listed {
        if losses {
            println!("\n{name}");
            model.losses.iter().for_each(|loss| println!("- {loss}"));
        }
        if bones {
            println!("\n{name}");
            let solved = Rig::new(model).solve(&model.rest());
            for (node, place) in model.nodes.iter().zip(&solved.nodes) {
                let p = place.translation;
                println!("{:8.3} {:8.3} {:8.3}  {} {}", p.x, p.y, p.z, node.name, node.other_name);
            }
        }
    }
}

fn find(path: PathBuf, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(&path) else { return found.push(path) };
    let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    inside.sort();
    inside.into_iter().for_each(|path| find(path, found));
}

fn row(name: &str, size: u64, seconds: f32, model: &Model) -> String {
    let triangles: usize = model.meshes.iter().map(|mesh| mesh.indices.len() / 3).sum();
    let vertices: usize = model.meshes.iter().map(|mesh| mesh.positions.len()).sum();
    let chains = model.constraints.iter().filter(|c| matches!(c, Constraint::Ik(_))).count();
    let motions = match model.clips.as_slice() {
        [] => "0".into(),
        clips => format!(
            "{} ({:.1} s)",
            clips.len(),
            clips.iter().map(|clip| clip.end - clip.start).sum::<f32>()
        ),
    };
    format!(
        "| {name} | {:.1} MB | {:.1} ms | {} | {triangles} | {vertices} | {} | {} | {} | {chains} | {motions} | {:.0} µs |",
        size as f32 / 1e6,
        seconds * 1e3,
        model.nodes.len(),
        model.materials.len(),
        model.images.len(),
        model.morphs.len(),
        pose(model) * 1e6,
    )
}

/// Seconds for one pose, with the first motion if there is one.
fn pose(model: &Model) -> f32 {
    let rig = Rig::new(model);
    let mut pose = model.rest();
    let count = 200;
    let start = Instant::now();
    for n in 0..count {
        if let Some(clip) = model.clips.first() {
            let share = n as f32 / count as f32;
            clip.apply(model, clip.start + (clip.end - clip.start) * share, &mut pose);
        }
        std::hint::black_box(rig.solve(&pose));
    }
    start.elapsed().as_secs_f32() / count as f32
}
