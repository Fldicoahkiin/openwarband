//! `include/openwarband.h` is generated from the Rust declarations, and has to match them.
//!
//! After a change, write it again with `OPENWARBAND_WRITE_HEADER=1 cargo test -p openwarband-capi --test header`.

use std::path::Path;

fn generate() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let config = cbindgen::Config {
        language: cbindgen::Language::C,
        cpp_compat: true,
        include_guard: Some("OPENWARBAND_H".into()),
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
    let call = "OPENWARBAND_CALL ";
    let mut out = String::new();
    let mut inside = false;
    for line in header.lines() {
        // Parameters on lines of their own line up with the first.
        let indent = if inside { " ".repeat(call.len()) } else { String::new() };
        let starts = line.contains("(*") && !line.contains("OPENWARBAND_CALL");
        inside = (inside || starts) && !line.ends_with(';');
        let line = if starts { line.replacen("(*", &format!("({call}*"), 1) } else { line.into() };
        let line = ["get_api", "build"].into_iter().fold(line, |line, name| {
            line.replace(&format!("*openwarband_{name}("), &format!("*{call}openwarband_{name}("))
        });
        out += &format!("{indent}{line}\n");
    }
    out
}

const HEADER: &str = "\
// The OpenWarband renderer for programs in C and anything that can call it.
//
// Load the library, find openwarband_get_api, and call it with OPENWARBAND_VERSION:
//
//     HMODULE library = LoadLibraryA(\"openwarband_c.dll\");
//     openwarband_get_api_function get = (openwarband_get_api_function)GetProcAddress(library, \"openwarband_get_api\");
//     const openwarband_api *openwarband = get(OPENWARBAND_VERSION);
//
// All calls for a renderer come from the thread that created it. The library opens no window, runs
// no message loop and starts no thread. Structures with a struct_size are filled in by the
// default_ functions, or start with { .struct_size = sizeof(...) }. Coordinates are right-handed
// with Z up, in metres. docs/design.md has the rest of the conventions.
//
// Generated from crates/capi/src. Do not edit.";

const CALL: &str = "
#ifdef _WIN32
#define OPENWARBAND_CALL __cdecl
#else
#define OPENWARBAND_CALL
#endif

struct openwarband_api;
typedef const struct openwarband_api *(OPENWARBAND_CALL *openwarband_get_api_function)(uint32_t version);
typedef const char *(OPENWARBAND_CALL *openwarband_build_function)(void);
";

#[test]
fn the_header_matches_the_library() {
    let header = generate();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("include/openwarband.h");
    if std::env::var_os("OPENWARBAND_WRITE_HEADER").is_some() {
        std::fs::write(&path, &header).unwrap();
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(current == header, "include/openwarband.h is out of date, see the top of this test");
}
