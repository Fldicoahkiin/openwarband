//! Builds LuaJIT with a switch that its Rust packages do not offer.

use std::env;

/// Compiled loops look for hooks too. Without it, a script that loops forever cannot be stopped.
const SWITCH: &str = "LUAJIT_ENABLE_CHECKHOOK";

/// Errors leave machine code without the help of the system. On macOS that help crashes when memory
/// runs out in a compiled loop.
const UNWIND: &str = "LUAJIT_UNWIND_INTERNAL";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // `CL` is read by Microsoft's compiler itself, `CFLAGS` by the package that calls the others.
    let microsoft = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let (name, flag) = if microsoft { ("CL", "/D") } else { ("CFLAGS", "-D") };
    let mut value = format!("{} {flag}{SWITCH}", env::var(name).unwrap_or_default());
    if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        value += &format!(" {flag}{UNWIND}");
    }
    // SAFETY: the build script has a single thread.
    unsafe { env::set_var(name, value) };
    luajit_src::Build::new().debug(false).build().print_cargo_metadata();
}
