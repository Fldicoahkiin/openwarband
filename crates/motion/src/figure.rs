//! A model as something that moves: its bones, its movements, its legs.

use crate::{
    Error, Movement, Physique, Result, Rigid,
    movement::{About, abouts},
    touch::Skins,
};
use glam::{Affine3A, Vec3};
use openwarband_model::{Model, Readers, Rig};
use openwarband_table::{Words, say};
use std::{collections::HashMap, path::Path, sync::OnceLock};

/// Metres from the origin up to which bones may be and above which a figure is no taller. Whatever is
/// larger was made with a wrong unit, and its numbers would run over somewhere.
const MOST_SIZE: f32 = 1000.0;
/// Metres. Whatever is lower counts as this high.
const LEAST_SIZE: f32 = 0.01;
/// Bones of one figure, and those of all its movements together.
const MOST_BONES: usize = 4096;
const MOST_POSES: usize = 20_000_000;
/// Remarks about one file.
const MOST_NOTES: usize = 10;

/// One node of the model.
#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    /// Always before this one in the list.
    pub parent: Option<usize>,
    /// Which of `Model::nodes` it is.
    pub node: usize,
    /// Relative to the parent, in the pose of the file. Sizes of parents are worked in.
    pub rest: Rigid,
    /// How much larger than in its mesh everything on the bone is.
    pub size: Vec3,
    /// Whether it and all above it have one size for all directions. Turns can then be taken from
    /// the file as they are.
    pub(crate) even: bool,
}

/// A chain of bones that reaches the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub thigh: usize,
    pub shin: usize,
    pub foot: usize,
    /// Where the ball of the foot is: the start of the toes, or the ankle if there are none.
    pub ball: usize,
    pub left: bool,
}

/// How far the sole of a foot reaches from the ball, in metres: behind it, ahead of it and to each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sole {
    pub back: f32,
    pub front: f32,
    pub side: f32,
    /// How high the ball is above the ground at rest.
    pub high: f32,
}

/// What many people may share: a model with everything that is worked out from it once.
#[derive(Debug)]
pub struct Figure {
    pub model: Model,
    pub(crate) rig: Rig,
    pub bones: Vec<Bone>,
    /// The bone of each node of the model.
    pub of_node: Vec<usize>,
    pub movements: Vec<Movement>,
    pub legs: Vec<Leg>,
    /// For each leg, its bones from the thigh down to the foot, with any between them.
    pub(crate) chains: Vec<Vec<usize>>,
    /// For each leg, where its foot points, seen from the foot, and where its knee does, seen from
    /// the thigh.
    pub(crate) ahead: Vec<[Vec3; 2]>,
    /// Metres from a hip to its ankle when the leg is straight, on average.
    pub(crate) leg_length: f32,
    /// Bones long enough to show how the figure moves: no fingers, no ends.
    pub(crate) main: Vec<usize>,
    /// The bone that a movement carries over the ground, if there is one.
    pub way: Option<usize>,
    /// The bone that everything else hangs on.
    pub hips: usize,
    /// The highest bone that hangs on the hips: the head.
    pub(crate) top: usize,
    /// The bones between the hips and the head, from below.
    pub(crate) spine: Vec<usize>,
    /// Where every bone is while the model stands in the pose of the file.
    pub stands: Vec<Rigid>,
    /// Metres from the ground to the highest bone or vertex at rest.
    pub height: f32,
    /// Whether the hips hang on a bone. Such bones only carry the figure as a whole.
    pub(crate) carries: Vec<bool>,
    /// What could not be taken from the file as it is, for whoever made it.
    pub notes: Vec<Words>,
    physique: OnceLock<Physique>,
    soles: OnceLock<Vec<Sole>>,
    skins: OnceLock<Skins>,
    by_name: HashMap<String, usize>,
    movement_by_name: HashMap<String, usize>,
}

impl Figure {
    pub fn open(path: &Path) -> Result<Self> {
        let model = Readers::default().open(path)?;
        let bytes = std::fs::read(path).map_err(|source| Error::file(path, source))?;
        Self::new(model, abouts(&bytes))
    }

