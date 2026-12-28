//! `include/wse3.h` is generated from the Rust declarations, and has to match them.
//!
//! After a change, write it again with `WSE3_WRITE_HEADER=1 cargo test -p wse3-capi --test header`.

use std::path::Path;

fn generate() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let config = cbindgen::Config {
        language: cbindgen::Language::C,
        cpp_compat: true,
        include_guard: Some("WSE3_H".into()),
        no_includes: true,
        sys_includes: vec!["stdint.h".into()],
        style: cbindgen::Style::Both,
        documentation_style: cbindgen::DocumentationStyle::C99,
        line_length: 100,
        header: Some(HEADER.into()),
        after_includes: Some(CALL.into()),
        ..Default::default()
    };
    let bindings = cbindgen::Builder::new()
        .with_config(config)
        .with_src(folder.join("src/types.rs"))
        .with_src(folder.join("src/lib.rs"))
        .generate()
        .unwrap();
    let mut text = vec![];
    bindings.write(&mut text);
    name_calling_convention(&String::from_utf8(text).unwrap().replace("\r\n", "\n"))
}

/// Function pointers have to name their calling convention: 32-bit programs can be built with
/// another default.
fn name_calling_convention(header: &str) -> String {
    let call = "WSE3_CALL ";
    let mut out = String::new();
    let mut inside = false;
    for line in header.lines() {
        // Parameters on lines of their own line up with the first.
        let indent = if inside { " ".repeat(call.len()) } else { String::new() };
        let starts = line.contains("(*") && !line.contains("WSE3_CALL");
        inside = (inside || starts) && !line.ends_with(';');
        let line = if starts { line.replacen("(*", &format!("({call}*"), 1) } else { line.into() };
        let line = ["get_api", "build"].into_iter().fold(line, |line, name| {
            line.replace(&format!("*wse3_{name}("), &format!("*{call}wse3_{name}("))
        });
        out += &format!("{indent}{line}\n");
    }
    out
}

const HEADER: &str = "\
// The WSE3 renderer for programs in C and anything that can call it.
//
// Load the library, find wse3_get_api, and call it with WSE3_VERSION:
//
//     HMODULE library = LoadLibraryA(\"wse3_c.dll\");
//     wse3_get_api_function get = (wse3_get_api_function)GetProcAddress(library, \"wse3_get_api\");
//     const wse3_api *wse3 = get(WSE3_VERSION);
//
// All calls for a renderer come from the thread that created it. The library opens no window, runs
// no message loop and starts no thread. Structures with a struct_size are filled in by the
// default_ functions, or start with { .struct_size = sizeof(...) }. Coordinates are right-handed
// with Z up, in metres. docs/design.md has the rest of the conventions.
//
// Generated from crates/capi/src. Do not edit.";

const CALL: &str = "
#ifdef _WIN32
#define WSE3_CALL __cdecl
#else
#define WSE3_CALL
#endif

struct wse3_api;
typedef const struct wse3_api *(WSE3_CALL *wse3_get_api_function)(uint32_t version);
typedef const char *(WSE3_CALL *wse3_build_function)(void);
";

#[test]
fn the_header_matches_the_library() {
    let header = generate();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("include/wse3.h");
    if std::env::var_os("WSE3_WRITE_HEADER").is_some() {
        std::fs::write(&path, &header).unwrap();
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(current == header, "include/wse3.h is out of date, see the top of this test");
}
