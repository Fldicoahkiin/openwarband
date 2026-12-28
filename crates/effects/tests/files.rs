//! What the messages about mistakes say, and that no file takes long or much.

use std::time::{Duration, Instant};
use wse3_effects::{Effect, MOST_PARTICLES};

const LANDING: &str = include_str!("../../../examples/plugins/landing/effects/landing.lua");

fn trouble(text: &str) -> String {
    Effect::parse("test.lua", text).unwrap_err().to_string()
}

#[test]
fn the_example_is_read_as_it_is_written() {
    let mut effect = Effect::parse("landing.lua", LANDING).unwrap();
    assert_eq!(effect.takes.len(), 1);
    assert_eq!(effect.lines.len(), 5);
    let files: Vec<_> = effect.files().map(|(_, _, path)| path.display().to_string()).collect();
    assert_eq!(files, ["land_1.wav", "land_2.wav", "land_3.wav"]);
}

#[test]
fn a_mistake_is_named_with_its_line_and_what_was_meant() {
    let cases = [
        (
            "return {\n\t{ particles = \"dust\", count = 5, life = 1, size = 1,\n\t\tgrwos = 3 },\n}",
            "test.lua:3: a line with `particles` has no `grwos`\n    Did you mean `grows`?",
        ),
        (
            "return {\n\t{ particles = \"dust\", cuont = 5, life = 1, size = 1 },\n}",
            "test.lua:2: a line with `particles` has no `cuont`\n    Did you mean `count`?",
        ),
        (
            "return {\n\t{ particles = \"dust\", count = 5, life = 1, size = 1, throw = \"up\", uneven = 1 },\n}",
            "test.lua:2: `uneven` means nothing next to the rest of a line with `particles`",
        ),
        (
            "return {\n\t{ particle = \"dust\", count = 5 },\n}",
            "test.lua:2: the line does not say what it does\n    Did you mean `particles`?",
        ),
        (
            "return {\n\ttakes = { drop = { from = 0, to = 9 } },\n\t{ shake = { by = \"drpo\", { 1, 0 } } },\n}",
            "test.lua:3: shake follows `drpo`, which the effect does not take\n    Did you mean `drop`?",
        ),
        (
            "return {\n\t{ sound = \"a.ogg\", volume = 9 },\n}",
            "test.lua:2: volume is 9, and has to be from 0 to 4",
        ),
        (
            "return {\n\ttakes = { drop = { from = 0, to = 9 } },\n\t{ shake = { by = \"drop\",\n\t\t{ 4, 1 },\n\t\t{ 2, 0 } } },\n}",
            "test.lua:5: the points of the curve of shake have to go up, and 2 does not",
        ),
        (
            "return {\n\t{ particles = \"snow\", count = 5, life = 1, size = 1 },\n}",
            "test.lua:2: there are no particles \"snow\"\n    There are `dust`, `grit`, `glow`, or a picture such as \"leaf.png\".",
        ),
        (
            "return {\n\t{ particles = \"dust\", life = 1, size = 1 },\n}",
            "test.lua:2: a line with `particles` needs `count` or `rate`\n    `count` throws them all at once, `rate` this many a second.",
        ),
    ];
    for (text, message) in cases {
        let told = trouble(text);
        assert!(told.starts_with(message), "{told}");
    }
}

#[test]
fn a_line_cannot_ask_for_more_particles_than_there_may_be() {
    let text = trouble(r#"return { { particles = "dust", rate = 5000, life = 60, size = 1 } }"#);
    assert!(text.contains(&format!("300000 particles at a time, and {MOST_PARTICLES}")), "{text}");
}

/// The same thing over and over, up to about 1 MB.
fn long(before: &str, again: &str, after: &str) -> String {
    let count = (1_000_000 - before.len() - after.len()) / again.len();
    [before, &again.repeat(count), after].concat()
}

#[test]
fn files_of_a_megabyte_are_refused_at_once() {
    let named = |n: usize| (0..n).map(|i| format!("v{i}={{from=0,to=1}},")).collect::<String>();
    let files = [
        ("lines", long("return {", "{sound=\"a\"},", "}")),
        ("points", long("return {{shake={by=\"age\",", "{1,2},", "}}}")),
        ("sounds", long("return {{sound={", "\"a\",", "}}}")),
        ("values", format!("return {{ takes = {{ {} }} }}", named(40_000))),
        ("conditions", format!("return {{ {{ sound = \"a\", when = {{ {} }} }} }}", named(40_000))),
        ("names", format!("return {{ {{ sound = \"a\", {} }} }}", named(40_000))),
        ("name", format!("return {{ {{ sound = \"{}\" }} }}", "a".repeat(1_000_000))),
        ("unknown word", format!("return {{ {{ particles = \"{}\" }} }}", "a".repeat(1_000_000))),
        ("too long", " ".repeat(2_000_000)),
    ];
    for (name, text) in files {
        let start = Instant::now();
        let message = trouble(&text);
        let took = start.elapsed();
        println!("{name}: {} KB in {took:?}: {message}", text.len() >> 10);
        assert!(took < Duration::from_millis(if cfg!(debug_assertions) { 2000 } else { 200 }));
        assert!(message.len() < 400, "{name}: a message of {} letters", message.len());
    }
}
