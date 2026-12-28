//! Studiomdl Data, the text files of Valve's tools and of Warband's, after
//! <https://developer.valvesoftware.com/wiki/SMD>.

use super::text::{Guess, Words, extent, show};
use crate::{
    Certainty, Clip, Curve, CurveShape, Error, Image, ImageData, Influences, LossKind, Material,
    Mesh, Model, Node, Placement, Reader, Result, Skin, Source, Space, Surface, Texture,
    TextureRef, Track, Transform, Turn, Vector, clip::turn, names,
};
use glam::{Affine3A, Quat, Vec3};
use std::collections::HashMap;

pub struct Smd;

/// Files for Warband count in decimetres, and those for Valve's engine in inches.
const DECIMETRE: f32 = 0.1;
/// The format has no rate. This is what both games take.
const RATE: f32 = 30.0;

impl Reader for Smd {
    fn name(&self) -> &str {
        "SMD"
    }

    fn extensions(&self) -> &[&str] {
        &["smd"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        let mut words = Words::new("SMD", source.bytes);
        // Comments may come first.
        for _ in 0..64 {
            let first = words.here();
            let comment = first
                .is_none_or(|w| w.starts_with(b"//") || w.starts_with(b"#") || w.starts_with(b";"));
            if !comment {
                let version = first == Some(b"version") && words.here() == Some(b"1");
                return if version { Certainty::Yes } else { Certainty::No };
            }
            if !words.next_line() {
                break;
            }
        }
        Certainty::No
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut file = File {
            source,
            words: Words::new("SMD", source.bytes),
            bones: Vec::new(),
            slots: HashMap::new(),
            keys: Vec::new(),
            last: 0,
            corners: Vec::new(),
            model: Model::default(),
        };
        file.sections()?;
        file.finish()
    }
}

struct Bone {
    name: String,
    parent: i64,
}

/// A place in the space of the parent, as the file has it.
#[derive(Clone, Copy)]
struct Key {
    frame: u32,
    place: Vec3,
    turn: Quat,
}

struct Corner {
    row: [f32; 8],
    joints: Vec<(u16, f32)>,
}

struct File<'a> {
    source: &'a Source<'a>,
    words: Words<'a>,
    bones: Vec<Bone>,
    /// Numbers of the file are not always 0, 1, 2 and so on.
    slots: HashMap<i64, usize>,
    keys: Vec<Vec<Key>>,
    last: u32,
    /// Triangles of each material.
    corners: Vec<Vec<Corner>>,
    model: Model,
}

