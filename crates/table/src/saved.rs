//! Whether a file has been saved since somebody looked at it.

use std::{
    fs,
    hash::{DefaultHasher, Hasher},
    path::Path,
    time::{Duration, SystemTime},
};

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
    hasher.write(&fs::read(place).ok()?);
    Some(hasher.finish())
}

impl Saved {
    pub fn look(place: &Path) -> Self {
        let Ok(about) = fs::metadata(place) else { return Self::default() };
        let time = about.modified().ok();
        // A time in the future counts as right now.
        let close = time.is_some_and(|time| time.elapsed().map_or(true, |age| age < CLOSE));
        let content = if close { content(place) } else { None };
        Self { time, size: about.len(), content }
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
