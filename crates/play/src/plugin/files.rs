//! The files of a plugin: everything in its folder and nothing outside.

use std::{
    io,
    path::{Component, Path, PathBuf},
};

/// More than this is not read at once.
const MOST_BYTES: u64 = 256 << 20;

/// The place of a file that a script names by a path within its folder. The error is a sentence.
pub fn within(folder: &Path, path: &str) -> Result<PathBuf, String> {
    let outside = || format!("{path} is outside the folder of the plugin");
    let mut whole = folder.to_owned();
    // A colon is a drive or a second stream of a file on Windows.
    if path.contains(':') {
        return Err(outside());
    }
    for part in Path::new(&path.replace('\\', "/")).components() {
        match part {
            Component::Normal(name) => whole.push(name),
            Component::CurDir => {}
            _ => return Err(outside()),
        }
    }
    let missing = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => format!("{path} is not in the folder of the plugin"),
        _ => format!("{path}: {e}"),
    };
    // Links may lead out as well.
    let real = whole.canonicalize().map_err(missing)?;
    if !real.starts_with(folder.canonicalize().map_err(missing)?) {
        return Err(outside());
    }
    Ok(whole)
}

pub fn read(folder: &Path, path: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let place = within(folder, path)?;
    let about = std::fs::metadata(&place).map_err(|e| format!("{path}: {e}"))?;
    if about.is_dir() {
        return Err(format!("{path} is a folder"));
    }
    if about.len() > MOST_BYTES {
        return Err(format!(
            "{path} has {} MB; {} are the most",
            about.len() >> 20,
            MOST_BYTES >> 20
        ));
    }
    let mut bytes = std::fs::read(&place).map_err(|e| format!("{path}: {e}"))?;
    // Editors on Windows like to put a mark in front that Lua does not know.
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    Ok((place, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_outside_the_folder_can_be_named() {
        let base = std::env::temp_dir().join(format!("wse3-files-{}", std::process::id()));
        let folder = base.join("mine");
        std::fs::create_dir_all(folder.join("core")).unwrap();
        std::fs::write(folder.join("core/a.lua"), "\u{feff}return 1").unwrap();
        std::fs::write(base.join("secret.lua"), "").unwrap();
        assert_eq!(read(&folder, "core/a.lua").unwrap().1, b"return 1");
        assert_eq!(read(&folder, ".\\core\\a.lua").unwrap().1, b"return 1");
        let full = base.join("secret.lua").display().to_string();
        for path in ["../secret.lua", "core/../../secret.lua", "C:secret.lua", "/etc/passwd", &full]
        {
            let problem = read(&folder, path).unwrap_err();
            assert!(problem.contains("outside"), "{path}: {problem}");
        }
        assert!(read(&folder, "core/b.lua").unwrap_err().contains("not in the folder"));
        assert!(read(&folder, "core").unwrap_err().contains("is a folder"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_out_is_not_followed() {
        let base = std::env::temp_dir().join(format!("wse3-links-{}", std::process::id()));
        std::fs::create_dir_all(base.join("mine")).unwrap();
        std::fs::write(base.join("secret.lua"), "").unwrap();
        let link = base.join("mine/link.lua");
        if !link.exists() {
            std::os::unix::fs::symlink(base.join("secret.lua"), &link).unwrap();
        }
        assert!(read(&base.join("mine"), "link.lua").unwrap_err().contains("outside"));
    }
}