    /// `abouts` says what is known of each of the model's movements. What is missing is worked out
    /// from how the feet go. The model has to be as its reader has made it, with indices that exist.
    /// Its sizes and its curves may hold anything.
    pub fn new(model: Model, abouts: Vec<About>) -> Result<Self> {
        let refuse = |what: Words| Err(Error::Figure(what));
        let order = model.parents_first();
        if order.is_empty() {
            return refuse(say!("the model has no bones", "模型没有骨头"));
        }
        if order.len() < model.nodes.len() {
            return refuse(say!(
                "bones of the model hang on each other in a circle",
                "模型里有几根骨头互相挂着，绕成了一圈"
            ));
        }
        if order.len() > MOST_BONES || order.len() * model.clips.len() > MOST_POSES {
            let (bones, movements) = (order.len(), model.clips.len());
            return refuse(say!(
                "the model has {bones} bones and {movements} movements. {MOST_BONES} bones are the \
                 most, and {MOST_POSES} in all movements together",
                "模型有 {bones} 根骨头和 {movements} 个动作。最多 {MOST_BONES} 根骨头，全部动作加起来最多 \
                 {MOST_POSES} 根"
            ));
        }
        let rig = Rig::new(&model);
        let rest = rig.solve(&model.rest()).nodes;
        let mut of_node = vec![usize::MAX; model.nodes.len()];
        order.iter().enumerate().for_each(|(bone, node)| of_node[*node] = bone);
        let mut world: Vec<Rigid> = Vec::with_capacity(order.len());
        let mut bones: Vec<Bone> = Vec::with_capacity(order.len());
        for &node in &order {
            let (size, place) = apart(&rest[node]);
            let parent = model.nodes[node].parent.map(|parent| of_node[parent]);
            let above = parent.map_or(Rigid::IDENTITY, |parent| world[parent]);
            let name = &model.nodes[node].name;
            if !within(place.at.length(), MOST_SIZE) {
                return refuse(say!(
                    "the bone `{name}` is more than {MOST_SIZE} m away from the middle of the model. \
                     {unit}",
                    "骨头 `{name}` 离模型中心超过 {MOST_SIZE} 米。{unit}",
                    unit = unit()
                ));
            }
            if !within(size.abs().max_element(), MOST_SIZE * 1000.0) {
                let most = MOST_SIZE * 1000.0;
                return refuse(say!(
                    "the bone `{name}` makes everything on it more than {most} times as large. {unit}",
                    "骨头 `{name}` 把挂在它上面的东西放大了超过 {most} 倍。{unit}",
                    unit = unit()
                ));
            }
            // What has no size at all is in one place, however it is turned.
            let even = size == Vec3::ZERO
                || size.min_element() > 0.0 && size.max_element() < size.min_element() * 1.001;
            bones.push(Bone {
                name: model.nodes[node].name.clone(),
                parent,
                node,
                rest: above.inverse() * place,
                size,
                even: even && parent.is_none_or(|parent| bones[parent].even),
            });
            world.push(place);
        }
        let mut by_name = HashMap::with_capacity(bones.len());
        for (n, bone) in bones.iter().enumerate() {
            by_name.entry(bone.name.clone()).or_insert(n);
        }
        let mut children = vec![vec![]; bones.len()];
        for (n, bone) in bones.iter().enumerate() {
            if let Some(parent) = bone.parent {
                children[parent].push(n);
            }
        }
        let height = height(&model, &rest, &world);
        if !within(height, MOST_SIZE) {
            return refuse(say!(
                "the model is more than {MOST_SIZE} m high. {unit}",
                "模型高度超过 {MOST_SIZE} 米。{unit}",
                unit = unit()
            ));
        }
        let height = height.max(LEAST_SIZE);
        let legs = legs(&bones, &children, &world, height);
        let chain = |leg: &Leg| {
            let line = std::iter::successors(Some(leg.foot), |bone| bones[*bone].parent);
            let mut chain: Vec<usize> = line.take_while(|bone| *bone >= leg.thigh).collect();
            chain.reverse();
            chain
        };
        let chains = legs.iter().map(chain).collect();
        let points = |leg: &Leg| {
            let toes = world[leg.ball].at - world[leg.foot].at;
            let toes = Vec3::new(toes.x, toes.y, 0.0).try_normalize().unwrap_or(Vec3::Y);
            [world[leg.foot].turn.conjugate() * toes, world[leg.thigh].turn.conjugate() * Vec3::Y]
        };
        let ahead = legs.iter().map(points).collect();
        let length = |leg: &Leg| {
            let [hip, knee, ankle] = [leg.thigh, leg.shin, leg.foot].map(|bone| world[bone].at);
            hip.distance(knee) + knee.distance(ankle)
        };
        let leg_length = legs.iter().map(length).sum::<f32>() / legs.len().max(1) as f32;
        let long = |n: &usize| {
            let above = bones[*n].parent;
            above.is_some_and(|above| world[above].at.distance(world[*n].at) > height * 0.05)
        };
        let main: Vec<usize> = (0..bones.len()).filter(long).collect();
        let way = bones.iter().position(|bone| {
            let name = plain(&bone.name);
            (name == "root" || name == "rootmotion")
                && model.clips.iter().any(|clip| {
                    clip.tracks.iter().any(|t| t.node == bone.node && t.translation.is_some())
                })
        });
        let hips = hips(&bones, &children, &legs, way);
        let mut below = vec![false; bones.len()];
        let mut top = hips;
        for (n, bone) in bones.iter().enumerate() {
            below[n] = n == hips || bone.parent.is_some_and(|parent| below[parent]);
            if below[n] && world[n].at.z > world[top].at.z {
                top = n;
            }
        }
        let line = std::iter::successors(Some(top), |bone| bones[*bone].parent);
        let mut spine: Vec<usize> = line.take_while(|bone| *bone > hips).collect();
        spine.reverse();
        let mut carries = vec![false; bones.len()];
        let mut above = bones[hips].parent;
        while let Some(bone) = above {
            carries[bone] = true;
            above = bones[bone].parent;
        }
        let mut figure = Self {
            model,
            rig,
            bones,
            of_node,
            movements: vec![],
            legs,
            chains,
            ahead,
            leg_length,
            main,
            way,
            hips,
            top,
            spine,
            stands: world,
            height,
            carries,
            notes: vec![],
            physique: OnceLock::new(),
            soles: OnceLock::new(),
            skins: OnceLock::new(),
            by_name,
            movement_by_name: HashMap::new(),
        };
        let mut abouts = abouts;
        abouts.resize(figure.model.clips.len(), About::default());
        for (clip, about) in abouts.into_iter().enumerate() {
            let movement = Movement::new(&figure, clip, about)?;
            if movement.is_coarse() && figure.notes.len() < MOST_NOTES {
                let name = &movement.name;
                figure.notes.push(say!(
                    "the file has so many bones and movements that the feet in `{name}` were not \
                     looked at often enough. Where they swing fast, they go from one place to the \
                     next in an even way. Fewer or shorter movements in one file help",
                    "这个文件的骨头和动作太多，`{name}` 里的脚没有看得足够密。脚摆得快的地方，会按一条固定的\
                     曲线从一处到下一处。减少一个文件里的动作，或缩短它们，就不会这样"
                ));
            }
            figure.movement_by_name.entry(movement.name.clone()).or_insert(clip);
            figure.movements.push(movement);
        }
        Ok(figure)
    }

