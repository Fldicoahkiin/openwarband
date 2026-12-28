//! `docs/ai-tools.md` and its Chinese version are written from the list of tools, and have to match
//! it.
//!
//! After a change, write them again with
//! `WSE3_WRITE_REFERENCE=1 cargo test -p wse3-agent --test reference`.

use std::path::Path;
use wse3_agent::reference;
use wse3_play::Language;

#[test]
fn the_pages_match_the_tools() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for (file, language) in
        [("ai-tools.md", Language::English), ("zh-CN/ai-tools.md", Language::Chinese)]
    {
        let (path, text) = (docs.join(file), reference(language));
        if std::env::var_os("WSE3_WRITE_REFERENCE").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(current == text, "docs/{file} is out of date, see the top of this test");
    }
}
