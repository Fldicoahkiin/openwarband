//! Which version of OpenWarband this is, for whoever reports a problem.

/// The version, and the commit that it was built from, such as `0.1.0 (1234567)`. `+changes` follows the
/// commit if the sources were others than those of the commit, and `unknown` stands for it if nobody
/// could tell.
pub const VERSION: &str =
    concat!(env!("CARGO_PKG_VERSION"), " (", env!("OPENWARBAND_BUILT_FROM"), ")");

#[test]
fn it_has_a_version_and_a_commit() {
    let (version, commit) = VERSION.split_once(" (").expect("two parts");
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    assert!(commit.ends_with(')') && commit.len() > 1, "{VERSION}");
}
