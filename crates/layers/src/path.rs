//! Paths that come from plugins. They are checked as texts before anything looks at the disk: on Windows it is
//! enough to ask whether `\\server\share\file` is there to call that server and tell it who is asking.

use openwarband_words::{Words, say};

/// Bytes of a path. Longer ones exist only in mistakes and tricks.
pub const LONGEST_PATH: usize = 1000;

/// Names that Windows takes for devices, whatever comes after a dot. Reading some of them waits for a
/// key or for a cable.
pub fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let numbered = |start| {
        let rest = stem.strip_prefix(start);
        rest.is_some_and(|rest| {
            ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].contains(&rest)
        })
    };
    matches!(&*stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || numbered("com")
        || numbered("lpt")
}

/// The names that a path consists of, if it stays in its folder.
pub fn path_names(path: &str) -> Result<Vec<&str>, Words> {
    let shown: String = path.chars().take(80).collect();
    if path.len() > LONGEST_PATH {
        let bytes = path.len();
        return Err(say!(
            "{shown}… has {bytes} bytes; {LONGEST_PATH} are the most",
            "{shown}… 有 {bytes} 字节，最多 {LONGEST_PATH} 字节"
        ));
    }
    let outside =
        || say!("{path} is outside the folder of the plugin", "{path} 在插件的文件夹外面");
    // A colon is a drive, or a second stream of a file. A slash in front is the root or a server.
    if path.contains([':', '\0']) || path.starts_with(['/', '\\']) {
        return Err(outside());
    }
    let mut names = vec![];
    for name in path.split(['/', '\\']) {
        match name {
            "" | "." => {}
            ".." => return Err(outside()),
            // Windows leaves these out, so that they would be another way to write a name.
            _ if name.ends_with(['.', ' ']) => {
                return Err(say!(
                    "{path}: a name cannot end with a dot or a space",
                    "{path}：名称不能以点或空格结尾"
                ));
            }
            _ if is_device(name) => {
                return Err(say!(
                    "{path}: {name} is a device on Windows",
                    "{path}：{name} 在 Windows 上是设备的名称"
                ));
            }
            _ => names.push(name),
        }
    }
    Ok(names)
}
