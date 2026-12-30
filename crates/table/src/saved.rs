//! Whether a file has been saved since somebody looked at it.

use crate::read_file;
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hasher},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// What is in a longer file is not looked at.
const MOST_BYTES: u64 = 16 << 20;
/// Saving twice within this may leave the same time on a file. No clock of a file system is coarser.
const CLOSE: Duration = Duration::from_secs(2);

/// How a file was when somebody looked at it: when it was saved, how long it was, and right after it was saved also
/// what is in it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Saved {
    /// None if it is not there.
    time: Option<SystemTime>,
    size: u64,
    content: Option<u64>,
}

fn content(place: &Path) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    hasher.write(&read_file(place, MOST_BYTES).ok()?);
    Some(hasher.finish())
}

impl Saved {
    /// Something else than a file counts as if nothing were there, and so does a link.
    pub fn look(place: &Path) -> Self {
        let Some(about) = fs::symlink_metadata(place).ok().filter(|about| about.is_file()) else {
            return Self::default();
        };
        let mut saved = Self { time: about.modified().ok(), size: about.len(), content: None };
        if saved.age().is_some_and(|age| age < CLOSE) {
            saved.content = content(place);
        }
        saved
    }

    /// How long ago it was saved. None if it is not there.
    pub fn age(&self) -> Option<Duration> {
        // A time in the future counts as right now.
        Some(self.time?.elapsed().unwrap_or_default())
    }

    /// Looks at the file again. Says whether it is another one now, because it has come, gone or been saved.
    pub fn changed(&mut self, place: &Path) -> bool {
        let now = Self::look(place);
        let old = std::mem::replace(self, now);
        if (old.time, old.size) != (now.time, now.size) {
            return true;
        }
        // It may have been saved again since then, although its time does not say so.
        old.content.is_some_and(|old| now.content.or_else(|| content(place)) != Some(old))
    }
}

/// Files that somebody looks at now and then.
#[derive(Clone, Debug, Default)]
pub struct Watched(BTreeMap<PathBuf, Saved>);

impl Watched {
    /// Looks at a file from now on, as it is now. It may still have to come.
    pub fn watch(&mut self, place: PathBuf) {
        let saved = Saved::look(&place);
        self.0.insert(place, saved);
    }

    /// Takes over the files of another one, as they were when that one looked at them.
    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub fn places(&self) -> impl Iterator<Item = &Path> {
        self.0.keys().map(PathBuf::as_path)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, place: &Path) -> bool {
        self.0.contains_key(place)
    }

    /// Looks at all of them again. Says whether one of them is another one now.
    pub fn changed(&mut self) -> bool {
        // Every one is looked at, so that each change is told once.
        self.0.iter_mut().filter_map(|(place, saved)| saved.changed(place).then_some(())).count()
            > 0
    }
}

impl IntoIterator for Watched {
    type Item = PathBuf;
    type IntoIter = std::collections::btree_map::IntoKeys<PathBuf, Saved>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_keys()
    }
}

impl FromIterator<PathBuf> for Watched {
    fn from_iter<I: IntoIterator<Item = PathBuf>>(places: I) -> Self {
        Self(places.into_iter().map(|place| (place.clone(), Saved::look(&place))).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct File(std::path::PathBuf);

    impl File {
        fn new(name: &str) -> Self {
            let name = format!("openwarband-saved-{}-{name}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn save(&self, text: &str, time: SystemTime) {
            fs::write(&self.0, text).unwrap();
            fs::File::options().write(true).open(&self.0).unwrap().set_modified(time).unwrap();
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_file_that_is_saved_twice_at_the_same_time_has_changed() {
        let file = File::new("twice");
        let now = SystemTime::now();
        file.save("one", now);
        let mut saved = Saved::look(&file.0);
        assert!(!saved.changed(&file.0));
        file.save("two", now);
        assert!(saved.changed(&file.0));
        assert!(!saved.changed(&file.0));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_a_file_is_nothing() {
        let file = File::new("link");
        std::os::unix::fs::symlink("/dev/zero", &file.0).unwrap();
        let mut saved = Saved::look(&file.0);
        assert_eq!(saved.age(), None);
        assert!(!saved.changed(&file.0));
        fs::remove_file(&file.0).unwrap();
        file.save("one", SystemTime::now());
        assert!(saved.changed(&file.0));
    }

    #[test]
    fn a_file_changes_when_it_comes_goes_and_is_saved_later() {
        let file = File::new("later");
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let mut saved = Saved::look(&file.0);
        assert!(!saved.changed(&file.0));
        file.save("one", long_ago);
        assert!(saved.changed(&file.0));
        file.save("one", long_ago + Duration::from_secs(1));
        assert!(saved.changed(&file.0));
        fs::remove_file(&file.0).unwrap();
        assert!(saved.changed(&file.0));
    }
}