impl<'a> File<'a> {
    /// The first word of the next line that is not empty or a comment.
    fn line(&mut self) -> Option<&'a [u8]> {
        while self.words.next_line() {
            match self.words.here() {
                None => {}
                Some(w) if w.starts_with(b"//") || w.starts_with(b"#") || w.starts_with(b";") => {}
                word => return word,
            }
        }
        None
    }

    fn sections(&mut self) -> Result<()> {
        while let Some(word) = self.line() {
            match word {
                b"version" => {}
                b"nodes" => self.nodes()?,
                b"skeleton" => self.skeleton()?,
                b"triangles" => self.triangles()?,
                b"vertexanimation" => {
                    self.model.losses.add(
                        LossKind::Unread,
                        "shapes (`vertexanimation`)",
                        "The face does not move.",
                        "Export the model as GLB with its morphs.",
                    );
                    while self.line().is_some_and(|word| word != b"end") {}
                }
                other => {
                    return Err(self.words.damaged(format!("the unknown part `{}`", show(other))));
                }
            }
        }
        Ok(())
    }

    fn whole(&self, word: Option<&[u8]>) -> Result<i64> {
        let text = word.and_then(|word| std::str::from_utf8(word).ok());
        text.and_then(|text| text.parse().ok()).ok_or_else(|| {
            self.words.damaged(format!("`{}` is no number", show(word.unwrap_or_default())))
        })
    }

    fn nodes(&mut self) -> Result<()> {
        loop {
            let word = self.line().ok_or_else(|| self.words.damaged("`end` is missing"))?;
            if word == b"end" {
                return Ok(());
            }
            let number = self.whole(Some(word))?;
            // The name is in quotes and may have spaces.
            let rest = self.words.rest();
            let end = rest.iter().rposition(|b| b.is_ascii_whitespace() || *b == b'"');
            let (name, parent) = rest.split_at(end.map_or(0, |end| end + 1));
            let parent = self.whole(Some(parent))?;
            let mut name = String::from_utf8_lossy(name.trim_ascii()).into_owned();
            name = name.trim_matches('"').to_owned();
            names::shorten(&mut name);
            self.source.spend_on::<(Bone, Node, Track, Vec<Key>)>(1, 64, "bones")?;
            // Vertices name them with 16 bits.
            if self.bones.len() >= self.source.limits.nodes {
                return Err(Error::TooLarge(format!("{}: too many bones", self.source.name)));
            }
            if self.slots.insert(number, self.bones.len()).is_some() {
                return Err(self.words.damaged(format!("bone {number} comes twice")));
            }
            self.bones.push(Bone { name, parent });
            self.keys.push(Vec::new());
        }
    }

    fn slot(&self, number: i64) -> Result<usize> {
        let slot = self.slots.get(&number).copied();
        slot.ok_or_else(|| self.words.damaged(format!("bone {number} is not in the list of bones")))
    }

    fn numbers<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            let word = self.words.here();
            *value = self.words.parse(word)?;
        }
        Ok(out)
    }

    fn skeleton(&mut self) -> Result<()> {
        let mut frame = 0;
        loop {
            let word = self.line().ok_or_else(|| self.words.damaged("`end` is missing"))?;
            match word {
                b"end" => return Ok(()),
                b"time" => {
                    let word = self.words.here();
                    // Files may start before zero.
                    frame = u32::try_from(self.whole(word)?.max(0)).unwrap_or(u32::MAX);
                    self.last = self.last.max(frame);
                }
                word => {
                    let number = self.whole(Some(word))?;
                    let slot = self.slot(number)?;
                    let [x, y, z, a, b, c] = self.numbers()?;
                    self.source.spend_on::<[Key; 3]>(1, 0, "keys")?;
                    self.keys[slot].push(Key {
                        frame,
                        place: Vec3::new(x, y, z),
                        turn: turn([0, 1, 2], [a, b, c]),
                    });
                }
            }
        }
    }

    fn triangles(&mut self) -> Result<()> {
        let mut known: HashMap<&[u8], usize> = HashMap::new();
        loop {
            let word = self.line().ok_or_else(|| self.words.damaged("`end` is missing"))?;
            if word == b"end" {
                return Ok(());
            }
            // The name of a material may have spaces.
            let material = self.words.whole();
            let next = self.corners.len();
            let index = *known.entry(material).or_insert(next);
            if index == next {
                self.material(material)?;
            }
            for _ in 0..3 {
                let word = self.line();
                let bone = self.whole(word)?;
                let bone = self.slot(bone)?;
                let row = self.numbers()?;
                let joints = self.links(bone)?;
                self.source.spend_on::<[Corner; 3]>(
                    1,
                    joints.len() * 24,
                    "corners of triangles",
                )?;
                self.corners[index].push(Corner { row, joints });
            }
        }
    }

    /// The bones of a vertex. What their weights lack to one belongs to its first bone.
    fn links(&mut self, bone: usize) -> Result<Vec<(u16, f32)>> {
        let mut out = Vec::new();
        let mut left = 1.0;
        if let Some(word) = self.words.here() {
            for _ in 0..self.whole(Some(word))?.max(0) {
                let word = self.words.here();
                let link = self.whole(word)?;
                let link = self.slot(link)?;
                let word = self.words.here();
                let weight = self.words.parse(word)?;
                out.push((link as u16, weight));
                left -= weight;
            }
        }
        if out.is_empty() || left > 1e-3 {
            out.push((bone as u16, left));
        }
        Ok(out)
    }

    fn material(&mut self, name: &[u8]) -> Result<()> {
        self.source.spend_on::<(Material, Surface, Image, Texture, Vec<Corner>)>(
            1,
            512,
            "materials",
        )?;
        let mut name = String::from_utf8_lossy(name).into_owned();
        names::shorten(&mut name);
        // Older files name an image, and newer ones a material of the game.
        let mut texture = None;
        if name.contains('.') {
            let data = match self.source.beside(&name)? {
                Ok(bytes) => ImageData::Encoded(bytes),
                Err(why) => {
                    self.model.losses.add(
                        LossKind::Missing,
                        format_args!("the image `{name}` ({why})"),
                        "The surface has its plain colour.",
                        "Put the image next to the model.",
                    );
                    ImageData::Missing(name.clone())
                }
            };
            self.model.images.push(Image { name: name.clone(), data });
            self.model.textures.push(Texture {
                image: self.model.images.len() - 1,
                wrap: Default::default(),
                filter: Default::default(),
            });
            texture = Some(TextureRef::new(self.model.textures.len() - 1));
        }
        self.model.materials.push(Material { name, texture, ..Material::default() });
        self.corners.push(Vec::new());
        Ok(())
    }

    fn finish(mut self) -> Result<Model> {
        if self.bones.is_empty() {
            return Err(self.words.damaged("there are no bones"));
        }
        for (n, bone) in self.bones.iter().enumerate() {
            let parent = (bone.parent >= 0).then(|| self.slot(bone.parent)).transpose()?;
            let rest = self.keys[n].first().map_or(Transform::IDENTITY, |key| Transform {
                translation: key.place,
                rotation: key.turn,
                scale: Vec3::ONE,
            });
            self.model.nodes.push(Node {
                name: bone.name.clone(),
                parent,
                rest,
                ..Node::default()
            });
        }
        // Places at rest, in the space of the file.
        let mut places = vec![Affine3A::IDENTITY; self.bones.len()];
        let order = self.model.parents_first();
        for &n in &order {
            let node = &self.model.nodes[n];
            let above = node.parent.map_or(Affine3A::IDENTITY, |parent| places[parent]);
            places[n] = above * node.rest.affine();
        }
        let bones = order.iter().map(|n| {
            let node = &self.model.nodes[*n];
            (*n, node.parent, node.rest.translation.length())
        });
        let space = self.space(extent(bones, places.len()))?;
        for node in &mut self.model.nodes {
            node.rest.translation = space.point(node.rest.translation);
            node.rest.rotation = space.rotation(node.rest.rotation);
        }
        self.clip(&space);
        if !self.corners.is_empty() {
            self.mesh(&space);
            self.model.skins.push(Skin {
                joints: (0..places.len()).collect(),
                inverse_bind: places.iter().map(|place| space.affine(place.inverse())).collect(),
            });
            self.model.placements.push(Placement { mesh: 0, node: None, skin: Some(0) });
        }
        Ok(self.model)
    }

    fn space(&mut self, size: f32) -> Result<Space> {
        let guess = |front| Guess { front, up: (2, 1.0), units: &[DECIMETRE, 0.0254, 0.01, 1.0] };
        let space = guess((1, 1.0)).space(self.source, &mut self.model.losses, size)?;
        if space.scale == DECIMETRE {
            return Ok(space);
        }
        // Figures for Valve's engine face the other way.
        guess((1, -1.0)).space(self.source, &mut Default::default(), size)
    }

    fn clip(&mut self, space: &Space) {
        if self.last == 0 {
            return;
        }
        let name = self.source.name;
        let mut clip = Clip {
            name: name.rsplit_once('.').map_or(name, |(stem, _)| stem).into(),
            end: self.last as f32 / RATE,
            rate: Some(RATE),
            ..Clip::default()
        };
        for (node, keys) in self.keys.iter_mut().enumerate() {
            keys.sort_by_key(|key| key.frame);
            if keys.is_empty() {
                continue;
            }
            let times: Vec<f32> = keys.iter().map(|key| key.frame as f32 / RATE).collect();
            clip.tracks.push(Track {
                node,
                translation: Some(Vector::Whole(Curve {
                    times: times.clone(),
                    values: keys.iter().map(|key| space.point(key.place)).collect(),
                    shape: CurveShape::Linear,
                })),
                rotation: Some(Turn::Whole(Curve {
                    times,
                    values: keys.iter().map(|key| space.rotation(key.turn)).collect(),
                    shape: CurveShape::Linear,
                })),
                scale: None,
            });
        }
        self.model.clips.push(clip);
        self.model.losses.add(
            LossKind::Changed,
            "a motion without a rate",
            "It plays 30 frames a second.",
            "Set the speed in the animation file.",
        );
    }

    fn mesh(&mut self, space: &Space) {
        let mut mesh =
            Mesh { uvs: vec![Vec::new()], influences: Influences::new(0), ..Mesh::default() };
        // The numbers of a corner, and its joints with their weights.
        type Row = ([u32; 8], Vec<(u16, u32)>);
        let mut known: HashMap<Row, u32> = HashMap::new();
        let mut turned = 0;
        for (material, corners) in std::mem::take(&mut self.corners).into_iter().enumerate() {
            let (first, count) = (mesh.indices.len() as u32, corners.len() as u32);
            mesh.surfaces.push(Surface { first, count, material: Some(material) });
            for corner in corners {
                let joints = corner.joints.iter().map(|(joint, w)| (*joint, w.to_bits())).collect();
                let next = mesh.positions.len() as u32;
                let vertex = *known.entry((corner.row.map(f32::to_bits), joints)).or_insert(next);
                mesh.indices.push(vertex);
                if vertex == next {
                    let [x, y, z, i, j, k, u, v] = corner.row;
                    mesh.positions.push([x, y, z]);
                    mesh.normals.push(Vec3::new(i, j, k).normalize_or(Vec3::Z).into());
                    // The file counts from the lower edge of the image.
                    mesh.uvs[0].push([u, 1.0 - v]);
                    mesh.influences.push(corner.joints);
                }
            }
        }
        let point = |i: u32| Vec3::from(mesh.positions[i as usize]);
        for t in mesh.indices.as_chunks::<3>().0 {
            let flat = (point(t[1]) - point(t[0])).cross(point(t[2]) - point(t[0]));
            let normal: Vec3 = t.iter().map(|i| Vec3::from(mesh.normals[*i as usize])).sum();
            turned += usize::from(flat.dot(normal) < 0.0);
        }
        if turned * 2 > mesh.indices.len() / 3 {
            mesh.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|triangle| triangle.swap(1, 2));
            self.model.losses.add(
                LossKind::Repaired,
                "triangles that face against their normals",
                "They are turned round.",
                "Flip the faces before the export.",
            );
        }
        mesh.convert(space);
        self.model.meshes.push(mesh);
    }
}
