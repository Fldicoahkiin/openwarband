//! A real plugin gives the same bones in every step, whatever the number of pictures.
//!
//! `OPENWARBAND_PLUGIN` names its folder and `OPENWARBAND_RECORDINGS` the input, as paths with `;` between them.

use openwarband_play::{Host, Options, Play, Posed, Recording, STACK, Ticks};
use openwarband_window::models::Library;
use std::path::{Path, PathBuf};

struct Case {
    folder: PathBuf,
    name: String,
    library: Library,
    recording: Recording,
    steps: u64,
}

impl Case {
    fn play(&self) -> Play {
        let library = self.library.clone();
        let models = move |path: &Path| {
            library.load(path).map(|loaded| loaded.bones.clone()).map_err(|e| format!("{e:#}"))
        };
        let options = Options {
            folders: vec![self.folder.clone()],
            only: vec![self.name.clone()],
            models: Some(Box::new(models)),
            ..Options::default()
        };
        let mut play = Play::new(Host::new(options).unwrap());
        play.input = self.recording.input();
        play.plugins.world_mut().poses = Some(vec![]);
        play
    }

    /// Every pose up to the last step.
    fn run(&self, frames: &mut dyn FnMut() -> Ticks) -> Vec<Posed> {
        let mut play = self.play();
        while play.clock().steps() < self.steps {
            play.frame(frames());
        }
        let problems = play.plugins.problems();
        assert!(problems.is_empty(), "{}", problems[0]);
        let mut poses = play.plugins.world_mut().poses.take().unwrap();
        poses.retain(|pose| pose.step <= self.steps);
        poses
    }

    /// Where two runs part, in words.
    fn parting(&self, a: &[Posed], b: &[Posed]) -> Option<String> {
        let what =
            ["x", "y", "z", "turn x", "turn y", "turn z", "turn w", "size x", "size y", "size z"];
        for (a, b) in a.iter().zip(b) {
            let different = |i: &usize| a.values[*i].to_bits() != b.values[*i].to_bits();
            if let Some(i) = (0..a.values.len()).find(different) {
                let play = self.play();
                let world = play.plugins.world();
                let names = world.body(a.body).map(|body| body.figure.names.clone());
                let name = names.and_then(|names| names.get(i / 10).cloned()).unwrap_or_default();
                let (x, y) = (a.values[i], b.values[i]);
                return Some(format!(
                    "step {}, bone {name}, {}: {x} and {y}",
                    a.step,
                    what[i % 10]
                ));
            }
        }
        (a.len() != b.len()).then(|| format!("{} and {} poses", a.len(), b.len()))
    }
}

/// Frames between 1 and 180 ms, in no order. Above 100 ms the engine skips time.
fn uneven() -> impl FnMut() -> Ticks {
    let mut state = 7u64;
    move || {
        state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let share = (state >> 40) as f64 / (1u64 << 24) as f64;
        Ticks::from_seconds(share.powi(3) * 0.179 + 0.001)
    }
}

fn check(case: &Case) {
    let of = |rate: u64| move || Ticks(Ticks::PER_SECOND / rate);
    let sixty = case.run(&mut of(60));
    let bones = sixty.first().map_or(0, |pose| pose.values.len() / 10);
    println!("    {} steps, {} poses of {bones} bones", case.steps, sixty.len());
    assert!(sixty.len() as u64 >= case.steps);
    for (name, frames) in [
        ("60 again", &mut of(60) as &mut dyn FnMut() -> Ticks),
        ("15", &mut of(15)),
        ("144", &mut of(144)),
        ("uneven", &mut uneven()),
    ] {
        let parting = case.parting(&sixty, &case.run(frames));
        println!("    {name}: {}", parting.as_deref().unwrap_or("the same, bit for bit"));
        assert_eq!(parting, None, "{name} pictures a second");
    }
}

#[test]
#[ignore = "needs OPENWARBAND_PLUGIN and OPENWARBAND_RECORDINGS"]
fn a_real_plugin_gives_the_same_bones_at_any_number_of_pictures() {
    let run = || {
        let plugin =
            PathBuf::from(std::env::var_os("OPENWARBAND_PLUGIN").expect("OPENWARBAND_PLUGIN"));
        let plugin = plugin.canonicalize().unwrap();
        let recordings = std::env::var("OPENWARBAND_RECORDINGS").expect("OPENWARBAND_RECORDINGS");
        for path in recordings.split(';').filter(|path| !path.is_empty()) {
            let recording = Recording::read(Path::new(path)).unwrap();
            let last = recording.events.last().map_or(0, |event| event.step());
            let mouse = recording.events.iter().filter(|e| e.key.name() == "mouse").count();
            println!("{path}: {} events, {mouse} of them of the mouse", recording.events.len());
            check(&Case {
                folder: plugin.parent().unwrap().to_owned(),
                name: plugin.file_name().unwrap().to_string_lossy().into_owned(),
                library: Library::default(),
                recording,
                // Two seconds more, to see it come to rest.
                steps: last + 120,
            });
        }
    };
    std::thread::Builder::new().stack_size(STACK).spawn(run).unwrap().join().unwrap();
}
