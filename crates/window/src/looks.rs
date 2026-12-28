//! What surfaces look like, for plugins that ask.

use glam::{DVec2, DVec3};
use std::rc::Rc;
use wse3_play::{Look, Looks, MaterialId, World};

/// The looks of a scene, with the numbers that its names have in a world.
#[derive(Debug)]
struct Seen {
    looks: Rc<wse3_stage::Looks>,
    ids: Vec<MaterialId>,
}

impl Looks for Seen {
    fn look(&self, point: DVec3, normal: DVec3) -> Option<Look> {
        let look = self.looks.at(point.as_vec3(), normal.as_vec3())?;
        Some(Look { material: self.ids[look.material], color: look.color })
    }

    fn soil(&self, place: DVec2) -> Option<MaterialId> {
        self.looks.soil(place.as_vec2()).map(|soil| self.ids[soil])
    }
}

/// Lets plugins of this world ask for them.
pub fn show(world: &mut World, looks: &Rc<wse3_stage::Looks>) {
    let ids = looks.names().map(|name| world.scene.material_id(name)).collect();
    world.looks = Some(Box::new(Seen { looks: looks.clone(), ids }));
}
