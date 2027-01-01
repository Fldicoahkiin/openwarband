//! A place of the game that is played: which one, what stops people there, and where they come in.

use anyhow::Result;
use glam::{Mat3, Vec2, Vec3};
use openwarband_assets::{Library, Object, ObjectKind};
use openwarband_mission::{Frame, Paths, Sort, Standing};
use openwarband_play::{MaterialId, ShapeId, World};
use openwarband_stage::{
    place::Placed,
    scene::Place,
    solid::{Solid, bodies},
};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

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
    for unseen in &solid.unseen {
        world.scene.make_clear(ids[*unseen as usize]);
    }
    let owners: Vec<MaterialId> = solid.owners.iter().map(|&owner| ids[owner as usize]).collect();
    let shape = world.scene.add_parted_shape(&solid.corners, &owners, &solid.parts);
    // Ground that is generated has limits of its own.
    let limits = placed.site.limits.map(Vec2::from);
    world.battle.bounds = placed.heights.as_ref().map_or(limits, |heights| heights.limits);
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

/// The corners of what stops people at each prop of a module, by the number of the prop.
pub type Bodies = Arc<Vec<Vec<Vec3>>>;

/// Puts everything into the world that a mission needs to know of a place, instead of the one before. `last` is the
/// shape of that one, and `known` are the bodies of the module once it has been asked for them.
pub fn put_up(
    world: &mut World,
    library: &Library,
    placed: &Placed,
    last: Option<ShapeId>,
    known: &mut Option<Bodies>,
) -> Result<(ShapeId, Solid)> {
    let solid = Solid::new(library, placed, &mut BTreeMap::new())?;
    if let Some(last) = last {
        world.scene.remove_shape(last);
    }
    world.entries.clear();
    let shape = fill(world, placed, &solid);
    let things = furniture(library, &placed.report.scene);
    let bodies = known.get_or_insert_with(|| Arc::new(bodies(library))).clone();
    world.furnish(shape, things, bodies);
    // Without it, everybody goes straight for the others.
    let scene = &placed.report.scene;
    let mesh = library.walkable(scene).map_err(|error| error.to_string());
    let paths = mesh.and_then(|mesh| {
        Paths::new(&mesh.corners, &mesh.faces).map_err(|why| format!("{scene}: {why}"))
    });
    world.battle.paths = Arc::new(paths.unwrap_or_else(|why| {
        println!("{why}");
        Paths::default()
    }));
    Ok((shape, solid))
}
