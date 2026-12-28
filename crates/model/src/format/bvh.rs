//! Biovision Hierarchy, motions of a skeleton, after
//! <https://research.cs.wisc.edu/graphics/Courses/cs-838-1999/Jeff/BVH.html>.

use super::text::{Guess, Words, extent, show};
use crate::{
    Angles, Certainty, Clip, Curve, CurveShape, LossKind, Model, Node, Reader, Result, Source,
    Space, Track, Transform, Turn, Vector, names,
};
use glam::{Quat, Vec3};

pub struct Bvh;

/// Y is up and Z ahead by habit. The last unit is that of the motions of Carnegie Mellon.
const GUESS: Guess =
    Guess { front: (2, 1.0), up: (1, 1.0), units: &[1.0, 0.01, 0.0254, 0.1, 0.001, 0.056_444] };

impl Reader for Bvh {
    fn name(&self) -> &str {
        "BVH"
    }

    fn extensions(&self) -> &[&str] {
        &["bvh"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        let first = Words::new("BVH", source.bytes).word().unwrap_or_default();
        if first.eq_ignore_ascii_case(b"HIERARCHY") { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut file = File {
            source,
            words: Words::new("BVH", source.bytes),
            joints: Vec::new(),
            channels: Vec::new(),
        };
        file.words.expect("HIERARCHY")?;
        file.skeleton()?;
        file.motion()
    }
}

struct Joint {
    name: String,
    parent: Option<usize>,
    offset: Vec3,
    /// Where the last bone of a limb ends.
    end: Option<Vec3>,
    /// Channels for moving along X, Y and Z, and for turning around them.
    moves: [Option<usize>; 3],
    turns: [Option<usize>; 3],
    /// The axes in the order of their channels.
    order: Vec<usize>,
}

struct File<'a> {
    source: &'a Source<'a>,
    words: Words<'a>,
    joints: Vec<Joint>,
    /// The values of each channel.
    channels: Vec<Vec<f32>>,
}

impl File<'_> {
    fn vector(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.words.number()?, self.words.number()?, self.words.number()?))
    }

    /// Joints up to the word `MOTION`.
    fn skeleton(&mut self) -> Result<()> {
        // The joints whose brackets are open. An end site is not one, and has only an offset.
        let mut open: Vec<Option<usize>> = Vec::new();
        loop {
            let word =
                self.words.word().ok_or_else(|| self.words.damaged("`MOTION` is missing"))?;
            let inside = open.last().copied().flatten();
            match word.to_ascii_uppercase().as_slice() {
                b"ROOT" | b"JOINT" => {
                    let mut name = String::from_utf8_lossy(self.words.rest()).into_owned();
                    // Some programs put the bracket on the same line.
                    let bracket = name.ends_with('{');
                    name.truncate(name.trim_end_matches('{').trim_end().len());
                    names::shorten(&mut name);
                    if !bracket {
                        self.words.expect("{")?;
                    }
                    self.source.spend_on::<(Joint, Node, Track)>(1, 0, "joints")?;
                    if open.last() == Some(&None) {
                        return Err(self.words.damaged("a joint inside of an end site"));
                    }
                    self.joints.push(Joint {
                        name,
                        parent: inside,
                        offset: Vec3::ZERO,
                        end: None,
                        moves: [None; 3],
                        turns: [None; 3],
                        order: Vec::new(),
                    });
                    open.push(Some(self.joints.len() - 1));
                }
                b"END" => {
                    self.words.rest();
                    self.words.expect("{")?;
                    open.push(None);
                }
                b"OFFSET" => {
                    let offset = self.vector()?;
                    match (open.last(), open.iter().rev().nth(1).copied().flatten()) {
                        (Some(Some(joint)), _) => self.joints[*joint].offset = offset,
                        (Some(None), Some(parent)) => self.joints[parent].end = Some(offset),
                        _ => return Err(self.words.damaged("an offset outside of a joint")),
                    }
                }
                b"CHANNELS" => {
                    let Some(joint) = inside else {
                        return Err(self.words.damaged("channels outside of a joint"));
                    };
                    for _ in 0..self.words.count()? {
                        self.channel(joint)?;
                    }
                }
                b"}" => {
                    if open.pop().is_none() {
                        return Err(self.words.damaged("a bracket too many"));
                    }
                }
                b"MOTION" if open.is_empty() && !self.joints.is_empty() => return Ok(()),
                other => {
                    return Err(self
                        .words
                        .damaged(format!("`{}` is not expected here", show(other))));
                }
            }
        }
    }

    fn channel(&mut self, joint: usize) -> Result<()> {
        let word = self.words.word().unwrap_or_default().to_ascii_lowercase();
        let axis = match word.first() {
            Some(b'x') => 0,
            Some(b'y') => 1,
            Some(b'z') => 2,
            _ => 3,
        };
        let joint = &mut self.joints[joint];
        let slots = match word.get(1..) {
            Some(b"position") => &mut joint.moves,
            Some(b"rotation") => &mut joint.turns,
            _ => return Err(self.words.damaged(format!("the unknown channel `{}`", show(&word)))),
        };
        let turning = word.ends_with(b"rotation");
        match slots.get_mut(axis) {
            Some(slot @ None) => *slot = Some(self.channels.len()),
            _ => {
                return Err(self
                    .words
                    .damaged(format!("the channel `{}` comes twice", show(&word))));
            }
        }
        if turning {
            joint.order.push(axis);
        }
        self.source.spend_on::<Vec<f32>>(1, 0, "channels")?;
        self.channels.push(Vec::new());
        Ok(())
    }

    fn motion(mut self) -> Result<Model> {
        self.words.expect("Frames:")?;
        let frames = self.words.count()?;
        self.words.expect("Frame")?;
        self.words.expect("Time:")?;
        let step = self.words.number()?;
        if !(step.is_finite() && step > 0.0) {
            return Err(self.words.damaged("the time between frames has to be more than zero"));
        }
        let mut model = Model::default();
        let mut read = 0;
        'frames: while read < frames && !self.channels.is_empty() {
            // The number comes from the file, and what is behind it may not.
            self.source.spend_on::<[f32; 4]>(self.channels.len(), 0, "a frame")?;
            for channel in 0..self.channels.len() {
                let Some(word) = self.words.word() else { break 'frames };
                let value = self.words.parse(Some(word))?;
                self.channels[channel].push(value);
            }
            read += 1;
        }
        if read < frames && !self.channels.is_empty() {
            self.channels.iter_mut().for_each(|channel| channel.truncate(read));
            model.losses.add(
                LossKind::Repaired,
                format_args!("{read} frames instead of {frames}"),
                "The motion is shorter.",
                "Export the motion again.",
            );
        }
        // An end site is one more bone behind its joint.
        let count = self.joints.len();
        let ends = self.joints.iter().enumerate();
        let ends = ends.filter_map(|(n, joint)| Some((count + n, Some(n), joint.end?.length())));
        let bones = self.joints.iter().enumerate();
        let bones = bones.map(|(n, joint)| (n, joint.parent, joint.offset.length()));
        let size = extent(bones.chain(ends), count * 2);
        let space = GUESS.space(self.source, &mut model.losses, size)?;
        let times: Vec<f32> = (0..read).map(|frame| frame as f32 * step).collect();
        let mut clip = Clip {
            name: self
                .source
                .name
                .rsplit_once('.')
                .map_or(self.source.name, |(stem, _)| stem)
                .into(),
            end: times.last().copied().unwrap_or(0.0),
            rate: Some(1.0 / step),
            ..Clip::default()
        };
        let mut whole = 0;
        for (n, joint) in self.joints.iter().enumerate() {
            model.nodes.push(Node {
                name: joint.name.clone(),
                parent: joint.parent,
                rest: Transform { translation: space.point(joint.offset), ..Transform::IDENTITY },
                tail: joint.end.map(|end| space.point(end)),
                ..Node::default()
            });
            if read == 0 {
                continue;
            }
            let translation = self.translation(joint, &times, &space, &mut whole);
            let track = Track {
                node: n,
                translation,
                rotation: self.rotation(joint, &times, &space),
                scale: None,
            };
            if track.translation.is_some() || track.rotation.is_some() {
                clip.tracks.push(track);
            }
        }
        if whole > 0 {
            model.losses.add(
                LossKind::Changed,
                format_args!("{whole} joints below the first one that move"),
                "Their numbers are taken for whole distances from the parent, since they start there.",
                "Nothing is needed if the motion looks right.",
            );
        }
        if read > 0 {
            model.clips.push(clip);
        }
        Ok(model)
    }

    fn curve(&self, channel: Option<usize>, times: &[f32], factor: f32, more: f32) -> Curve<f32> {
        match channel {
            None => Curve::constant(more),
            Some(channel) => Curve {
                times: times.to_vec(),
                values: self.channels[channel].iter().map(|v| v * factor + more).collect(),
                shape: CurveShape::Linear,
            },
        }
    }

    fn translation(
        &self,
        joint: &Joint,
        times: &[f32],
        space: &Space,
        whole: &mut usize,
    ) -> Option<Vector> {
        if joint.moves == [None; 3] {
            return None;
        }
        // The first joint moves away from its offset. For others, some programs write that, and
        // some the whole distance.
        let first =
            joint.moves.map(|channel| channel.map_or(0.0, |channel| self.channels[channel][0]));
        let first = Vec3::from(first);
        let is_whole = joint.parent.is_some()
            && joint.offset != Vec3::ZERO
            && first.distance(joint.offset) < first.length();
        *whole += usize::from(is_whole);
        let more = if is_whole { Vec3::ZERO } else { joint.offset };
        let mut out: [Curve<f32>; 3] = Default::default();
        for file in 0..3 {
            let (engine, sign) = space.axis(file);
            let factor = sign * space.scale;
            let still = if joint.moves[file].is_none() { joint.offset } else { more };
            out[engine] = self.curve(joint.moves[file], times, factor, still[file] * factor);
        }
        Some(Vector::Axes(out))
    }

    fn rotation(&self, joint: &Joint, times: &[f32], space: &Space) -> Option<Turn> {
        if joint.order.is_empty() {
            return None;
        }
        let mut axes: [Curve<f32>; 3] = Default::default();
        for (file, turns) in joint.turns.into_iter().enumerate() {
            let (engine, sign) = space.turning_axis(file);
            axes[engine] = self.curve(turns, times, sign.to_radians(), 0.0);
        }
        // The first channel is the outermost rotation, and so the last one to be applied.
        let mut order: Vec<usize> = joint.order.iter().rev().copied().collect();
        order.extend((0..3).filter(|axis| !joint.order.contains(axis)));
        let order = [order[0], order[1], order[2]].map(|file| space.axis(file).0);
        Some(Turn::Angles(Box::new(Angles {
            order,
            axes,
            outer: Quat::IDENTITY,
            inner: Quat::IDENTITY,
        })))
    }
}
