//! `docs/ai-tools.md` and its Chinese version are written from the list of tools, and have to match
//! it.
//!
//! After a change, write them again with
//! `OPENWARBAND_WRITE_REFERENCE=1 cargo test -p openwarband-agent --test reference`.

use openwarband_agent::reference;
use openwarband_play::Language;
use std::path::Path;

#[test]
fn the_pages_match_the_tools() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for (file, language) in
        [("ai-tools.md", Language::English), ("zh-CN/ai-tools.md", Language::Chinese)]
    {
        let (path, text) = (docs.join(file), reference(language));
        if std::env::var_os("OPENWARBAND_WRITE_REFERENCE").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(current == text, "docs/{file} is out of date, see the top of this test");
    }
}
