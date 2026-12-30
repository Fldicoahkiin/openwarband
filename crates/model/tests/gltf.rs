//! GLB files against a reader written in Python from the specification.

mod support;

use support::{files, folder, gltf::compare};

#[test]
#[ignore = "needs OPENWARBAND_MODELS and Python with numpy"]
fn nodes_and_vertices_are_where_the_specification_puts_them() {
    let files = files(&folder("OPENWARBAND_MODELS"), &["glb"]);
    assert!(!files.is_empty());
    for path in files {
        compare(&path, None);
    }
}
