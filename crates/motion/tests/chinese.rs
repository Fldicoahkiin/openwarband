//! What is wrong with a graph or a model, for somebody who reads Chinese. The language belongs to the
//! whole program, so this is a program of its own.

mod support;

use openwarband_model::Readers;
use openwarband_motion::{Error, Figure, Graph, Language};
use support::{GOOD, MAN, MISTAKES, sticks};

fn is_chinese(line: &str) -> bool {
    line.chars().any(|c| ('\u{4e00}'..'\u{9fff}').contains(&c))
}

#[test]
fn mistakes_are_told_in_chinese() {
    Language::Chinese.speak();
    let figure = sticks();
    for &(from, to, _) in MISTAKES {
        for problem in Graph::read(&GOOD.replacen(from, to, 1), "test.lua", &figure).unwrap_err() {
            assert!(problem.to_string().lines().all(is_chinese), "{to}: {problem}");
        }
    }
    let mut model = Readers::default().open(MAN).unwrap();
    model.clips[0].end = 1e9;
    let Err(Error::Figure(why)) = Figure::new(model, vec![]) else { panic!("it is not refused") };
    assert_eq!(why.to_string(), "动作 `stand` 长度超过 3600 秒");
}
