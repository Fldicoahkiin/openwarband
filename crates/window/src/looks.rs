//! What surfaces look like, for plugins that ask.

use crate::models::Library;
use glam::{Affine3A, DVec2, DVec3, Vec3A};
use openwarband_play::{Look, Looks, Model, World};
use openwarband_stage::seen_at;
use std::rc::Rc;

/// The looks of a place, and the files that plugins may have put up there.
#[derive(Debug)]
struct Seen {
    place: Rc<openwarband_stage::Looks>,
    library: Library,
}

/// Metres from a point within which a model counts.
const NEAR: f32 = 2.0;

impl Looks for Seen {
    fn look(
        &self,
        models: &mut dyn Iterator<Item = &Model>,
        point: DVec3,
        normal: DVec3,
    ) -> Option<Look> {
        let at = point.as_vec3();
        let near = models.filter_map(|model| {
            let loaded = self.library.known(&model.file)?;
            let [low, high] = loaded.reach;
            let there = Vec3A::from(model.place.inverse().transform_point3(at));
            let away = (there - there.clamp(low, high)).length();
            (away < NEAR).then_some((loaded, model.place))
        });
        let near: Vec<_> = near.collect();
        let models = near.iter().map(|(loaded, place)| (loaded.looks(), *place));
        let parts: Vec<_> =
            [(&*self.place, Affine3A::IDENTITY)].into_iter().chain(models).collect();
        let (part, look) = seen_at(&parts, at, normal.as_vec3())?;
        let material = parts[part].0.names().nth(look.material)?.to_owned();
        Some(Look { material, color: look.color })
    }

    fn soil(&self, place: DVec2) -> Option<&str> {
        self.place.names().nth(self.place.soil(place.as_vec2())?)
    }
}

/// Lets plugins of this world ask for them.
pub fn show(world: &mut World, place: &Rc<openwarband_stage::Looks>, library: &Library) {
    world.looks = Some(Box::new(Seen { place: place.clone(), library: library.clone() }));
}
