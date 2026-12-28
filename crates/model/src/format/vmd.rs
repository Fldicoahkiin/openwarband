//! VMD, the motions of MikuMikuDance. The layout is known from public descriptions such as
//! <https://mikumikudance.fandom.com/wiki/VMD_file_format>.

use crate::{
    CameraMotion, Certainty, Clip, Curve, CurveShape, Ease, LightMotion, LossKind, Model, Morph,
    MorphEffect, Node, Panel, Reader, Result, Source, Space, Switch, Track, Turn, Vector,
    WeightTrack, bytes::Bytes, clip::turn, model::linear, names,
};
use glam::{Quat, Vec3};
use std::collections::HashMap;

const SPACE: Space = Space::MMD;
/// Frames per second.
const RATE: f32 = 30.0;

pub struct Vmd;

impl Reader for Vmd {
    fn name(&self) -> &str {
        "VMD"
    }

    fn extensions(&self) -> &[&str] {
        &["vmd"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        let header = source.bytes.starts_with(b"Vocaloid Motion Data");
        if header { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut file = File {
            bytes: Bytes::new("VMD", source),
            model: Model::default(),
            nodes: HashMap::new(),
            clip: Clip {
                name: source.name.rsplit_once('.').map_or(source.name, |(stem, _)| stem).to_owned(),
                rate: Some(RATE),
                relative: true,
                ..Clip::default()
            },
            last: 0,
        };
        let old = source.bytes.starts_with(b"Vocaloid Motion Data file");
        file.bytes.take(30)?;
        file.model.name = names::decode(file.bytes.take(if old { 10 } else { 20 })?).0;
        file.bones(source.limits.nodes)?;
        file.morphs()?;
        // Older files end after any of the parts.
        if file.bytes.left() > 0 {
            file.camera()?;
        }
        if file.bytes.left() > 0 {
            file.light()?;
        }
        if file.bytes.left() > 0 {
            file.shadow()?;
        }
        if file.bytes.left() > 0 {
            file.switches()?;
        }
        file.clip.end = file.last as f32 / RATE;
        file.model.clips.push(file.clip);
        Ok(file.model)
    }
}

struct File<'a> {
    bytes: Bytes<'a>,
    model: Model,
    /// The nodes that there are, by name.
    nodes: HashMap<String, usize>,
    clip: Clip,
    last: u32,
}

/// What one key becomes if every key has a name of its own: the key while it is read and sorted, a
/// curve for each axis and the rotation, and what the curves belong to.
type BoneParts<'a> =
    ([(u32, BoneKey<'a>); 2], [(f32, f32, Ease); 4], Quat, Node, Track, Named<'a, ()>);
type MorphParts<'a> = ([(u32, f32); 4], Morph, WeightTrack, Named<'a, ()>);
type SwitchParts<'a> = ([(u32, bool); 4], Node, Switch, Named<'a, ()>);
/// Cuts double the keys of nine curves.
type CameraParts = ([f32; 40], [(f32, f32, Ease); 18]);

/// Keys of one name, with the frame of each.
struct Named<'a, T> {
    name: &'a [u8],
    keys: Vec<(u32, T)>,
}

/// Puts keys in order. Of several in one frame, the last one in the file counts.
fn sorted<T: Copy>(mut keys: Vec<(u32, T)>) -> Vec<(u32, T)> {
    keys.sort_by_key(|(frame, _)| *frame);
    keys.reverse();
    keys.dedup_by_key(|(frame, _)| *frame);
    keys.reverse();
    keys
}

fn grouped<'a, T>(
    list: &mut Vec<Named<'a, T>>,
    index: &mut HashMap<&'a [u8], usize>,
    field: &'a [u8],
    key: (u32, T),
) {
    let name = field.split(|b| *b == 0).next().unwrap_or_default();
    let at = *index.entry(name).or_insert_with(|| {
        list.push(Named { name, keys: Vec::new() });
        list.len() - 1
    });
    list[at].keys.push(key);
}

