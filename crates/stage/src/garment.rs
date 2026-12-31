//! Lets a new model bend with a body as the original does.
//!
//! Nobody has to tie a remade coat to bones. Each of its points takes over what the nearest point of the original does:
//! the bones that it follows, and the way that it goes for another body or a closed hand.

use crate::{
    looks::{Tree, nearest},
    resources::MeshContent,
};
use anyhow::Result;
use glam::Vec3;
use openwarband_assets::Located;
use openwarband_render::Vertex;
use std::{collections::BTreeMap, sync::OnceLock};

/// How much further away a point counts that faces the other way, in metres. The inside of a sleeve lies close to its
/// outside, and to the chest.
const ASIDE: f32 = 0.04;
/// Where the search for the nearest point begins, in metres. It doubles until something is found.
const REACH: f32 = 0.02;
const FARTHEST: f32 = 100.0;

/// The corners of the original around the point that is nearest to one of a new model, and their shares of it.
type Tie = ([usize; 3], [f32; 3]);

/// The original, and how it lies in the frame that is wanted.
#[derive(Debug)]
pub struct Garment {
    shape: MeshContent,
    posed: Option<Vec<Vertex>>,
    tree: OnceLock<Tree>,
}

impl Garment {
    /// `frame` is one of the vertex animation, such as that for women.
    pub fn new(parts: &[Located], frame: Option<i32>) -> Result<Self> {
        let shape = read(parts, None)?;
        let posed = frame.map(|frame| read(parts, Some(frame))).transpose()?;
        let posed = posed.map(|posed| posed.vertices);
        // Both are the same corners at different times.
        let posed = posed.filter(|posed| posed.len() == shape.vertices.len());
        Ok(Self { shape, posed, tree: OnceLock::new() })
    }

    fn nearest(&self, vertex: &Vertex) -> Option<Tie> {
        let tree = self.tree.get_or_init(|| Tree::new(&self.shape));
        let (place, normal) = (Vec3::from(vertex.position), Vec3::from(vertex.normal));
        let mut reach = REACH;
        while reach < FARTHEST {
            let mut best: Option<(f32, Tie)> = None;
            tree.near(place - reach, place + reach, |t| {
                let at = t as usize * 3;
                let corners = [0, 1, 2].map(|n| self.shape.indices[at + n] as usize);
                let of = corners.map(|corner| &self.shape.vertices[corner]);
                let places = of.map(|corner| Vec3::from(corner.position));
                let shares = nearest(places, place);
                let mix = |values: [Vec3; 3]| -> Vec3 {
                    values.into_iter().zip(shares).map(|(value, share)| value * share).sum()
                };
                let facing = mix(of.map(|corner| Vec3::from(corner.normal))).normalize_or_zero();
                let far = mix(places).distance(place) + ASIDE * (1.0 - facing.dot(normal)) * 0.5;
                if best.is_none_or(|(known, ..)| far < known) {
                    best = Some((far, (corners, shares)));
                }
            });
            // Something that is a little farther than this may still be out of sight.
            if let Some((_, tie)) = best.filter(|(far, _)| *far <= reach) {
                return Some(tie);
            }
            reach *= 2.0;
        }
        None
    }

    /// Brings a new model into the frame, and ties it to the bones.
    pub fn fit(&self, content: &mut MeshContent) {
        for vertex in &mut content.vertices {
            let Some(tie) = self.nearest(vertex) else { continue };
            self.bind(vertex, &tie);
            if let Some(posed) = &self.posed {
                self.pull(vertex, &tie, posed);
            }
        }
    }

    /// A new model at each of these frames.
    pub fn poses(
        parts: &[Located],
        content: &MeshContent,
        frames: &[i32],
    ) -> Result<Vec<Vec<Vertex>>> {
        let own = Self::new(parts, None)?;
        let ties: Vec<Option<Tie>> =
            content.vertices.iter().map(|own_one| own.nearest(own_one)).collect();
        let pose = |frame: &i32| -> Result<Vec<Vertex>> {
            let posed = read(parts, Some(*frame))?.vertices;
            let mut vertices = content.vertices.clone();
            if posed.len() == own.shape.vertices.len() {
                for (vertex, tie) in vertices.iter_mut().zip(&ties) {
                    tie.iter().for_each(|tie| own.pull(vertex, tie, &posed));
                }
            }
            Ok(vertices)
        };
        frames.iter().map(pose).collect()
    }

