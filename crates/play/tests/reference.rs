//! `docs/script-api.md`, `docs/parameters.md` and their Chinese versions are written from the lists in
//! the code, and have to match them.
//!
//! After a change, write them again with
//! `OPENWARBAND_WRITE_REFERENCE=1 cargo test -p openwarband-play --test reference`.

use openwarband_play::{Host, Language, Options, parameter_page, reference};
use std::path::Path;

fn check(file: &str, text: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(file);
    if std::env::var_os("OPENWARBAND_WRITE_REFERENCE").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(current == text, "docs/{file} is out of date, see the top of this test");
}

#[test]
fn the_pages_match_the_functions() {
    check("script-api.md", &reference(Language::English));
    check("zh-CN/script-api.md", &reference(Language::Chinese));
}

#[test]
fn the_pages_match_the_parameters() {
    let host = Host::new(Options::default()).unwrap();
    // Parts of the engine that plugins do not need, such as the pictures, add theirs here.
    let parameters = host.world().parameters.clone();
    check("parameters.md", &parameter_page(&parameters, Language::English));
    check("zh-CN/parameters.md", &parameter_page(&parameters, Language::Chinese));
}
