//! Finds out from which commit this is built. Nothing here can make a build fail.

use std::{
    path::Path,
    process::{Command, Stdio},
};

/// What decides about the programs. A changed page of the documentation is no other program.
const SOURCES: [&str; 3] = ["crates", "Cargo.toml", "Cargo.lock"];

fn main() {
    println!("cargo::rerun-if-env-changed=OPENWARBAND_COMMIT");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let git = |arguments: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(&root).args(arguments).stdin(Stdio::null()).stderr(Stdio::null());
        let output = command.output().ok().filter(|output| output.status.success())?;
        Some(String::from_utf8(output.stdout).ok()?.trim().to_owned())
    };
    // Sources that were unpacked within another repository do not belong to its commits.
    let top = git(&["rev-parse", "--show-toplevel"]);
    let top = top.and_then(|top| Path::new(&top).canonicalize().ok());
    let commit = (top.is_some() && top == root.canonicalize().ok()).then(|| {
        let watch = |path: &Path| println!("cargo::rerun-if-changed={}", path.display());
        SOURCES.iter().for_each(|source| watch(&root.join(source)));
        for file in ["HEAD", "logs/HEAD"] {
            if let Some(path) = git(&["rev-parse", "--git-path", file]) {
                watch(&root.join(path));
            }
        }
        let commit = git(&["rev-parse", "--short=7", "HEAD"])?;
        let mut status = vec!["status", "--porcelain", "--"];
        status.extend(SOURCES);
        let clean = git(&status).is_none_or(|changes| changes.is_empty());
        Some(if clean { commit } else { commit + "+changes" })
    });
    // Whoever packs the sources without their history can say what they are.
    let given = || std::env::var("OPENWARBAND_COMMIT").ok();
    let commit = commit.flatten().or_else(given).filter(|commit| {
        let fine = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
        (1..=64).contains(&commit.len()) && commit.chars().all(fine)
    });
    println!("cargo::rustc-env=OPENWARBAND_BUILT_FROM={}", commit.as_deref().unwrap_or("unknown"));
}
