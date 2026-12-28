//! Grass and small plants that grow by themselves.
//!
//! Scene files hold every tree and bush. Kinds of plants that the table calls grass are in none of
//! them: the game sows them where the player is. Which kinds grow where follows the flags of the
//! table. How many there are, and how they stand together, follows pictures of the game.

use crate::{
    ground::{Heights, Surface, chance, waves},
    place::Static,
    resources::{Catalog, MeshContent, MeshSource},
};
use anyhow::Result;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use wse3_assets::{Climate, PlantKind, Scene};
use wse3_render::{Material, MaterialId};

/// Metres along the edge of a patch, whose tufts are one mesh.
const PATCH: f32 = 12.0;
/// Metres between places where a tuft may stand.
const STEP: f32 = 0.6;
/// Share of these places that a kind takes for each unit of its density, where it grows best.
const SHARE: f32 = 0.0004;
/// Metres within which plants stand together.
const STAND: f32 = 7.0;
/// Degrees beyond which nothing holds on.
const STEEPEST: f32 = 50.0;
/// The first that gives three scenes what grows there in pictures of the game.
const SEED: u32 = 0;

pub struct Grass {
    pub patches: Vec<Static>,
    pub tufts: u32,
}

/// A mesh of a kind, ready to be copied.
struct Tuft {
    parts: Vec<(MeshContent, MaterialId)>,
}

struct Sort<'a> {
    kind: &'a PlantKind,
    tufts: Vec<Tuft>,
    /// Sets the pattern apart from that of other kinds.
    seed: u32,
    /// Share of the ground without any of it.
    bare: f32,
}

/// Kinds that grow in a scene: those that the table guarantees, and in every other scene one more.
///
/// Pictures show one more kind in one of three scenes. Which scenes have one, and which it is, is a
/// guess that only fits those three.
fn chosen<'a>(plants: &'a [PlantKind], scene: &Scene) -> Vec<&'a PlantKind> {
    let (climate, forest) = scene.region().unwrap_or((Climate::Plain, false));
    let grows =
        |kind: &&PlantKind| kind.is_grass() && kind.grows_in(climate, forest) && kind.density() > 0;
    let (mut always, others): (Vec<_>, Vec<_>) =
        plants.iter().filter(grows).partition(|kind| kind.is_guaranteed());
    let code = scene
        .terrain
        .bytes()
        .fold(0i32, |hash, b| hash.wrapping_mul(31).wrapping_add(i32::from(b)));
    let pick = (chance(code, 0, SEED) * others.len() as f32 * 2.0) as usize;
    always.extend(others.get(pick));
    always
}

fn sorts<'a>(catalog: &mut Catalog<'a>, scene: &Scene) -> Result<Vec<Sort<'a>>> {
    let library = catalog.library;
    let mut sorts = vec![];
    for (seed, kind) in (100..).zip(chosen(&library.plants, scene)) {
        let mut tufts = vec![];
        for name in &kind.meshes {
            let Some(meshes) = catalog.found(library.meshes(name))? else { continue };
            let mut parts = vec![];
            for mesh in meshes {
                let source = MeshSource::Game {
                    mesh,
                    frame: None,
                    mirror: false,
                    even: true,
                    turned: false,
                };
                let material = catalog.material(mesh, &mesh.mesh.material, false)?;
                // The shadow of a blade of grass is thinner than what a shadow map can hold.
                let plain = catalog.materials[material.0 as usize];
                let known = catalog.materials.iter().position(|m| {
                    *m == Material {
                        receives_shadow: true,
                        casts_shadow: false,
                        two_sided: true,
                        ..plain
                    }
                });
                let material = match known {
                    Some(i) => MaterialId(i as u32),
                    None => catalog.add_material(Material {
                        receives_shadow: true,
                        casts_shadow: false,
                        two_sided: true,
                        ..plain
                    }),
                };
                parts.push((source.content()?, material));
            }
            tufts.push(Tuft { parts });
        }
        if !tufts.is_empty() {
            let bare = if kind.is_guaranteed() { 0.6 } else { 0.35 };
            sorts.push(Sort { kind, tufts, seed, bare });
        }
    }
    Ok(sorts)
}

