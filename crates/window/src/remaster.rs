//! Models and textures in place of those of the game: from the folders of plugins, and from others that somebody has
//! named. A scene is loaded again when one of its files is saved.

use openwarband_layers::REMASTER;
use openwarband_play::{Host, Parameters};
use openwarband_remaster::{Pack, Packs};
use openwarband_stage::remade::FromPacks;
use openwarband_table::Watched;
use openwarband_words::Words;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

/// Pictures between two looks at the plugins and at the parameters.
const OFTEN: u32 = 20;
/// Between two looks at the files. A file that is being written has come to rest when a look finds nothing new.
const PAUSE: Duration = Duration::from_millis(500);
const NUMBERS: [&str; 3] = ["remaster.on", "remaster.texture_size", "remaster.memory"];

/// What decides on the packs of a scene.
#[derive(Debug, PartialEq)]
struct Wanted {
    folders: Vec<PathBuf>,
    numbers: [f64; 3],
}

pub(crate) struct Remaster {
    given: Vec<PathBuf>,
    /// How the scene that is there was loaded.
    loaded: Option<Wanted>,
    /// Folders whose content belongs to the packs, besides the files that were read.
    places: Vec<PathBuf>,
    watch: Option<Watch>,
    /// The same for the map of the campaign.
    map_watch: Option<Watch>,
    /// How many files and problems of the scene are known. More of both can come while a mission goes on.
    known: [usize; 2],
    pictures: u32,
}

impl Remaster {
    /// These folders count more than those of plugins, and the last of them the most.
    pub fn new(given: Vec<PathBuf>) -> Self {
        Self {
            given,
            loaded: None,
            places: vec![],
            watch: None,
            map_watch: None,
            known: [0; 2],
            pictures: 0,
        }
    }

    fn wanted(&self, plugins: &Host, parameters: &Parameters) -> Wanted {
        let has = |folder: &PathBuf| std::fs::symlink_metadata(folder.join(REMASTER)).is_ok();
        let plugins = plugins.folders().map(Path::to_owned).filter(has);
        Wanted {
            folders: plugins.chain(self.given.iter().cloned()).collect(),
            numbers: NUMBERS.map(|name| parameters.value(name)),
        }
    }

    /// Whether there is anything that a scene could be loaded with.
    pub fn any(&self, plugins: &Host) -> bool {
        !self.wanted(plugins, &plugins.world().parameters).folders.is_empty()
    }

    /// The packs as they are now. What is wrong with them is printed.
    pub fn packs(&self, plugins: &Host) -> Packs {
        let world = plugins.world();
        let folders = self.wanted(plugins, &world.parameters).folders;
        let packs: Vec<_> = folders.iter().filter_map(|folder| Pack::open(folder)).collect();
        for pack in &packs {
            pack.problems.iter().for_each(|problem| println!("{}: {problem}", pack.name));
        }
        Packs::new(packs.into_iter().map(Arc::new).collect()).chosen(&world.parameters)
    }

    /// The same for a scene that is about to be loaded.
    pub fn open(&mut self, plugins: &Host) -> Packs {
        let packs = self.packs(plugins);
        self.loaded = Some(self.wanted(plugins, &plugins.world().parameters));
        (self.watch, self.known) = (None, [0; 2]);
        self.places = places(&packs);
        packs
    }

    /// Whether a scene has got more from packs since [`Self::follow`].
    pub fn has_grown(&self, from: &FromPacks) -> bool {
        self.pictures.is_multiple_of(OFTEN) && self.known != [from.files.len(), from.problems.len()]
    }

    /// Prints what a scene has from packs, and begins to watch its files. The answer is
    /// the first thing that is wrong and was not said before.
    pub fn follow(&mut self, report: &FromPacks) -> Option<String> {
        let known = std::mem::replace(&mut self.known, [report.files.len(), report.problems.len()]);
        if self.places.is_empty() {
            self.watch = None;
            return None;
        }
        let new = tell(report, known[1]);
        self.watch = Some(Watch::over(&report.files, &self.places));
        new
    }