    fn bind(&self, vertex: &mut Vertex, (corners, shares): &Tie) {
        let mut pull: BTreeMap<u16, f32> = BTreeMap::new();
        for (corner, share) in corners.iter().zip(shares) {
            let Vertex { joints, weights, .. } = &self.shape.vertices[*corner];
            for (joint, weight) in joints.iter().zip(weights) {
                *pull.entry(*joint).or_default() += weight * share;
            }
        }
        let mut pull: Vec<_> = pull.into_iter().filter(|(_, weight)| *weight > 0.0).collect();
        pull.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        pull.truncate(4);
        let sum: f32 = pull.iter().map(|(_, weight)| weight).sum();
        (vertex.joints, vertex.weights) = ([0; 4], [0.0; 4]);
        for (n, (joint, weight)) in pull.into_iter().enumerate() {
            (vertex.joints[n], vertex.weights[n]) = (joint, weight / sum);
        }
    }

    /// Moves a point as far as the original moves there.
    fn pull(&self, vertex: &mut Vertex, (corners, shares): &Tie, posed: &[Vertex]) {
        let moved = |of: fn(&Vertex) -> [f32; 3]| -> Vec3 {
            let each = corners.iter().zip(shares).map(|(corner, share)| {
                let [now, before] = [&posed[*corner], &self.shape.vertices[*corner]];
                (Vec3::from(of(now)) - Vec3::from(of(before))) * share
            });
            each.sum()
        };
        let place = Vec3::from(vertex.position) + moved(|corner| corner.position);
        let normal = Vec3::from(vertex.normal) + moved(|corner| corner.normal);
        vertex.position = place.into();
        vertex.normal = normal.normalize_or(Vec3::from(vertex.normal)).into();
    }
}

