//! A place of the game for a session: which one, and what of it plugins can ask for.

use anyhow::Result;
use glam::Vec3;
use std::{collections::BTreeMap, path::PathBuf};
use wse3_assets::Library;
use wse3_play::{MaterialId, World};
use wse3_stage::{place::Placed, scene::Place, solid::Solid};

/// Which place, and where the files of the game are.
#[derive(Clone, Debug)]
pub struct Visit {
    pub game: PathBuf,
    pub module: String,
    pub place: Place,
}

impl Visit {
    pub fn library(&self) -> Result<Library> {
        Ok(Library::open(&self.game, &self.module)?)
    }
}

/// Puts what stops people into the world, and the points where they start. The answer is what was
/// put there.
pub fn fill(
    world: &mut World,
    library: &Library,
    placed: &Placed,
    missing: &mut BTreeMap<String, u32>,
) -> Result<Solid> {
    let solid = Solid::new(library, placed, missing)?;
    let ids: Vec<MaterialId> =
        solid.things.iter().map(|name| world.scene.material_id(name)).collect();
    let owners: Vec<MaterialId> = solid.owners.iter().map(|&owner| ids[owner as usize]).collect();
    world.scene.add_mixed_shape(&solid.corners, &owners);
    for entry in &placed.entries {
        let Vec3 { x, y, .. } = entry.front;
        let place = (entry.position.as_dvec3(), f64::from((-x).atan2(y)));
        world.entries.entry(entry.number).or_insert(place);
    }
    if let Some((_, &(place, yaw))) = world.entries.first_key_value() {
        world.start_at(place, yaw);
    }
    Ok(solid)
}