    /// What it is made of when physics moves it. Worked out when it is first needed.
    pub fn physique(&self) -> &Physique {
        self.physique.get_or_init(|| Physique::new(self))
    }

    /// What of it can be hit and can hit. Worked out when it is first needed.
    pub(crate) fn skins(&self) -> &Skins {
        self.skins.get_or_init(|| Skins::new(self))
    }

    /// The sole of each leg's foot, from the mesh. Worked out when it is first needed.
    pub(crate) fn soles(&self) -> &[Sole] {
        self.soles.get_or_init(|| {
            let points = crate::physique::points(self);
            self.legs
                .iter()
                .zip(&self.ahead)
                .map(|(leg, ahead)| self.sole(leg, ahead[0], &points))
                .collect()
        })
    }

    fn sole(&self, leg: &Leg, ahead: Vec3, points: &[Vec<Vec3>]) -> Sole {
        let (ankle, ball) = (self.stands[leg.foot], self.stands[leg.ball].at);
        let ahead = ankle.turn * ahead;
        let aside = Vec3::new(ahead.y, -ahead.x, 0.0);
        let long = (ball - ankle.at).dot(ahead);
        let mut sole = Sole { high: ball.z.clamp(0.0, 0.1 * self.height), ..Sole::default() };
        let mut below = vec![false; self.bones.len()];
        for (n, bone) in self.bones.iter().enumerate().skip(leg.foot) {
            below[n] = n == leg.foot || bone.parent.is_some_and(|parent| below[parent]);
        }
        let own = points.iter().zip(below).filter(|(_, below)| *below);
        for &p in own.flat_map(|(points, _)| points) {
            if p.z <= ankle.at.z {
                let off = p - ball;
                sole.back = sole.back.max(-off.dot(ahead));
                sole.front = sole.front.max(off.dot(ahead));
                sole.side = sole.side.max(off.dot(aside).abs());
            }
        }
        // A foot without a mesh is as long as most are, and what hangs on a foot is no sole.
        let of = |share: f32| share * self.height;
        sole.back = sole.back.clamp(long + of(0.01), long.max(0.0) + of(0.06));
        sole.front = sole.front.clamp(of(0.02), of(0.12));
        sole.side = sole.side.clamp(of(0.015), of(0.05));
        sole
    }

