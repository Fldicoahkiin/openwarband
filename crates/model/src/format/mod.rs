//! The readers that come with the library.

mod fbx;
mod gltf;
mod pmx;
mod scene;
mod vmd;

use crate::Reader;

pub fn all() -> Vec<Box<dyn Reader>> {
    vec![Box::new(gltf::Gltf), Box::new(fbx::Fbx), Box::new(pmx::Pmx), Box::new(vmd::Vmd)]
}
