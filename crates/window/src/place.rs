//! A place of the game for a session: which one, and what of it plugins can ask for.

use glam::{Mat3, Vec2, Vec3};
use openwarband_assets::{Library, Object, ObjectKind};
use openwarband_mission::{Frame, Sort, Standing};
use openwarband_play::{MaterialId, ShapeId, World};
use openwarband_stage::{place::Placed, scene::Place, solid::Solid};
use std::path::PathBuf;

/// Which place, and where the files of the game are.
#[derive(Clone, Debug)]
pub struct Visit {
    pub game: PathBuf,
    pub module: String,
    pub place: Place,
}

/// What the file of a scene lists, in its order.
pub fn furniture(library: &Library, scene: &str) -> Vec<Standing> {
    let objects = library.scene_file(scene).map(|file| file.objects).unwrap_or_default();
    let standing = |object: Object| Standing {
        sort: match object.kind {
            ObjectKind::Prop => Sort::Prop,
            ObjectKind::Entry => Sort::Entry,
            ObjectKind::Item => Sort::Item,
            ObjectKind::Unused => Sort::Baggage,
            ObjectKind::Plant => Sort::Plant,
            ObjectKind::Passage => Sort::Passage,
        },
        name: object.name,
        at: Frame { at: object.position.into(), axes: Mat3::from_cols_array_2d(&object.axes) },
        scale: object.scale.into(),
        variations: [object.entry as i32, object.variation as i32],
    };
    objects.into_iter().map(standing).collect()
}

/// Puts what stops people into the world, and the points where they start. The answer is the shape that
/// it all is.
pub fn fill(world: &mut World, placed: &Placed, solid: &Solid) -> ShapeId {
    let ids: Vec<MaterialId> =
        solid.things.iter().map(|name| world.scene.material_id(name)).collect();
    let owners: Vec<MaterialId> = solid.owners.iter().map(|&owner| ids[owner as usize]).collect();
    let shape = world.scene.add_parted_shape(&solid.corners, &owners, &solid.parts);
    if let Some(heights) = &placed.heights {
        world.battle.bounds = [Vec2::ZERO, heights.size()];
    }
    for entry in &placed.entries {
        let Vec3 { x, y, .. } = entry.front;
        let place = (entry.position.as_dvec3(), f64::from((-x).atan2(y)));
        world.entries.entry(entry.number).or_insert(place);
    }
    if let Some((_, &(place, yaw))) = world.entries.first_key_value() {
        world.start_at(place, yaw);
    }
    shape
}