fn times<T>(keys: &[(u32, T)]) -> Vec<f32> {
    keys.iter().map(|(frame, _)| *frame as f32 / RATE).collect()
}

fn eased(eases: Vec<Ease>) -> CurveShape<f32> {
    if eases.iter().all(Ease::is_linear) { CurveShape::Linear } else { CurveShape::Ease(eases) }
}

/// Curves for the engine's axes from vectors on the file's, where each axis has its own pace.
fn axes(times: &[f32], values: &[Vec3], ease: impl Fn(usize, usize) -> Ease) -> [Curve<f32>; 3] {
    let mut out: [Curve<f32>; 3] = Default::default();
    for file in 0..3 {
        let (engine, sign) = SPACE.axis(file);
        out[engine] = Curve {
            times: times.to_vec(),
            values: values.iter().map(|v| v[file] * sign * SPACE.scale).collect(),
            shape: eased((0..times.len()).map(|n| ease(n, file)).collect()),
        };
    }
    out
}

fn ease(x1: u8, y1: u8, x2: u8, y2: u8) -> Ease {
    let share = |v: u8| f32::from(v.min(127)) / 127.0;
    Ease { first: [share(x1), share(y1)], second: [share(x2), share(y2)] }
}

/// The pace of X, Y, Z and the rotation towards a key. The first row of the table is written over in
/// two places by a switch for physics, but the second row repeats it one step further on.
fn paces(table: &[u8]) -> [Ease; 4] {
    let repeated = table[16..32].iter().any(|b| *b != 0);
    [0, 1, 2, 3].map(|n| {
        let first = if repeated && n >= 2 { table[15 + n] } else { table[n] };
        ease(first, table[n + 4], table[n + 8], table[n + 12])
    })
}

#[derive(Clone, Copy)]
struct BoneKey<'a> {
    translation: Vec3,
    rotation: Quat,
    table: &'a [u8],
}

