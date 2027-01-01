//! Hears from the system when files have changed, so that nobody has to look at every one of them again and again.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::AccessKind};
use openwarband_words::say;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Folders that somebody wants to hear of.
pub struct Watch {
    /// None if the system does not tell, and then everything counts as changed.
    watcher: Option<RecommendedWatcher>,
    changed: Arc<AtomicBool>,
    /// What was asked for the last time, each with whether what is in its folders counts as well.
    wanted: BTreeMap<PathBuf, bool>,
    /// Those that the system tells of.
    told: BTreeSet<PathBuf>,
}

impl Default for Watch {
    fn default() -> Self {
        // Whatever was saved before this has not been looked at yet.
        let changed = Arc::new(AtomicBool::new(true));
        let tells = changed.clone();
        let heard = move |event: notify::Result<Event>| {
            let is_only_read = matches!(
                event,
                Ok(Event { kind: EventKind::Access(kind), .. })
                    if !matches!(kind, AccessKind::Close(notify::event::AccessMode::Write))
            );
            // An error may stand for changes that got lost.
            if !is_only_read {
                tells.store(true, Ordering::Relaxed);
            }
        };
        let watcher = notify::recommended_watcher(heard).map_err(gives_up).ok();
        Self { watcher, changed, wanted: BTreeMap::new(), told: BTreeSet::new() }
    }
}

fn gives_up(error: notify::Error) {
    let line = say!(
        "the system does not tell when files are saved, so they are all looked at twice a second: {error}",
        "系统不通知文件的改动，改为每秒把它们都查两遍：{error}"
    );
    eprintln!("{line}");
}

impl Watch {
    /// Whether anything in these folders may have changed since the last time, or the folders are others. With `true`
    /// beside a folder, what is in the folders in it counts as well. One that is not there yet is heard of as soon as
    /// it comes, if the folder that it belongs into is among them.
    pub fn changed(&mut self, folders: impl IntoIterator<Item = (PathBuf, bool)>) -> bool {
        let wanted: BTreeMap<_, _> = folders.into_iter().collect();
        let has_changed = self.changed.swap(false, Ordering::Relaxed) || wanted != self.wanted;
        if !has_changed {
            return self.watcher.is_none();
        }
        self.wanted = wanted;
        if let Err(error) = self.ask() {
            gives_up(error);
            self.watcher = None;
        }
        true
    }

    /// Asks the system to tell of everything that is wanted and there.
    fn ask(&mut self) -> notify::Result<()> {
        let Some(watcher) = &mut self.watcher else { return Ok(()) };
        let is_within = |folder: &Path| {
            let mut above = folder.ancestors().skip(1);
            above.any(|above| self.wanted.get(above) == Some(&true))
        };
        let wanted = self.wanted.iter().filter(|(folder, _)| folder.is_dir() && !is_within(folder));
        let wanted: BTreeMap<_, _> = wanted.collect();
        self.told.retain(|folder| {
            let stays = wanted.contains_key(folder);
            if !stays {
                // Fails if it is gone, which is as good.
                let _ = watcher.unwatch(folder);
            }
            stays
        });
        for (folder, deep) in wanted {
            if self.told.contains(folder) {
                continue;
            }
            let mode = if *deep { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
            watcher.watch(folder, mode)?;
            self.told.insert(folder.clone());
            // It may have changed before the system was asked to tell.
            self.changed.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let own = format!("openwarband-watch-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(own);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hears(watch: &mut Watch, folders: &[(&Path, bool)]) -> bool {
        let until = Instant::now() + Duration::from_secs(20);
        let all = || folders.iter().map(|(folder, deep)| (folder.to_path_buf(), *deep));
        while Instant::now() < until {
            if watch.changed(all()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// Waits until the system has told all that happened before.
    fn settle(watch: &mut Watch, folders: &[(&Path, bool)]) {
        let mut quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(500) {
            if watch.changed(folders.iter().map(|(folder, deep)| (folder.to_path_buf(), *deep))) {
                quiet = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_file_deep_in_a_folder_is_heard_of_when_it_is_saved() {
        let root = Folder::new("deep");
        let inner = root.0.join("one/screens");
        fs::create_dir_all(&inner).unwrap();
        let (mut watch, folders) = (Watch::default(), [(&*root.0, true)]);
        settle(&mut watch, &folders);
        fs::write(inner.join("menu.lua"), "return {}").unwrap();
        assert!(hears(&mut watch, &folders));
    }

    #[test]
    fn a_folder_that_comes_later_is_heard_of_too() {
        let root = Folder::new("later");
        let screens = root.0.join("screens");
        let (mut watch, folders) =
            (Watch::default(), [(&*root.0, false), (screens.as_path(), true)]);
        settle(&mut watch, &folders);
        fs::create_dir(&screens).unwrap();
        assert!(hears(&mut watch, &folders));
        settle(&mut watch, &folders);
        fs::write(screens.join("menu.lua"), "return {}").unwrap();
        assert!(hears(&mut watch, &folders));
    }
}
