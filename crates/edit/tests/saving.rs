//! There is a whole file at every moment, whatever happens.

#[allow(dead_code)]
mod support;

use openwarband_edit::save;
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use support::{draft, empty};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("openwarband-save-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // What the system has not let go of yet stays in its folder for temporary files.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two scenes of a few hundred kilobytes.
fn scenes() -> [Vec<u8>; 2] {
    ["spr_tent", "spr_barrel"].map(|name| {
        let mut draft = draft();
        let line = |i: u32| format!("place {name} at {} {} 0\n", i % 40, i / 100);
        draft.run_script(&(0..4000).map(line).collect::<String>()).unwrap();
        draft.bytes().unwrap()
    })
}

fn old(path: &Path) -> PathBuf {
    path.with_extension("sco.old")
}

#[test]
fn the_file_from_before_is_kept() {
    let folder = Folder::new("kept");
    let path = folder.0.join("SceneObj").join("scn_camp.sco");
    let [one, other] = scenes();
    let saved = save(&path, &one).unwrap();
    assert_eq!((saved.previous, std::fs::read(&path).unwrap() == one), (None, true));
    let saved = save(&path, &other).unwrap();
    assert_eq!(saved.previous, Some(old(&path)));
    assert!(std::fs::read(&path).unwrap() == other && std::fs::read(old(&path)).unwrap() == one);
    // Nothing has changed, so the file from before is still worth keeping.
    assert_eq!(save(&path, &other).unwrap().previous, None);
    assert!(std::fs::read(old(&path)).unwrap() == one);
    let names = std::fs::read_dir(path.parent().unwrap()).unwrap();
    assert_eq!(names.count(), 2);
}

#[test]
fn what_could_not_be_read_again_is_not_written() {
    let folder = Folder::new("damaged");
    let path = folder.0.join("scn_camp.sco");
    save(&path, &empty()).unwrap();
    for damaged in [&empty()[..20], b"", &[7; 400]] {
        assert_eq!(save(&path, damaged).unwrap_err().code, "bad_file");
        assert!(std::fs::read(&path).unwrap() == empty() && !old(&path).exists());
    }
}

/// Saves for as long as it is let, if the test below has started it.
#[test]
fn a_process_that_saves_all_the_time() {
    let Some(path) = std::env::var_os("OPENWARBAND_SAVE_UNTIL_KILLED") else { return };
    let path = PathBuf::from(path);
    let scenes = scenes();
    for scene in scenes.iter().cycle() {
        save(&path, scene).unwrap();
    }
}

#[test]
fn a_process_that_is_killed_leaves_a_whole_file() {
    let folder = Folder::new("killed");
    let path = folder.0.join("scn_camp.sco");
    let [one, other] = scenes();
    save(&path, &one).unwrap();
    let whole = |path: &Path| {
        let bytes = std::fs::read(path).unwrap();
        bytes == one || bytes == other
    };
    for round in 0..40 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_process_that_saves_all_the_time"])
            .env("OPENWARBAND_SAVE_UNTIL_KILLED", &path)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // Until it saves, and then for a time that is another one in every round.
        let written = || std::fs::metadata(old(&path)).and_then(|about| about.modified()).ok();
        let (before, start) = (written(), Instant::now());
        while written() == before {
            assert!(start.elapsed() < Duration::from_secs(60), "it saves nothing");
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_micros(round * 777));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(whole(&path) && whole(&old(&path)), "round {round}");
    }
    // What the last one has left does not stand in the way.
    save(&path, &one).unwrap();
    assert!(std::fs::read(&path).unwrap() == one);
}
