//! Trees on the map of a campaign. They grow on the triangles of `map.txt` that are a forest.
//!
//! `module.ini` says how many meshes there are of each kind, whose names end with a letter from `a` on. Each triangle
//! has one tree, however large it is, and the tree is as large as its mesh.

use crate::{
    ground::chance,
    map::standing,
    map_ground::{PIECE, Relief, Wood},
    resources::{Catalog, EVEN_LIGHT, MeshContent, MeshSource},
};
use anyhow::Result;
use glam::{Affine3A, Quat, Vec3};
use openwarband_render::{MaterialId, MeshId};
use std::collections::{BTreeMap, btree_map::Entry};

/// Kinds of trees, what the names of their meshes begin with, and the line of `module.ini` that counts them.
pub const WOODS: [(Wood, &str, &str); 4] = [
    (Wood::Usual, "map_tree_", "map_tree_types"),
    (Wood::Snow, "snow_tree_", "map_snow_tree_types"),
    (Wood::Steppe, "steppe_tree_", "map_steppe_tree_types"),
    (Wood::Desert, "desert_tree_", "map_desert_tree_types"),
];
/// All trees have it.
const MATERIAL: &str = "map_trees";
/// Grows where the files do not have the mesh of a tree.
const ANY: &str = "map_tree_a";
/// Trees on a map, and the corners and triangles of all of them.
const MOST_TREES: usize = 200_000;
const MOST_CORNERS: usize = 8_000_000;
const MOST_TRIANGLES: usize = 8_000_000;

#[derive(Clone, Copy, Debug)]
pub struct Growth {
    /// Trees on each triangle of forest.
    pub dense: f32,
    /// How large a tree is, compared with its mesh.
    pub size: f32,
    /// How many meshes there are of each of [`WOODS`].
    pub kinds: [usize; WOODS.len()],
}

/// Where a tree stands, which mesh of its kind it has, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tree {
    wood: usize,
    mesh: usize,
    place: Vec3,
    turn: f32,
}

/// Every tree of the map. They stand at the same places each time.
fn trees(relief: &Relief, growth: &Growth) -> Vec<Tree> {
    let mut out = vec![];
    for (face, number) in relief.faces.iter().zip(0i32..) {
        let wood = WOODS.iter().position(|(wood, ..)| face.wood == Some(*wood));
        let Some(wood) = wood else { continue };
        let [a, b, c] = relief.places(face);
        // Without a number for its kind, there is still the first one.
        let kinds = growth.kinds[wood].max(1);
        let count = growth.dense + chance(number, 0, 0);
        for tree in 1..=count.min(MOST_TREES as f32) as i32 {
            if out.len() == MOST_TREES {
                return out;
            }
            let dice = |seed| chance(number, tree, seed);
            // It stands near the middle of the triangle rather than at its corners.
            let shares = [1, 2, 5].map(|seed| dice(seed) + 0.2);
            let place =
                (a * shares[0] + b * shares[1] + c * shares[2]) / shares.iter().sum::<f32>();
            let mesh = (dice(3) * kinds as f32) as usize;
            out.push(Tree {
                wood,
                mesh: mesh.min(kinds - 1),
                place,
                turn: dice(4) * std::f32::consts::TAU,
            });
        }
    }
    out
}

/// The parts of each tree, by its kind and its mesh.
type Meshes = BTreeMap<(usize, usize), Vec<(MeshContent, MaterialId)>>;

/// How many of the trees have room together, from the first one on.
fn that_fit(trees: &[Tree], meshes: &Meshes) -> usize {
    let (mut corners, mut indices) = (0usize, 0usize);
    let fits = |tree: &&Tree| {
        for (mesh, _) in &meshes[&(tree.wood, tree.mesh)] {
            corners = corners.saturating_add(mesh.vertices.len());
            indices = indices.saturating_add(mesh.indices.len());
        }
        corners <= MOST_CORNERS && indices <= 3 * MOST_TRIANGLES
    };
    trees.iter().take_while(fits).count()
}