/// Sows a scene. `amount` is 1 for as much as in the game.
pub fn grow(
    catalog: &mut Catalog,
    scene: &Scene,
    heights: &Heights,
    surface: &Surface,
    amount: f32,
) -> Result<Grass> {
    let kinds = &catalog.library.grounds;
    let sorts = sorts(catalog, scene)?;
    let mut grass = Grass { patches: vec![], tufts: 0 };
    let size = heights.size();
    let patches = (size / PATCH).ceil();
    let across = (PATCH / STEP) as i32;
    for patch_y in 0..patches.y as i32 {
        for patch_x in 0..patches.x as i32 {
            let mut drawn: Vec<(MaterialId, MeshContent)> = vec![];
            for i in 0..across * across {
                let (x, y) = (patch_x * across + i % across, patch_y * across + i / across);
                let shift = Vec2::new(chance(x, y, 11), chance(x, y, 12));
                let place = (Vec2::new(x as f32, y as f32) + shift) * STEP;
                if place.x >= size.x || place.y >= size.y {
                    continue;
                }
                let corner = (place / heights.cell).round();
                let green = surface.green(corner.x as usize, corner.y as usize, kinds);
                let mut pick = chance(x, y, 13);
                for sort in &sorts {
                    // Kinds stand together, and leave the ground to others in between.
                    let stand = waves(place, STAND, sort.seed);
                    let stand = ((stand - sort.bare) / 0.25).clamp(0.0, 1.0);
                    let ground = if sort.kind.needs_green_ground() {
                        ((green - 0.55) / 0.3).clamp(0.0, 1.0)
                    } else {
                        (green / 0.4).clamp(0.0, 1.0)
                    };
                    let share = SHARE * sort.kind.density() as f32 * amount;
                    pick -= share * stand * ground;
                    if pick < 0.0 {
                        let normal = heights.normal(place);
                        if normal.z < STEEPEST.to_radians().cos() {
                            break;
                        }
                        let foot = place.extend(heights.at(place));
                        tuft(&mut drawn, sort, foot, normal, [x, y]);
                        grass.tufts += 1;
                        break;
                    }
                }
            }
            for (material, content) in drawn {
                let mesh = catalog.made("grass", content);
                grass.patches.push(Static::plain(Affine3A::IDENTITY, vec![(mesh, material)]));
            }
        }
    }
    Ok(grass)
}

fn tuft(
    drawn: &mut Vec<(MaterialId, MeshContent)>,
    sort: &Sort,
    foot: Vec3,
    normal: Vec3,
    [x, y]: [i32; 2],
) {
    let which = (chance(x, y, 14) * sort.tufts.len() as f32) as usize;
    let turn = Quat::from_rotation_z(chance(x, y, 15) * std::f32::consts::TAU);
    let lean = if sort.kind.follows_ground() {
        Quat::from_rotation_arc(Vec3::Z, normal)
    } else {
        Quat::IDENTITY
    };
    let scale = 0.7 + 0.5 * chance(x, y, 16);
    let place = Mat3::from_quat(lean * turn) * scale;
    for (part, material) in &sort.tufts[which.min(sort.tufts.len() - 1)].parts {
        let index = drawn.iter().position(|(m, _)| m == material).unwrap_or_else(|| {
            drawn.push((*material, MeshContent::default()));
            drawn.len() - 1
        });
        let content = &mut drawn[index].1;
        let first = content.vertices.len() as u32;
        content.vertices.extend(part.vertices.iter().map(|vertex| {
            let position = place * Vec3::from(vertex.position) + foot;
            // As bright as the ground that it grows on.
            wse3_render::Vertex { position: position.into(), normal: normal.into(), ..*vertex }
        }));
        content.indices.extend(part.indices.iter().map(|i| i + first));
    }
}