    pub fn bone(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn movement(&self, name: &str) -> Option<usize> {
        self.movement_by_name.get(name).copied()
    }

    /// Every bone relative to its parent, as the model stands in the file.
    pub fn rest(&self) -> Vec<Rigid> {
        self.bones.iter().map(|bone| bone.rest).collect()
    }

    /// Where bones are that are given relative to their parents. The topmost are relative to `root`.
    pub fn solve(&self, root: Rigid, local: &[Rigid], world: &mut Vec<Rigid>) {
        world.clear();
        for (bone, local) in self.bones.iter().zip(local) {
            let above = bone.parent.map_or(root, |parent| world[parent]);
            world.push(above * *local);
        }
    }

    /// The other way round: every bone relative to its parent.
    pub fn locals(&self, root: Rigid, world: &[Rigid], local: &mut Vec<Rigid>) {
        local.clear();
        local.extend(self.bones.iter().zip(world).map(|(bone, place)| {
            bone.parent.map_or(root, |parent| world[parent]).inverse() * *place
        }));
    }

    /// Whether a bone is another one or hangs on it.
    pub fn is_below(&self, mut bone: usize, above: usize) -> bool {
        while bone > above {
            match self.bones[bone].parent {
                Some(parent) => bone = parent,
                None => return false,
            }
        }
        bone == above
    }

    /// The matrices that carry the mesh of a skin to where the bones are.
    pub fn matrices(&self, skin: usize, world: &[Rigid], out: &mut Vec<Affine3A>) {
        let skin = &self.model.skins[skin];
        out.extend(skin.joints.iter().zip(&skin.inverse_bind).map(|(node, bind)| {
            let bone = self.of_node[*node];
            self.sized(bone, world[bone]) * *bind
        }));
    }

    /// The place of a bone with the size that its mesh has.
    pub fn sized(&self, bone: usize, place: Rigid) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.bones[bone].size, place.turn, place.at)
    }
}

/// The usual reason for a size that nothing has.
pub(crate) fn unit() -> Words {
    say!("The file may count in another unit than it says.", "文件实际用的单位可能和它写的不一样。")
}

/// Whether a number is one and no larger than another.
pub(crate) fn within(value: f32, most: f32) -> bool {
    value.is_finite() && value <= most
}

/// Size and place of a matrix.
pub(crate) fn apart(matrix: &Affine3A) -> (Vec3, Rigid) {
    let (size, turn, at) = matrix.to_scale_rotation_translation();
    if size.is_finite() && turn.is_finite() && size.abs().min_element() > 1e-12 {
        (size, Rigid::new(turn.normalize(), at))
    } else {
        (Vec3::ZERO, Rigid::new(glam::Quat::IDENTITY, matrix.translation.into()))
    }
}