/// Puts the trees of each piece of the map together, so that they are few draws.
pub fn plant(
    catalog: &mut Catalog,
    relief: &Relief,
    growth: &Growth,
) -> Result<Vec<(MeshId, MaterialId)>> {
    let trees = trees(relief, growth);
    let mut meshes = Meshes::new();
    for tree in &trees {
        if let Entry::Vacant(entry) = meshes.entry((tree.wood, tree.mesh)) {
            let letter = u8::try_from(tree.mesh).ok().and_then(|n| b'a'.checked_add(n));
            let letter = char::from(letter.filter(u8::is_ascii_lowercase).unwrap_or(b'a'));
            let own = parts(catalog, &format!("{}{letter}", WOODS[tree.wood].1))?;
            entry.insert(if own.is_empty() { parts(catalog, ANY)? } else { own });
        }
    }
    let mut pieces: BTreeMap<([i32; 2], MaterialId), MeshContent> = BTreeMap::new();
    for tree in &trees[..that_fit(&trees, &meshes)] {
        let place = Affine3A::from_scale_rotation_translation(
            Vec3::splat(growth.size),
            Quat::from_rotation_z(tree.turn),
            tree.place,
        );
        let piece = [tree.place.x, tree.place.y].map(|v| (v / PIECE).floor() as i32);
        for (mesh, material) in &meshes[&(tree.wood, tree.mesh)] {
            let all = pieces.entry((piece, *material)).or_default();
            let first = all.vertices.len() as u32;
            all.indices.extend(mesh.indices.iter().map(|n| first + n));
            all.vertices.extend(mesh.vertices.iter().map(|vertex| {
                let turned = place.transform_vector3(vertex.normal.into()).normalize_or(Vec3::Z);
                let position = place.transform_point3(vertex.position.into()).into();
                openwarband_render::Vertex { position, normal: turned.into(), ..*vertex }
            }));
        }
    }
    let made = pieces
        .into_iter()
        .map(|((_, material), content)| (catalog.made("trees of the map", content), material));
    Ok(made.collect())
}

/// A mesh with the materials of its parts. None if the files do not have it.
fn parts(catalog: &mut Catalog, name: &str) -> Result<Vec<(MeshContent, MaterialId)>> {
    let meshes = catalog.found(catalog.library.meshes(name))?.unwrap_or_default();
    let mut out = vec![];
    for mesh in meshes {
        let common = catalog.library.any_material(MATERIAL).is_some();
        let name = if common { MATERIAL } else { &mesh.mesh.material };
        let material = catalog.library.material(mesh, name);
        let even = material.is_ok_and(|material| material.flags & EVEN_LIGHT != 0);
        let source = MeshSource::Game {
            mesh,
            frame: None,
            mirror: false,
            even,
            turned: false,
            shape: None,
            fresh: None,
        };
        let known = catalog.material(mesh, name, false)?;
        out.push((source.content()?, standing(catalog, known, true)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_ground::tests::{PLAIN, row};

    const FOREST: i64 = 11;
    const SNOW_FOREST: i64 = 12;

    #[test]
    fn trees_grow_in_forests_and_nowhere_else() {
        let relief = row(&[PLAIN, FOREST, SNOW_FOREST]);
        let growth = Growth { dense: 200.0, size: 1.0, kinds: [17, 3, 5, 4] };
        let trees = trees(&relief, &growth);
        let of = |wood: usize| trees.iter().filter(move |tree| tree.wood == wood);
        assert_eq!([of(0).count(), of(1).count(), trees.len()], [400, 400, 800]);
        assert!(of(0).all(|tree| (1.0..=2.0).contains(&tree.place.x)));
        assert!(of(1).all(|tree| (2.0..=3.0).contains(&tree.place.x)));
        let meshes: std::collections::BTreeSet<_> = of(0).map(|tree| tree.mesh).collect();
        assert_eq!(meshes, (0..17).collect());
        assert_eq!(super::trees(&relief, &growth), trees);
        let none = Growth { dense: 1.0, kinds: [0, 3, 5, 4], ..growth };
        let first = super::trees(&relief, &none).into_iter().filter(|tree| tree.wood == 0);
        assert_eq!(first.map(|tree| tree.mesh).collect::<Vec<_>>(), [0, 0]);
    }

    #[test]
    fn meshes_with_few_corners_and_many_triangles_leave_trees_out() {
        let tree = |mesh| Tree { wood: 0, mesh, place: Vec3::ZERO, turn: 0.0 };
        let mesh = |triangles: usize| {
            let content = MeshContent { indices: vec![0; 3 * triangles], ..MeshContent::default() };
            vec![(content, MaterialId(0))]
        };
        let meshes = Meshes::from([((0, 0), mesh(1)), ((0, 1), mesh(MOST_TRIANGLES / 2))]);
        // None grows behind the first one that has no room.
        assert_eq!(that_fit(&[tree(0), tree(1), tree(1), tree(0)], &meshes), 2);
    }
}