    /// The same for the map of the campaign.
    pub fn follow_map(&mut self, report: &FromPacks, plugins: &Host) -> Option<String> {
        let wanted = self.wanted(plugins, &plugins.world().parameters);
        if wanted.folders.is_empty() {
            return None;
        }
        let kinds = wanted.folders.iter().flat_map(|own| [own.clone(), own.join(REMASTER)]);
        self.map_watch = Some(Watch::over(&report.files, &kinds.collect::<Vec<_>>()));
        self.loaded.get_or_insert(wanted);
        tell(report, 0)
    }

    /// Whether everything has to be loaded again. It is said once.
    pub fn changed(&mut self, plugins: &Host) -> bool {
        self.pictures += 1;
        if !self.pictures.is_multiple_of(OFTEN) {
            return false;
        }
        let saved = [&self.watch, &self.map_watch].into_iter().flatten().any(Watch::saw);
        let wanted = self.wanted(plugins, &plugins.world().parameters);
        let differs = match &self.loaded {
            Some(loaded) => wanted != *loaded,
            None => !wanted.folders.is_empty(),
        };
        if saved || differs {
            (self.loaded, self.watch, self.map_watch) = (Some(wanted), None, None);
        }
        saved || differs
    }
}

/// Folders of packs that something can be put into.
fn places(packs: &Packs) -> Vec<PathBuf> {
    let kinds = ["", "meshes", "materials", "textures", "replace.lua"];
    packs.iter().flat_map(|pack| kinds.map(|kind| pack.folder.join(kind))).collect()
}

/// Prints what there is from packs, and what is wrong but for so much that was said before. The answer is the first
/// of that.
fn tell(report: &FromPacks, known: usize) -> Option<String> {
    let FromPacks { meshes, materials, textures, megabytes, smaller, problems, .. } = report;
    println!(
        "from packs: {} models, {} materials and {} textures, {megabytes:.0} MB; {smaller} textures made smaller",
        meshes.len(),
        materials.len(),
        textures.len()
    );
    let said = |[en, zh]: &[String; 2]| Words { en: en.clone(), zh: zh.clone() }.to_string();
    let new = || problems.iter().skip(known).map(said);
    new().for_each(|problem| println!("{problem}"));
    new().next()
}

/// Looks at files on a thread of its own until one has changed, or until nobody asks any more.
struct Watch(Arc<AtomicBool>);

/// When something was last put into a folder, or taken out.
fn stirred(folder: &PathBuf) -> Option<SystemTime> {
    let about = std::fs::symlink_metadata(folder).ok()?;
    about.modified().ok().filter(|_| about.is_dir())
}

impl Watch {
    /// Looks at files that were read, and at the folders that others may come into.
    fn over(files: &BTreeSet<PathBuf>, places: &[PathBuf]) -> Self {
        // What a material has besides is found by looking into its folder.
        let folders = files.iter().filter_map(|file| file.parent()).map(Path::to_owned);
        let all = files.iter().cloned().chain(folders).chain(places.iter().cloned());
        Self::new(all.collect::<BTreeSet<_>>().into_iter().collect())
    }

    fn new(places: Vec<PathBuf>) -> Self {
        let saw = Arc::new(AtomicBool::new(false));
        let asked = Arc::downgrade(&saw);
        let mut files: Watched = places.iter().cloned().collect();
        let mut folders: Vec<_> = places.iter().map(stirred).collect();
        std::thread::spawn(move || {
            let mut changed = false;
            while asked.strong_count() > 0 {
                std::thread::sleep(PAUSE);
                let now = places.iter().map(stirred).collect();
                let before = std::mem::replace(&mut folders, now);
                if files.changed() || folders != before {
                    changed = true;
                } else if changed {
                    if let Some(saw) = asked.upgrade() {
                        saw.store(true, Ordering::Relaxed);
                    }
                    return;
                }
            }
        });
        Self(saw)
    }

    fn saw(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