impl File<'_> {
    fn frame(&mut self) -> Result<u32> {
        let frame = self.bytes.u32()?;
        self.last = self.last.max(frame);
        Ok(frame)
    }

    fn bones(&mut self, most: usize) -> Result<()> {
        let (mut list, mut index) = (Vec::new(), HashMap::new());
        let mut switched = false;
        for _ in 0..self.bytes.count::<BoneParts>(111, "keys of bones")? {
            let name = self.bytes.take(15)?;
            let frame = self.frame()?;
            let translation = self.bytes.vec3()?;
            let rotation = self.bytes.quat()?;
            let table = self.bytes.take(64)?;
            switched |= table[2..4] == [99, 15];
            grouped(&mut list, &mut index, name, (frame, BoneKey { translation, rotation, table }));
            if list.len() > most {
                return Err(self.bytes.damaged(format!("motion for more than {most} bones")));
            }
        }
        for Named { name, keys } in list {
            let node = self.node(name);
            let keys = sorted(keys);
            let times = times(&keys);
            let paces: Vec<[Ease; 4]> = keys.iter().map(|(_, key)| paces(key.table)).collect();
            let places: Vec<Vec3> = keys.iter().map(|(_, key)| key.translation).collect();
            // Most bones only turn.
            let moves = places.iter().any(|place| *place != Vec3::ZERO);
            self.clip.tracks.push(Track {
                node,
                translation: moves
                    .then(|| Vector::Axes(axes(&times, &places, |n, axis| paces[n][axis]))),
                rotation: Some(Turn::Whole(Curve {
                    values: keys.iter().map(|(_, key)| SPACE.rotation(key.rotation)).collect(),
                    shape: match eased(paces.iter().map(|pace| pace[3]).collect()) {
                        CurveShape::Ease(eases) => CurveShape::Ease(eases),
                        _ => CurveShape::Linear,
                    },
                    times,
                })),
                scale: None,
            });
        }
        if switched {
            self.model.losses.add(
                LossKind::Unread,
                "keys that switch the physics of a bone off",
                "Its body moves by physics all the time.",
                "Switch the physics in the animation file.",
            );
        }
        Ok(())
    }

    /// The node with a name, made if it is new.
    fn node(&mut self, name: &[u8]) -> usize {
        let (name, other_name) = names::decode(name);
        *self.nodes.entry(name).or_insert_with_key(|name| {
            self.model.nodes.push(Node { name: name.clone(), other_name, ..Node::default() });
            self.model.nodes.len() - 1
        })
    }

    fn morphs(&mut self) -> Result<()> {
        let (mut list, mut index) = (Vec::new(), HashMap::new());
        for _ in 0..self.bytes.count::<MorphParts>(23, "keys of morphs")? {
            let name = self.bytes.take(15)?;
            let frame = self.frame()?;
            let weight = self.bytes.f32()?;
            grouped(&mut list, &mut index, name, (frame, weight));
        }
        for Named { name, keys } in list {
            let (name, other_name) = names::decode(name);
            let keys = sorted(keys);
            self.clip.weights.push(WeightTrack {
                morph: self.model.morphs.len(),
                curve: Curve {
                    times: times(&keys),
                    values: keys.iter().map(|(_, weight)| *weight).collect(),
                    shape: CurveShape::Linear,
                },
            });
            self.model.morphs.push(Morph {
                name,
                other_name,
                panel: Panel::Other,
                rest: 0.0,
                effect: MorphEffect::Shapes(Vec::new()),
            });
        }
        Ok(())
    }

    fn camera(&mut self) -> Result<()> {
        #[derive(Clone, Copy)]
        struct Key<'a> {
            distance: f32,
            target: Vec3,
            angles: Vec3,
            table: &'a [u8],
            view: f32,
            perspective: bool,
        }
        let mut keys = Vec::new();
        for _ in 0..self.bytes.count::<CameraParts>(61, "keys of the camera")? {
            let frame = self.frame()?;
            let distance = self.bytes.f32()?;
            let target = self.bytes.vec3()?;
            let angles = self.bytes.vec3()?;
            let table = self.bytes.take(24)?;
            let view = (self.bytes.u32()? as f32).to_radians();
            let perspective = self.bytes.u8()? == 0;
            keys.push((frame, Key { distance, target, angles, table, view, perspective }));
        }
        if keys.is_empty() {
            return Ok(());
        }
        let keys = sorted(keys);
        let times = times(&keys);
        // X, Y, Z, rotation, distance and view, each with x1, x2, y1 and y2.
        let pace = |n: usize, part: usize| {
            // Between two frames that follow each other the camera jumps: that is a cut.
            let t = &keys[n].1.table[part * 4..];
            ease(t[0], t[2], t[1], t[3])
        };
        let cut = |n: usize| keys.get(n + 1).is_some_and(|next| next.0 == keys[n].0 + 1);
        let cuts = (0..keys.len()).any(cut);
        let curve = |part: usize, value: &dyn Fn(&Key) -> f32| {
            let values: Vec<f32> = keys.iter().map(|(_, key)| value(key)).collect();
            let mut curve = Curve {
                times: times.clone(),
                values,
                shape: eased((0..keys.len()).map(|n| pace(n, part)).collect()),
            };
            if cuts {
                hold(&mut curve, cut);
            }
            curve
        };
        let mut target: [Curve<f32>; 3] = Default::default();
        let mut turns: [Curve<f32>; 3] = Default::default();
        for file in 0..3 {
            let (engine, sign) = SPACE.axis(file);
            target[engine] = curve(file, &|key| key.target[file] * sign * SPACE.scale);
            let (engine, sign) = SPACE.turning_axis(file);
            // MMD counts the camera's angles the other way round.
            turns[engine] = curve(3, &|key| -key.angles[file] * sign);
        }
        let steps = |value: &dyn Fn(&Key) -> bool| Curve {
            times: times.clone(),
            values: keys.iter().map(|(_, key)| value(key)).collect(),
            shape: CurveShape::Step,
        };
        // The file turns around its Z, then X, then Y.
        let order = [2, 0, 1].map(|file| SPACE.turning_axis(file).0);
        self.clip.camera = Some(CameraMotion {
            target: Vector::Axes(target),
            rotation: Turn::Angles(Box::new(crate::Angles {
                order,
                axes: turns,
                outer: Quat::IDENTITY,
                // At rest, MMD's camera looks along +Z of the file, which is behind a figure's back.
                inner: turn([0, 1, 2], [0.0, 0.0, std::f32::consts::PI]),
            })),
            distance: curve(4, &|key| -key.distance * SPACE.scale),
            view: curve(5, &|key| key.view),
            perspective: steps(&|key| key.perspective),
        });
        Ok(())
    }

    fn light(&mut self) -> Result<()> {
        let mut keys = Vec::new();
        for _ in 0..self.bytes.count::<[Vec3; 8]>(28, "keys of the light")? {
            let frame = self.frame()?;
            keys.push((frame, (self.bytes.vec3()?, self.bytes.vec3()?)));
        }
        if keys.is_empty() {
            return Ok(());
        }
        let keys = sorted(keys);
        let curve = |value: &dyn Fn(&(Vec3, Vec3)) -> Vec3| Curve {
            times: times(&keys),
            values: keys.iter().map(|(_, key)| value(key)).collect(),
            shape: CurveShape::Linear,
        };
        self.clip.light = Some(LightMotion {
            color: curve(&|(color, _)| linear(color.extend(1.0)).truncate()),
            direction: curve(&|(_, place)| SPACE.direction(*place)),
        });
        Ok(())
    }

    fn shadow(&mut self) -> Result<()> {
        let count = self.bytes.count::<u8>(9, "keys of the shadow")?;
        self.bytes.take(count * 9)?;
        if count > 0 {
            self.model.losses.add(
                LossKind::Unread,
                "keys for how far shadows reach",
                "Shadows reach as far as the renderer is set to.",
                "Set the distance in the renderer.",
            );
        }
        Ok(())
    }

    fn switches(&mut self) -> Result<()> {
        let mut shown = Vec::new();
        let (mut list, mut index) = (Vec::new(), HashMap::new());
        for _ in 0..self.bytes.count::<[f32; 8]>(9, "keys of switches")? {
            let frame = self.frame()?;
            shown.push((frame, self.bytes.u8()? != 0));
            for _ in 0..self.bytes.count::<SwitchParts>(21, "IK switches")? {
                let name = self.bytes.take(20)?;
                let on = self.bytes.u8()? != 0;
                grouped(&mut list, &mut index, name, (frame, on));
            }
        }
        let steps = |keys: Vec<(u32, bool)>| {
            let keys = sorted(keys);
            Curve {
                times: times(&keys),
                values: keys.iter().map(|(_, on)| *on).collect(),
                shape: CurveShape::Step,
            }
        };
        if shown.iter().any(|(_, shown)| !shown) {
            self.clip.shown = Some(steps(shown));
        }
        for Named { name, keys } in list {
            let node = self.node(name);
            self.clip.switches.push(Switch { node, curve: steps(keys) });
        }
        Ok(())
    }
}

/// Makes a curve stay at the value of some keys until the next one.
fn hold(curve: &mut Curve<f32>, held: impl Fn(usize) -> bool) {
    let mut out = Curve::<f32>::default();
    let mut eases = Vec::new();
    for n in 0..curve.times.len() {
        let ease = match &curve.shape {
            CurveShape::Ease(eases) => eases[n],
            _ => Ease::LINEAR,
        };
        out.times.push(curve.times[n]);
        out.values.push(curve.values[n]);
        eases.push(ease);
        if held(n) {
            // A second key at the time of the next one: the value jumps there.
            out.times.push(curve.times[n + 1]);
            out.values.push(curve.values[n]);
            eases.push(Ease::LINEAR);
        }
    }
    out.shape = eased(eases);
    *curve = out;
}
