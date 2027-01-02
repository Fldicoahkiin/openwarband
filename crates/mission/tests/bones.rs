//! The bones of people who fight each other in the original, beside those that the same actions give here.
//!
//! `OPENWARBAND_GAME` names the folder of the game. `duel/duel.txt` in the folder that
//! `OPENWARBAND_REFERENCE` names has a line for each person and picture: his number, whether he lives, his
//! health, his place, the direction he faces, for both channels the action and how many hundredths of it have
//! run, three numbers of what he fights with, and the places of the bones 0, 3, 6, 9, 13 and 18.

use glam::{Vec2, Vec3};
use openwarband_assets::Library;
use openwarband_mission::{
    Actions, Channel, Clips, Flags, Going, Moves, Skeleton, Start, walking::Gait,
};
use std::{collections::BTreeMap, path::PathBuf};

const BONES: [usize; 6] = [0, 3, 6, 9, 13, 18];

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

struct Seen {
    who: u32,
    at: Vec3,
    facing: Vec2,
    actions: [i32; 2],
    progress: [f32; 2],
    bones: Vec<Vec3>,
    time: f32,
}

fn seen() -> Vec<Seen> {
    let text = std::fs::read_to_string(folder("OPENWARBAND_REFERENCE").join("duel/duel.txt"));
    let mut time = 0.0;
    let mut out = vec![];
    for line in text.unwrap().lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let number = |n: usize| words[n].parse::<f32>().unwrap();
        match words[0] {
            "T" => time = number(1),
            "MAN" | "HIT" => (),
            _ if words[1] == "1" => out.push(Seen {
                who: number(0) as u32,
                at: Vec3::new(number(3), number(4), number(5)),
                facing: Vec2::new(number(6), number(7)).normalize(),
                actions: [number(8) as i32, number(10) as i32],
                progress: [number(9) / 100.0, number(11) / 100.0],
                bones: words[15..]
                    .iter()
                    .map(|bone| {
                        let v: Vec<f32> = bone.split(',').map(|v| v.parse().unwrap()).collect();
                        Vec3::new(v[0], v[1], v[2])
                    })
                    .collect(),
                time,
            }),
            _ => (),
        }
    }
    out
}

fn middle(mut all: Vec<f32>) -> f32 {
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(f32::NAN)
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn poses_are_those_of_the_original() {
    let game = folder("OPENWARBAND_GAME");
    let library = Library::open(&game, "Native").unwrap();
    let bytes = std::fs::read(game.join("Modules/Native/actions.txt")).unwrap();
    let actions = Actions::new(&openwarband_module::read("actions.txt", bytes).unwrap()).unwrap();
    let (clips, missing) = Clips::new(&actions, |name| library.clip(name).ok());
    // Whatever he holds and wherever he goes, there is a movement for it.
    let moves = Moves::new(&actions);
    let both = [Gait::Walks, Gait::Runs];
    for (stance, gait) in (0..6).flat_map(|stance| both.map(|gait| (stance, gait))) {
        for way in 0..8 {
            let (right, ahead) = (way as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let going = Going { right, ahead, gait, turns: 0.0 };
            assert!(moves.legs(stance, &going).is_some(), "{stance} {going:?}");
        }
    }
    assert!((-1..=4).all(|pace| moves.horse(pace, 0.0).is_some() && moves.rider(pace).is_some()));
    println!("{} actions, clips that are missing: {missing:?}", actions.iter().len());
    let skeleton = Skeleton::new(library.skeleton("skel_human").unwrap());
    let mut off: BTreeMap<(String, String), Vec<Vec<f32>>> = BTreeMap::new();
    let mut last: BTreeMap<u32, ([i32; 2], f32)> = BTreeMap::new();
    for seen in seen() {
        // Only once nothing of an earlier action is left in the pose.
        let since = last.entry(seen.who).or_insert((seen.actions, seen.time));
        if since.0 != seen.actions {
            *since = (seen.actions, seen.time);
        }
        if seen.time - since.1 < 0.4 || seen.bones.is_empty() {
            continue;
        }
        let mut channels = [Channel::default(); 2];
        let mut names = [String::new(), String::new()];
        for n in 0..2 {
            let Ok(number) = u16::try_from(seen.actions[n]) else { continue };
            let start = Start { forced: true, blend: 0.0, ..Start::default() };
            channels[n].start(&actions, number, &start);
            channels[n].jump(seen.progress[n]);
            names[n] = actions.get(number).unwrap().name.clone();
        }
        let mut pose = skeleton.rest();
        skeleton.pose(&actions, &clips, &channels, Vec2::ZERO, &mut pose);
        let places = skeleton.places(&pose);
        let right = seen.facing.perp() * -1.0;
        let to_world = |v: Vec3| seen.at + (right * v.x + seen.facing * v.y).extend(v.z);
        let far = BONES.iter().zip(&seen.bones).map(|(bone, was)| {
            to_world(Vec3::from(places[*bone].translation)).distance(*was) * 100.0
        });
        let all = off.entry(names.into()).or_insert_with(|| vec![vec![]; BONES.len()]);
        all.iter_mut().zip(far).for_each(|(all, far)| all.push(far));
    }
    println!("centimetres off in the middle, for bones {BONES:?}");
    let mut rows: Vec<_> = off.into_iter().collect();
    rows.sort_by_key(|(_, far)| std::cmp::Reverse(far[0].len()));
    let mut wrong = vec![];
    for ((lower, upper), far) in rows.into_iter().filter(|(_, far)| far[0].len() >= 10) {
        let count = far[0].len();
        let far: Vec<f32> = far.into_iter().map(middle).collect();
        // Some turn with the look, which is not in the record.
        let flags = actions.find(&upper).and_then(|n| actions.get(n)).map(|action| action.flags);
        let turns = [Flags::VERTICAL_BOW, Flags::VERTICAL_SWORD, Flags::PARALLELS_FOR_LOOK_SLOPE];
        let looks = flags.is_some_and(|flags| turns.iter().any(|turn| flags.has(*turn)));
        // A hundredth of a round takes the feet of somebody who runs a few centimetres on.
        let fits = |n: usize| far[n] < if BONES[n] == 3 || BONES[n] == 6 { 20.0 } else { 6.0 };
        let good = looks || (0..BONES.len()).all(fits);
        println!("{count:5} {far:5.1?} {} {lower} + {upper}", if good { " " } else { "WRONG" });
        if !good {
            wrong.push((lower, upper));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
