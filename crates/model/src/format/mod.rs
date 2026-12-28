//! The readers that come with the library.

mod bvh;
mod fbx;
mod gltf;
mod obj;
mod pmx;
mod scene;
mod smd;
mod text;
mod vmd;

use crate::Reader;

pub fn all() -> Vec<Box<dyn Reader>> {
    vec![
        Box::new(gltf::Gltf),
        Box::new(fbx::Fbx),
        Box::new(pmx::Pmx),
        Box::new(vmd::Vmd),
        Box::new(bvh::Bvh),
        Box::new(smd::Smd),
        Box::new(obj::Obj),
    ]
}
