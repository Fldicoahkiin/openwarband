//! The readers that come with the library.

mod gltf;
mod pmx;
mod vmd;

use crate::Reader;

pub fn all() -> Vec<Box<dyn Reader>> {
    vec![Box::new(gltf::Gltf), Box::new(pmx::Pmx), Box::new(vmd::Vmd)]
}