/// All parts of a mesh of the game as one.
fn read(parts: &[Located], frame: Option<i32>) -> Result<MeshContent> {
    let mut all = MeshContent::default();
    for part in parts {
        let content = MeshContent::of_game(*part, frame)?;
        let first = all.vertices.len() as u32;
        all.vertices.extend(content.vertices);
        all.indices.extend(content.indices.iter().map(|index| index + first));
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::vertex;

    /// A square around a place that faces along Z, whose corners follow this bone.
    fn square(x: f32, z: f32, up: f32, bone: u16) -> Vec<Vertex> {
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let corner = |[a, b]: [f32; 2]| Vertex {
            joints: [bone, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            ..vertex(Vec3::new(x + a, b, z), Vec3::Z * up, [0.0; 2])
        };
        corners.map(corner).to_vec()
    }

    fn garment(posed: impl Fn(&mut Vertex)) -> Garment {
        // One in front of the other, and a third one beside them.
        let vertices =
            [square(0.0, 0.0, 1.0, 3), square(0.0, -0.01, -1.0, 4), square(1.0, 0.0, 1.0, 5)]
                .concat();
        let indices = (0..3).flat_map(|n| [0, 1, 2, 0, 2, 3].map(|i| n * 4 + i)).collect();
        let mut moved = vertices.clone();
        moved.iter_mut().for_each(posed);
        Garment {
            shape: MeshContent { vertices, indices },
            posed: Some(moved),
            tree: OnceLock::new(),
        }
    }

    #[test]
    fn a_point_follows_the_bones_of_the_nearest_one_that_faces_its_way() {
        let new = [(0.2, 1.0), (0.2, -1.0), (0.9, 1.0), (0.5, 1.0)];
        let new = new.map(|(x, up)| vertex(Vec3::new(x, 0.1, 0.004), Vec3::Z * up, [0.0; 2]));
        let mut content = MeshContent { vertices: new.to_vec(), indices: vec![] };
        garment(|_| ()).fit(&mut content);
        let bones: Vec<_> = content.vertices.iter().map(|v| v.joints[0]).collect();
        assert_eq!(bones[..3], [3, 4, 5]);
        assert!(
            content.vertices.iter().all(|v| (v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-5)
        );
    }

    #[test]
    fn a_point_goes_where_the_original_goes_for_another_body() {
        let wider = |vertex: &mut Vertex| vertex.position[2] += 0.1 + vertex.position[0] * 0.2;
        let place = Vec3::new(0.25, 0.0, 0.02);
        let mut content =
            MeshContent { vertices: vec![vertex(place, Vec3::Z, [0.0; 2])], indices: vec![] };
        garment(wider).fit(&mut content);
        let moved = Vec3::from(content.vertices[0].position);
        assert!(moved.distance(place + Vec3::Z * 0.15) < 1e-5, "{moved}");
    }

    /// The share of the weights of a corner that is on other bones than those of another one.
    fn elsewhere(made: &Vertex, wanted: &Vertex) -> f32 {
        let pull = |vertex: &Vertex, bone: u16| -> f32 {
            let each = vertex.joints.iter().zip(vertex.weights);
            each.filter(|(own, _)| **own == bone).map(|(_, weight)| weight).sum()
        };
        let bones: std::collections::BTreeSet<u16> = wanted.joints.into_iter().collect();
        let same = bones.iter().map(|bone| pull(made, *bone).min(pull(wanted, *bone)));
        wanted.weights.iter().sum::<f32>() - same.sum::<f32>()
    }

    /// How far each corner is from a surface.
    fn above(surface: &[Vertex], indices: &[u32], corners: &[Vertex]) -> Vec<f32> {
        let shape = MeshContent { vertices: surface.to_vec(), indices: indices.to_vec() };
        let surface = Garment { shape, posed: None, tree: OnceLock::new() };
        let far = |corner: &Vertex| {
            let (corners, shares) = surface.nearest(corner).unwrap();
            let places = corners.map(|corner| Vec3::from(surface.shape.vertices[corner].position));
            let nearest: Vec3 =
                places.into_iter().zip(shares).map(|(own, share)| own * share).sum();
            nearest.distance(corner.position.into())
        };
        corners.iter().map(far).collect()
    }

    /// Everything of the game that bends is put on in place of itself, and its first coarse level in place of the
    /// finest. Somebody else has tied that one to bones. For women it has to lie as close to the finest one as it
    /// does for men.
    #[test]
    #[ignore = "needs OPENWARBAND_GAME"]
    fn what_the_game_has_takes_the_place_of_itself() {
        let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
        let library = openwarband_assets::Library::open(game.as_ref(), "Native").unwrap();
        let names: std::collections::BTreeSet<&str> =
            library.items.iter().map(|item| item.mesh.as_str()).collect();
        for (what, level) in [("itself", ""), ("coarser", ".lod1")] {
            let (mut count, mut points, mut astray, mut tied) = (0, 0, 0, 0);
            for name in &names {
                let Ok(finest) = library.meshes(name) else { continue };
                let Ok(parts) = library.meshes(&format!("{name}{level}")) else { continue };
                if !finest.iter().any(|part| part.mesh.skinned) {
                    continue;
                }
                let frame = finest.iter().all(|own| own.mesh.frames.contains(&10)).then_some(10);
                let garment = Garment::new(&finest, frame).unwrap();
                let before = read(&parts, None).unwrap();
                let mut after = before.clone();
                for vertex in &mut after.vertices {
                    (vertex.joints, vertex.weights) = ([0; 4], [0.0; 4]);
                }
                garment.fit(&mut after);
                let Garment { shape, posed, .. } = &garment;
                let old = above(&shape.vertices, &shape.indices, &before.vertices);
                let posed = posed.as_ref().unwrap_or(&shape.vertices);
                let new = above(posed, &shape.indices, &after.vertices);
                count += 1;
                points += old.len();
                astray +=
                    old.iter().zip(&new).filter(|(old, new)| (*old - *new).abs() > 0.01).count();
                let each = after.vertices.iter().zip(&before.vertices);
                tied += each.filter(|(made, wanted)| elsewhere(made, wanted) > 0.25).count();
            }
            let [astray, tied] = [astray, tied].map(|own| own as f64 / points as f64);
            println!(
                "{what}: {count} meshes, {points} points, astray {astray:.4}, other bones {tied:.4}"
            );
            assert!(count > 100 && astray < 0.02 && tied < 0.06, "{what}");
        }
    }
}
