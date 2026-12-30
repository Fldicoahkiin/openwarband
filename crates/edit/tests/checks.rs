//! What the checks say about the scenes of a whole module, which people have made with care.
//!
//! `OPENWARBAND_GAME` is the folder of the game and `OPENWARBAND_GROUNDS` that of the measured heights.
//! `OPENWARBAND_CHECK` names a scene of which every finding is printed.

use openwarband_assets::{Library, Scene};
use openwarband_edit::{
    Draft, Names, Site,
    check::{Checker, Fault, Module},
};
use openwarband_stage::ground::Heights;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

#[derive(Default)]
struct Sum {
    scenes: usize,
    objects: usize,
    /// Findings, and scenes that have some.
    counts: BTreeMap<Fault, (usize, usize)>,
    names: BTreeMap<(Fault, String), usize>,
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_GROUNDS"]
fn scenes_that_people_have_made_are_mostly_quiet() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let library = Library::open(&folder("OPENWARBAND_GAME"), "Native").unwrap();
    let grounds = folder("OPENWARBAND_GROUNDS");
    let wanted = std::env::var("OPENWARBAND_CHECK").ok();
    let scenes: Vec<&Scene> = library
        .scenes
        .iter()
        .filter(|scene| wanted.as_ref().is_none_or(|wanted| *wanted == scene.name))
        .filter(|scene| library.scene_path(&scene.name).is_ok())
        .collect();
    let (next, all) = (AtomicUsize::new(0), Mutex::new(Sum::default()));
    let start = Instant::now();
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                while let Some(scene) = scenes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let heights = scene.generated().then(|| Heights::read(&grounds, &scene.name));
                    let heights = heights.and_then(Result::unwrap);
                    let names = Names::new(&library);
                    let site = Site { names, grid: scene.grid(), heights };
                    let bytes = std::fs::read(library.scene_path(&scene.name).unwrap()).unwrap();
                    let draft = Draft::open(&bytes, site).unwrap();
                    let begin = Instant::now();
                    let module = Module::new(&library, &scene.name).unwrap();
                    let report = Checker::new(module).check(&draft).unwrap();
                    let (took, count) = (begin.elapsed().as_secs_f64(), draft.objects().count());
                    if took > 5.0 {
                        println!("{} with {count} objects took {took:.0} s", scene.name);
                    }
                    let all = &mut *all.lock().unwrap();
                    (all.scenes, all.objects) = (all.scenes + 1, all.objects + count);
                    let mut found: BTreeMap<Fault, usize> = BTreeMap::new();
                    for finding in &report.findings {
                        *found.entry(finding.fault).or_default() += 1;
                        let name = (finding.fault, finding.name.clone());
                        *all.names.entry(name).or_default() += 1;
                        if wanted.is_some() {
                            let (id, at) = (finding.object, finding.at);
                            let (what, help) = (&finding.what.zh, &finding.help.zh);
                            let code = finding.fault.code();
                            println!("{code} {id} {} at {at:?}: {what}。{help}。", finding.name);
                            finding.mend.iter().for_each(|mend| println!("    {mend}"));
                        }
                    }
                    for (fault, count) in found {
                        let (findings, scenes) = all.counts.entry(fault).or_default();
                        (*findings, *scenes) = (*findings + count, *scenes + 1);
                    }
                }
            });
        }
    });
    let Sum { scenes, objects, counts, names } = all.into_inner().unwrap();
    println!("{scenes} scenes with {objects} objects in {:.0} s", start.elapsed().as_secs_f64());
    for (fault, (count, scenes)) in &counts {
        let of = names.iter().filter(|((f, _), _)| f == fault);
        let mut most: Vec<(&String, usize)> = of.map(|((_, name), n)| (name, *n)).collect();
        most.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let most = &most[..most.len().min(14)];
        println!("{}: {count} in {scenes} scenes: {most:?}", fault.code());
    }
}