fn height(model: &Model, rest: &[Affine3A], world: &[Rigid]) -> f32 {
    let bones = world.iter().map(|place| place.at.z).fold(0.0, f32::max);
    let mut top = 0.0f32;
    for placement in &model.placements {
        let mesh = &model.meshes[placement.mesh];
        if let Some(skin) = placement.skin.map(|skin| &model.skins[skin]) {
            if mesh.influences.is_empty() {
                continue;
            }
            for (v, p) in mesh.positions.iter().enumerate() {
                let Some((joint, _)) = mesh.influences.of(v).next() else { continue };
                let joint = usize::from(joint);
                let place = rest[skin.joints[joint]] * skin.inverse_bind[joint];
                top = top.max(place.transform_point3(Vec3::from(*p)).z);
            }
        } else if let Some(node) = placement.node {
            let points = mesh.positions.iter().map(|p| rest[node].transform_point3(Vec3::from(*p)));
            top = points.map(|p| p.z).fold(top, f32::max);
        }
    }
    if top > 0.0 { top } else { bones }
}

/// A name without its prefix, its capitals and what separates its words.
pub(crate) fn plain(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or(name);
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a bone is on the left side, if its name says so.
pub(crate) fn side(name: &str) -> Option<bool> {
    let lower = name.rsplit(':').next().unwrap_or(name).to_lowercase();
    if lower.contains("left") || lower.contains('左') {
        return Some(true);
    }
    if lower.contains("right") || lower.contains('右') {
        return Some(false);
    }
    let mut words = lower.split(['.', '_', '-', ' ']).filter(|word| !word.is_empty());
    words.find_map(|word| match word {
        "l" => Some(true),
        "r" => Some(false),
        _ => None,
    })
}

/// Finds each foot by its name and climbs from there, over bones too short to be a shin or a thigh.
fn legs(bones: &[Bone], children: &[Vec<usize>], world: &[Rigid], height: f32) -> Vec<Leg> {
    let mut out: Vec<Leg> = vec![];
    for (foot, bone) in bones.iter().enumerate() {
        let name = plain(&bone.name);
        let named = ["foot", "ankle", "足首"].iter().any(|word| name.contains(word));
        let Some(left) = side(&bone.name).filter(|_| named && !name.contains("ik")) else {
            continue;
        };
        if out.iter().any(|leg| leg.left == left) {
            continue;
        }
        let above = |from: usize| {
            let mut at = bones[from].parent;
            while let Some(bone) = at {
                if world[bone].at.distance(world[from].at) > height * 0.1 {
                    return Some(bone);
                }
                at = bones[bone].parent;
            }
            None
        };
        let Some((shin, thigh)) = above(foot).and_then(|shin| Some((shin, above(shin)?))) else {
            continue;
        };
        // A leg hangs down, and has a hip on its own side to hang from.
        let hangs = world[thigh].at.z > world[shin].at.z && world[shin].at.z > world[foot].at.z;
        if !hangs {
            continue;
        }
        let toe = children[foot].iter().copied().find(|n| {
            let name = plain(&bones[*n].name);
            name.contains("toe") || name.contains("つま先")
        });
        out.push(Leg { thigh, shin, foot, ball: toe.unwrap_or(foot), left });
    }
    out.sort_by_key(|leg| leg.left);
    out
}

/// What both legs hang on, or what the only one does together with something else, or else the first
/// bone from the top that is more than a handle.
fn hips(bones: &[Bone], children: &[Vec<usize>], legs: &[Leg], way: Option<usize>) -> usize {
    let line = |bone: usize| std::iter::successors(Some(bone), |b| bones[*b].parent);
    if let [one, two, ..] = legs {
        let mut other = vec![false; bones.len()];
        line(two.thigh).for_each(|bone| other[bone] = true);
        let shared = line(one.thigh).skip(1).find(|bone| other[*bone]);
        if let Some(shared) = shared.filter(|bone| Some(*bone) != way) {
            return shared;
        }
    }
    if let [one] = legs {
        let mut above = line(one.thigh).skip(1).take_while(|bone| Some(*bone) != way);
        if let Some(shared) = above.find(|bone| children[*bone].len() > 1) {
            return shared;
        }
    }
    let start = way.and_then(|way| children[way].first().copied()).unwrap_or(0);
    let mut at = start;
    while let [child] = children[at][..] {
        at = child;
    }
    if children[at].is_empty() { start } else { at }
}
