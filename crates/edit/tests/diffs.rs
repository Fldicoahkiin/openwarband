//! What one scene has and another has not leads from the first to the second.

#[allow(dead_code)]
mod support;

use openwarband_assets::SceneFile;
use openwarband_edit::{Draft, Line, diff, write};
use support::draft;

/// All that a scene says, without the numbers of the tables, which nobody goes by.
fn said(draft: &Draft) -> SceneFile {
    let mut scene = draft.scene();
    scene.objects.iter_mut().for_each(|object| object.number = 0);
    // A layer that has only zeros says nothing.
    if let Some(paint) = &mut scene.paint {
        paint.grounds.retain(|layer| layer.values.iter().any(|value| *value != 0));
        paint.heights = paint.heights.take().filter(|values| values.iter().any(|v| *v != 0.0));
        paint.colors = paint.colors.take().filter(|values| values.iter().any(|v| *v != 0));
    }
    scene
}

const BEFORE: &str = "\
place spr_wall at 1 1 0
place spr_barrel at 2 2 0
place spr_barrel at 3 3 0
place spr_tent at 4 4 0
place entry:1 at 5 5 0
place entry:2 at 6 6 0
raise at 10 10 radius 4 by 1
paint turf at 10 10 radius 6
";

#[test]
fn the_difference_is_short_and_leads_to_the_other_scene() {
    let (mut a, mut b) = (draft(), draft());
    a.run_script(BEFORE).unwrap();
    b.run_script(BEFORE).unwrap();
    b.run_script(
        "move #1 to 2 2 1\nplace spr_tent at 9 9 0 turned 30 before #3\ndelete #2\nset #5 var2 9\nraise at 30 30 radius 1 by -1",
    )
    .unwrap();
    let diff = diff(a.document(), b.document(), a.names());
    assert!(diff.left.is_empty(), "{:?}", diff.left);
    let script = write(&diff.commands.iter().cloned().map(Line::Command).collect::<Vec<_>>());
    let lines: Vec<&str> = script.lines().collect();
    assert_eq!(lines.len(), 5, "{script}");
    assert!(lines.contains(&"move #1 spr_barrel to 2 2 1"), "{script}");
    assert!(lines.contains(&"delete #2 spr_barrel"), "{script}");
    assert!(lines.contains(&"set #5 entry:2 var2 9"), "{script}");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("place spr_tent at 9 9 0") && line.ends_with("before #3")),
        "{script}"
    );
    a.run_script(&script).unwrap();
    assert_eq!(said(&a), said(&b));
}

#[test]
fn a_scene_and_itself_have_no_difference() {
    let mut a = draft();
    a.run_script(BEFORE).unwrap();
    assert_eq!(diff(a.document(), a.document(), a.names()), Default::default());
}

#[test]
fn from_everything_to_nothing_and_back() {
    let (mut full, empty) = (draft(), draft());
    full.run_script(BEFORE).unwrap();
    for (from, to) in [(&full, &empty), (&empty, &full)] {
        let mut draft = Draft::open(&from.bytes().unwrap(), support::site()).unwrap();
        let commands = diff(from.document(), to.document(), from.names()).commands;
        draft.run("there", &commands).unwrap();
        assert_eq!(said(&draft), said(to));
    }
}
