//! The file that says where the engine listens, with a word that is new every time. Only the user who
//! runs the engine can read it.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Key {
    pub url: String,
    pub token: String,
    /// What the player allows: `player`, `test` or `editor`.
    pub access: String,
    /// The process that listens.
    pub process: u32,
}

/// Where the file is if nobody says otherwise.
pub fn usual_place() -> Result<PathBuf> {
    Ok(own_folder()?.join("agent.json"))
}

/// The folder in which the engine keeps what belongs to this player.
pub fn own_folder() -> Result<PathBuf> {
    let folder = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| Path::new(&home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))
    };
    Ok(folder.context("this user has no folder for programs")?.join("openwarband"))
}

impl Key {
    pub fn new(url: String, access: &str) -> Result<Self> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|error| anyhow::anyhow!("no random numbers: {error}"))?;
        let token = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self { url, token, access: access.to_owned(), process: std::process::id() })
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        serde_json::from_str(&text).with_context(|| path.display().to_string())
    }

    /// Compares every byte, however early they differ.
    pub fn is(&self, token: &str) -> bool {
        let (a, b) = (self.token.as_bytes(), token.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0, |sum, (a, b)| sum | (a ^ b)) == 0
    }
}

/// The file on the disk. It goes when this does.
pub struct KeyFile {
    pub path: PathBuf,
    token: String,
}

impl KeyFile {
    pub fn write(path: &Path, key: &Key) -> Result<Self> {
        let told = || path.display().to_string();
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).with_context(told)?;
        }
        // One that is left over has the rights that somebody else gave it.
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error).with_context(told);
            }
            _ => {}
        }
        let text = serde_json::to_vec_pretty(key)?;
        write_for_this_user(path, &text).with_context(told)?;
        Ok(Self { path: path.to_owned(), token: key.token.clone() })
    }
}

impl Drop for KeyFile {
    fn drop(&mut self) {
        // Another engine may have put its own there meanwhile.
        if Key::read(&self.path).is_ok_and(|key| key.is(&self.token)) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
fn write_for_this_user(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(text)
}

/// The file is made with its rights, so there is no moment in which others could open it.
#[cfg(windows)]
fn write_for_this_user(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::{fs::File, io::Write, os::windows::io::FromRawHandle};
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
            Security::{
                Authorization::{
                    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                    SDDL_REVISION_1,
                },
                GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
                TOKEN_USER, TokenUser,
            },
            Storage::FileSystem::{
                CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
            },
            System::Threading::{GetCurrentProcess, OpenProcessToken},
        },
        core::{HSTRING, PWSTR},
    };

    // SAFETY: every out parameter is valid for its call, the buffer is as large as Windows asks for
    // and aligned for the structure at its start, and what Windows has allocated is freed once.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut length = 0;
        // The first call fails and tells the length.
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut length);
        let mut buffer = vec![0u64; (length as usize).div_ceil(8).max(8)];
        let room = (buffer.len() * 8) as u32;
        let at = buffer.as_mut_ptr().cast();
        let asked = GetTokenInformation(token, TokenUser, Some(at), room, &mut length);
        let _ = CloseHandle(token);
        asked?;
        let user = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut name = PWSTR::null();
        ConvertSidToStringSidW(user, &mut name)?;
        let sid = name.to_string();
        LocalFree(Some(HLOCAL(name.0.cast())));
        let sid = sid.map_err(std::io::Error::other)?;
        // Nothing is inherited, and there is one entry: everything for this user.
        let rights = HSTRING::from(format!("D:P(A;;FA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rights,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let file = CreateFileW(
            &HSTRING::from(path),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            Some(&attributes),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        );
        LocalFree(Some(HLOCAL(descriptor.0)));
        File::from_raw_handle(file?.0).write_all(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_new_every_time_and_goes_with_its_file() {
        let path = std::env::temp_dir()
            .join(format!("openwarband-key-{}", std::process::id()))
            .join("a.json");
        let keys = [0, 1].map(|_| Key::new("http://127.0.0.1:1/mcp".into(), "player").unwrap());
        assert!(keys[0].token.len() == 64 && keys[0].token != keys[1].token);
        assert!(keys[0].is(&keys[0].token) && !keys[0].is(&keys[1].token) && !keys[0].is(""));
        let first = KeyFile::write(&path, &keys[0]).unwrap();
        assert_eq!(Key::read(&path).unwrap().token, keys[0].token);
        // A second engine takes the place, and the first one leaves its file alone.
        let second = KeyFile::write(&path, &keys[1]).unwrap();
        drop(first);
        assert_eq!(Key::read(&path).unwrap().token, keys[1].token);
        drop(second);
        assert!(!path.exists());
    }
}
