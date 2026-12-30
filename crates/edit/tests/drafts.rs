//! Changing a scene, taking it back, and doing it again.

#[allow(dead_code)]
mod support;

use openwarband_assets::{LayerId, ObjectKind, Values};
use openwarband_edit::{Draft, ObjectId, Site, write};
use support::{LEVEL, draft, empty, site};

const CAMP: &str = "\
step two tents and a barrel
place spr_tent at 10 10 ground turned 90
place spr_tent at 20 10 ground+0.5 scaled 1 1 2 var2 7
place spr_barrel at 12 14 3
place entry:4 at 5 5 ground
step the second tent goes elsewhere
move #1 spr_tent to 22 12 ground
turn #1 by 45
scale #1 to 1.5
replace #2 with pine
set #2 var1 6
step a hill with a path
raise at 20 20 radius 6 soft 0.5 by 2
paint turf at 20 20 radius 8
paint path along 4 20 36 20 radius 2 share 200
color at 20 20 radius 4 to ff808080
cells heights 0 0 1*3
step one goes
delete #0 spr_tent
";

fn camp() -> Draft {
    let mut draft = draft();
    assert_eq!(draft.run_script(CAMP), Ok(4));
    draft
}

#[test]
fn a_script_builds_what_it_says() {
    let draft = camp();
    let names: Vec<String> = draft
        .objects()
        .map(|(id, object)| format!("{id} {}", draft.names().what(object)))
        .collect();
    assert_eq!(names, ["#1 spr_tent", "#2 pine", "#3 entry:4"]);
    let tent = draft.object(ObjectId(1)).unwrap();
    assert_eq!((tent.position, tent.scale, tent.variation), ([22.0, 12.0, LEVEL], [1.5; 3], 7));
    // A quarter of a turn to the left and half of one more.
    assert!((tent.axes[1][0] + 0.5f32.sqrt()).abs() < 1e-6, "{:?}", tent.axes);
    let pine = draft.object(ObjectId(2)).unwrap();
    assert_eq!((pine.kind, pine.entry, pine.position), (ObjectKind::Plant, 6, [12.0, 14.0, 3.0]));
    let height = |x: f32, y: f32| draft.heights().unwrap().at([x, y].into());
    assert_eq!((height(20.0, 20.0), height(30.0, 30.0)), (LEVEL + 2.0, LEVEL));
    let ground = draft.document().ground.as_ref().unwrap();
    let share = |kind: u32, x: usize, y: usize| match ground.layer(LayerId::Ground(kind)) {
        Some(layer) => match layer.values() {
            Values::Shares(values) => values[y * support::CORNERS + x],
            _ => unreachable!(),
        },
        None => 0,
    };
    // Path lies over turf and covers it, but for what its share leaves.
    assert_eq!((share(1, 10, 10), share(2, 10, 10), share(1, 10, 13)), (255, 200, 255));
}

#[test]
fn steps_are_taken_back_and_done_again_to_the_last_byte() {
    let mut draft = draft();
    let mut states = vec![draft.bytes().unwrap()];
    for step in CAMP.split("step ").filter(|step| !step.is_empty()) {
        draft.run_script(&format!("step {step}")).unwrap();
        states.push(draft.bytes().unwrap());
    }
    for state in states.iter().rev().skip(1) {
        assert!(draft.undo().is_some());
        assert!(draft.bytes().unwrap() == *state);
    }
    assert_eq!((states[0] == empty(), draft.undo().is_none()), (true, true));
    assert_eq!(draft.heights().unwrap().at([20.0, 20.0].into()), LEVEL);
    for state in &states[1..] {
        assert!(draft.redo().is_some());
        assert!(draft.bytes().unwrap() == *state);
    }
    assert!(draft.redo().is_none());
    // Something new after a step was taken back is another way to go on.
    draft.undo();
    draft.run_script("delete #3").unwrap();
    assert!(draft.redo().is_none() && draft.undone().is_empty());
}

#[test]
fn what_was_done_is_a_script_that_does_it_again() {
    let draft = camp();
    let script = write(&draft.script());
    assert!(!script.contains("ground"), "heights are numbers: {script}");
    // Whoever has no heights can run it all the same.
    let mut again = Draft::open(&empty(), Site { heights: None, ..site() }).unwrap();
    assert_eq!(again.run_script(&script), Ok(4));
    assert!(again.bytes() == draft.bytes());
    assert_eq!(write(&again.script()), script);
}

#[test]
fn a_mistake_anywhere_leaves_everything_as_it_was() {
    let mut draft = camp();
    let before = draft.bytes().unwrap();
    for (script, line, code) in [
        (
            "place spr_tent at 1 1 0\nmove #1 by 1 1 1\nraise at 9 9 radius 4 by 1\ndelete #77",
            4,
            "unknown_object",
        ),
        ("step fine\ndelete #2\nstep wrong\ndelete #2", 4, "unknown_object"),
        ("delete #1 spr_barrel", 1, "other_object"),
        ("place spr_tnt at 0 0 0", 1, "unknown_name"),
        ("paint path at 9 9 radius 0", 1, "bad_area"),
        ("raise at 9 9 radius 4 by 9999", 1, "too_high"),
        ("place spr_tent at 500 9 ground", 1, "no_ground_there"),
        ("place spr_tent at 1 1 0 as #1", 1, "number_taken"),
        ("cells path 19 0 1 2 3", 1, "outside"),
        ("cells heights 0 0 nan", 1, "too_high"),
        ("scale #1 to 0", 1, "bad_scale"),
        ("move #1 by 1e30 0 0", 1, "too_far"),
        ("turn #1 to axes 1 0 0 1 0 0 0 0 1", 1, "bad_axes"),
    ] {
        let problem = draft.run_script(script).unwrap_err();
        assert_eq!((problem.code, problem.line), (code, Some(line)), "{problem}");
        assert!(draft.bytes().unwrap() == before, "{script}");
    }
    assert_eq!(draft.done().len(), 4);
    // The number that the refused tent would have had is free again.
    draft.run_script("place spr_tent at 1 1 0").unwrap();
    assert!(draft.object(ObjectId(4)).is_some());
}

#[test]
fn a_wrong_name_comes_with_the_nearest_right_ones() {
    let problem = draft().run_script("place spr_tnt at 0 0 0").unwrap_err();
    assert!(problem.words().en.contains("spr_tent"), "{problem}");
}

#[test]
fn a_step_names_the_objects_that_it_has_changed() {
    let draft = camp();
    let objects: Vec<Vec<u32>> =
        draft.done().iter().map(|step| step.objects().iter().map(|id| id.0).collect()).collect();
    assert_eq!(objects, [vec![0, 1, 2, 3], vec![1, 2], vec![], vec![0]]);
    assert!(draft.done()[2].changes_ground() && !draft.done()[1].changes_ground());
}

#[test]
fn a_file_with_another_ground_keeps_what_was_painted() {
    let grid = openwarband_assets::Grid { cell: 3.0, columns: 40, rows: 40 };
    let site = Site { grid: Some(grid), heights: None, ..site() };
    let mut draft = Draft::open(&empty(), site).unwrap();
    assert_eq!(draft.run_script("raise at 9 9 radius 4 by 1").unwrap_err().code, "other_ground");
    assert_eq!(draft.run_script("place spr_tent at 9 9 ground").unwrap_err().code, "no_heights");
    assert_eq!(draft.run_script("place spr_tent at 9 9 1"), Ok(1));
}
