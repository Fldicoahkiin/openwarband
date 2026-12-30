//! What the pages tell authors to write can be read, in both languages.

mod support;

use openwarband_motion::Graph;
use support::{MAN_MOVES, man};

const PAGES: [&str; 2] =
    [include_str!("../../../docs/motion.md"), include_str!("../../../docs/zh-CN/motion.md")];
const TUTORIALS: [&str; 2] = [
    include_str!("../../../docs/motion-tutorial.md"),
    include_str!("../../../docs/zh-CN/motion-tutorial.md"),
];

fn blocks(page: &str) -> Vec<&str> {
    let after = page.split("```lua\n").skip(1);
    after.map(|text| text.split("```").next().unwrap()).collect()
}

#[test]
fn whole_graphs_on_the_pages_have_no_mistake() {
    let (figure, _) = man();
    let mut count = 0;
    for page in PAGES.iter().chain(&TUTORIALS) {
        for block in blocks(page).into_iter().filter(|block| block.starts_with("return {")) {
            assert!(Graph::read(block, "page", &figure).is_ok(), "{block}");
            count += 1;
        }
    }
    assert_eq!(count, 6);
}

#[test]
fn whoever_follows_the_tutorial_has_the_finished_file_in_the_end() {
    let (figure, finished) = man();
    for tutorial in TUTORIALS {
        let [_, strikes, takes, states, adds, rules] = blocks(tutorial)[..] else {
            panic!("other steps")
        };
        let old = "\ttakes = { speed = { from = 0, to = 4.2, unit = \"m/s\" } },\n";
        let text = strikes
            .replacen(old, takes, 1)
            .replacen("layer = \"upper\" },\n", &format!("layer = \"upper\" }},\n{states}"), 1)
            .replacen("\tgo = {\n", &format!("{adds}\tgo = {{\n{rules}"), 1);
        let graph =
            Graph::read(&text, "fighter.lua", &figure).unwrap_or_else(|p| panic!("{}", p[0]));
        let names = |graph: &Graph| {
            let mut names: Vec<String> = graph.states.iter().map(|s| s.name.clone()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&graph), names(&finished));
        assert_eq!(
            (graph.rules.len(), graph.takes.len(), &graph.adds),
            (finished.rules.len(), finished.takes.len(), &finished.adds)
        );
    }
    assert!(MAN_MOVES.contains("model = \"man.glb\""));
}
