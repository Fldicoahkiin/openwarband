//! The readers that come with the library.

mod gltf;
mod pmx;

use crate::Reader;

pub fn all() -> Vec<Box<dyn Reader>> {
    vec![Box::new(gltf::Gltf), Box::new(pmx::Pmx)]
}
