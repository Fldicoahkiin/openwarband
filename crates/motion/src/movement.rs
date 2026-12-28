//! One movement of a figure: the curves of the file, the way it goes, and when its feet stand.

use crate::{
    Error, Figure, Result, Rigid,
    figure::{apart, unit, within},
    leftover::Fade,
    rigid::yaw_of,
};
use glam::{Quat, Vec3};
use serde::Deserialize;
use wse3_model::{Clip, Turn, Vector};
use wse3_table::{Words, say};

/// Seconds between two looks at a movement whose feet are watched.
const LOOK: f32 = 1.0 / 60.0;
/// Looks at one movement at most, and at the bones of all of them together. Longer ones are looked at
/// less often.
const MOST_LOOKS: usize = 3600;
const MOST_LOOKED: usize = 40_000_000;
/// Seconds that a movement may last, and below which it is a pose that is held.
const LONGEST: f32 = 3600.0;
const SHORTEST: f32 = 0.01;
/// Metres a second that a movement may go.
const MOST_SPEED: f32 = 1000.0;
/// Metres that a bone may be away from the one that it hangs on, and the same in heights of the figure
/// for those that do not carry it as a whole.
const FARTHEST: f32 = 1000.0;
const FARTHEST_PART: f32 = 20.0;
/// Times that a movement may name for one thing.
const MOST_TIMES: usize = 1000;

/// What is known about a movement besides its curves. `extras` of an animation in a glTF file may
/// say it, in the fields that `docs/motion.md` lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub loops: Option<bool>,
    /// For the right leg and the left one, from when to when it stands.
    pub feet: Option<[Vec<[f32; 2]>; 2]>,
    /// Metres a second, and the direction: 0 is ahead, a quarter turn is to the left.
    pub speed: Option<f32>,
    pub toward: Option<f32>,
    /// From when to when a blow counts.
    pub at: Vec<[f32; 2]>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    animations: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    extras: serde_json::Value,
}

/// What a glTF or GLB file says about its movements, in the order of the file. Nothing for other
/// files.
pub fn abouts(bytes: &[u8]) -> Vec<About> {
    let json = if bytes.starts_with(b"glTF") {
        let size = bytes.get(12..16).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        let Some(json) = size.and_then(|size| bytes.get(20..20usize.checked_add(size as usize)?))
        else {
            return vec![];
        };
        json
    } else if bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{') {
        bytes
    } else {
        return vec![];
    };
    let file: File = serde_json::from_slice(json).unwrap_or(File { animations: vec![] });
    file.animations.iter().map(|entry| About::read(&entry.extras)).collect()
}

impl About {
    /// Takes what makes sense and leaves out the rest.
    fn read(extras: &serde_json::Value) -> Self {
        let number = |v: &serde_json::Value| v.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
        let pair = |v: &serde_json::Value| Some([number(v.get(0)?)?, number(v.get(1)?)?]);
        let times = |v: &serde_json::Value| -> Vec<[f32; 2]> {
            if let Some(one) = pair(v) {
                return vec![one];
            }
            v.as_array().into_iter().flatten().take(MOST_TIMES).filter_map(pair).collect()
        };
        let feet = &extras["feet"];
        Self {
            loops: extras["loops"].as_bool(),
            feet: feet.is_object().then(|| [times(&feet["right"]), times(&feet["left"])]),
            speed: number(&extras["speed"]),
            toward: number(&extras["toward"]),
            at: times(&extras["at"]),
        }
    }
}

/// A time during which a foot stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// Seconds. In a movement that loops, `until` may lie beyond its end: the foot then stands on
    /// into the next round.
    pub from: f32,
    pub until: f32,
    /// Where the ball of the foot is when it comes down, seen from where the movement has got to.
    pub ball: Vec3,
    /// Seconds that the foot has been in the air before that, and how it got there.
    pub(crate) air: f32,
    pub(crate) comes: Curve,
}

/// How many pieces the way of a foot through the air has.
pub(crate) const PIECES: usize = 12;

/// What a foot has gone of its way, or how high it is on it, after each piece of the time. In between it
/// goes on smoothly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Curve(pub [f32; PIECES + 1]);

impl Default for Curve {
    /// From rest to rest.
    fn default() -> Self {
        let mut out = [0.0; PIECES + 1];
        for (n, gone) in out.iter_mut().enumerate() {
            let s = n as f32 / PIECES as f32;
            *gone = s * s * s * (10.0 - 15.0 * s + 6.0 * s * s);
        }
        Self(out)
    }
}

impl Curve {
    pub const ZERO: Self = Self([0.0; PIECES + 1]);

    /// After a share of the time.
    pub fn at(&self, share: f32) -> f32 {
        let place = share.clamp(0.0, 1.0) * PIECES as f32;
        let first = (place as usize).min(PIECES - 1);
        let t = place - first as f32;
        let of = |n: usize| self.0[n.min(PIECES)];
        let (b, c) = (of(first), of(first + 1));
        // How fast it goes at both ends of the piece.
        let into = if first == 0 { 0.0 } else { (c - of(first - 1)) * 0.5 };
        let out = if first + 1 == PIECES { 0.0 } else { (of(first + 2) - b) * 0.5 };
        let (t2, t3) = (t * t, t * t * t);
        b * (2.0 * t3 - 3.0 * t2 + 1.0)
            + into * (t3 - 2.0 * t2 + t)
            + c * (3.0 * t2 - 2.0 * t3)
            + out * (t3 - t2)
    }

    /// At an even pace.
    pub fn even() -> Self {
        Self(std::array::from_fn(|n| n as f32 / PIECES as f32))
    }

    /// The same for a foot that goes from beside the start to the end, and is nearer to the way after
    /// each piece of the time.
    pub fn beside(&self, start: Vec3, end: Vec3, off: Fade) -> Self {
        let from = start + off.value();
        let way = Vec3::new(end.x - from.x, end.y - from.y, 0.0);
        if way.length() < 0.02 {
            return Self::default();
        }
        let mut out = [0.0; PIECES + 1];
        for n in 1..PIECES {
            let mut off = off;
            off.pass(off.lasts() * n as f32 / PIECES as f32);
            let at = start + (end - start) * self.0[n] + off.value();
            out[n] = ((at - from).dot(way) / way.length_squared()).clamp(out[n - 1], 1.0);
        }
        out[PIECES] = 1.0;
        Self(out)
    }

    /// What is left of the way after a share of the time, as a way of its own.
    pub fn after(&self, share: f32) -> Self {
        let share = share.clamp(0.0, 0.95);
        let gone = self.at(share);
        let mut out = [1.0; PIECES + 1];
        for (n, of) in out.iter_mut().enumerate().take(PIECES) {
            let then = self.at(share + (1.0 - share) * n as f32 / PIECES as f32);
            *of = (then - gone) / (1.0 - gone).max(1e-3);
        }
        Self(out)
    }
}

#[derive(Clone, Debug)]
struct Track {
    bone: usize,
    turn: Option<Turn>,
    shift: Option<Vector>,
    /// The size of what the bone hangs on.
    grown: f32,
    /// Metres that it may be away from there.
    most: f32,
}

impl Track {
    /// Moves a bone, and leaves it alone where a curve runs over.
    fn pose(&self, time: f32, bone: &mut Rigid) {
        let turn = self.turn.as_ref().and_then(|t| t.at(time));
        if let Some(turn) = turn.filter(|turn| (turn.length_squared() - 1.0).abs() < 1e-2) {
            bone.turn = turn;
        }
        let shift = self.shift.as_ref().and_then(|t| t.at(time)).map(|shift| shift * self.grown);
        if let Some(shift) = shift.filter(|shift| shift.length() <= self.most) {
            bone.at = shift;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Movement {
    pub name: String,
    /// Seconds. A pose that is held has none.
    pub length: f32,
    pub loops: bool,
    /// For each of `Figure::legs`, in the order of time. A leg that always stands has one entry.
    pub stands: Vec<Vec<Stand>>,
    /// Metres a second over the ground, on average.
    pub speed: f32,
    pub toward: f32,
    pub at: Vec<[f32; 2]>,
    /// The way from start to end.
    pub whole: Rigid,
    /// When the first leg comes down, and how much later the second one does.
    beats: Option<[f32; 2]>,
    clip: usize,
    start: f32,
    /// The bone that carries the figure, at the start.
    first: Rigid,
    /// Curves that can be taken as they are. Without them, the pose is worked out as the model says.
    tracks: Option<Vec<Track>>,
    /// Added to the way, for a movement on the spot that is meant to go.
    drift: Vec3,
}

impl Movement {
    pub(crate) fn new(figure: &Figure, clip: usize, about: About) -> Result<Self> {
        let of = &figure.model.clips[clip];
        let name = &of.name;
        let refuse = |what: Words| {
            let what = say!("the movement `{name}` {what}", "动作 `{name}` {what}", what = what);
            Err(Error::Figure(what))
        };
        let length = of.end - of.start;
        if length < 0.0 || length.is_nan() {
            return refuse(say!("ends before it starts", "还没开始就结束了"));
        }
        if length > LONGEST {
            return refuse(say!("lasts more than {LONGEST} s", "长度超过 {LONGEST} 秒"));
        }
        let length = if length < SHORTEST { 0.0 } else { length };
        let plain = figure.model.constraints.is_empty()
            && !of.relative
            && of.tracks.iter().all(|track| {
                let bone = &figure.bones[figure.of_node[track.node]];
                track.scale.is_none() && bone.parent.is_none_or(|p| figure.bones[p].even)
                    || still(figure, of, track)
            });
        let tracks = plain.then(|| {
            let tracks = of.tracks.iter().map(|track| {
                let bone = figure.of_node[track.node];
                let above = figure.bones[bone].parent;
                Track {
                    bone,
                    turn: track.rotation.clone(),
                    shift: track.translation.clone(),
                    grown: above.map_or(1.0, |above| figure.bones[above].size.x),
                    most: if figure.carries[bone] || bone == figure.hips {
                        FARTHEST
                    } else {
                        FARTHEST_PART * figure.height
                    },
                }
            });
            let mut tracks: Vec<Track> = tracks.collect();
            tracks.sort_by_key(|track| track.bone);
            tracks
        });
        let mut out = Self {
            name: of.name.clone(),
            length,
            loops: false,
            stands: vec![vec![]; figure.legs.len()],
            speed: 0.0,
            toward: 0.0,
            at: about.at.iter().copied().filter(|[a, b]| *a <= *b && *a >= 0.0).collect(),
            whole: Rigid::IDENTITY,
            beats: None,
            clip,
            start: of.start,
            first: Rigid::IDENTITY,
            tracks,
            drift: Vec3::ZERO,
        };
        out.first = figure.way.map_or(Rigid::IDENTITY, |way| out.carrier(figure, way, 0.0));
        out.whole = out.way_within(figure, length);
        out.loops = about.loops.unwrap_or_else(|| out.closes(figure));
        let seen = Feet::watch(figure, &out);
        if about.speed.is_none() && about.feet.is_none() && out.loops && length > 0.0 {
            // A walk on the spot: the ground goes by under the feet that stand.
            if out.whole.at.length() < 0.05 {
                out.drift = -seen.speed();
                out.whole.at = out.drift * length;
            }
        }
        if length > 0.0 {
            let way = out.whole.at;
            out.speed = way.length() / length;
            out.toward = if way.length() > 1e-3 { (-way.x).atan2(way.y) } else { 0.0 };
            if !within(out.speed, MOST_SPEED) {
                return refuse(say!(
                    "goes more than {MOST_SPEED} m in a second. {unit}",
                    "一秒走超过 {MOST_SPEED} 米。{unit}",
                    unit = unit()
                ));
            }
        }
        let feet = match about.feet {
            Some([right, left]) => {
                let of = |leg: &crate::Leg| if leg.left { left.clone() } else { right.clone() };
                figure.legs.iter().map(of).collect()
            }
            None => seen.stands(figure, out.drift),
        };
        let stands = feet.into_iter().enumerate().map(|(leg, times)| {
            let times = tidy(times, length, out.loops);
            let stand = |(n, &[from, until]): (usize, &[f32; 2])| {
                let last = match n {
                    0 if out.loops => times[times.len() - 1][1] - length,
                    0 => 0.0,
                    _ => times[n - 1][1],
                };
                let air = (from - last).max(0.0);
                let place = |share: f32| {
                    let time = from - air * (1.0 - share);
                    out.way(figure, time).point(seen.ball(leg, out.moment(time)))
                };
                Stand { from, until, ball: seen.ball(leg, from), air, comes: comes(place) }
            };
            times.iter().enumerate().map(stand).collect()
        });
        out.stands = stands.collect();
        if let [Some(first), Some(second), ..] =
            out.stands.iter().map(|stands| stands.first()).collect::<Vec<_>>()[..]
            && length > 0.0
        {
            let half = (second.from - first.from).rem_euclid(length);
            let even = !(0.2..0.8).contains(&(half / length));
            out.beats = Some([first.from, if even { length * 0.5 } else { half }]);
        }
        Ok(out)
    }

    /// Whether the last pose is the first one.
    fn closes(&self, figure: &Figure) -> bool {
        if self.length == 0.0 {
            return true;
        }
        let (mut a, mut b) = (vec![], vec![]);
        self.sample(figure, 0.0, &mut a);
        self.sample(figure, self.length, &mut b);
        a.iter().zip(&b).all(|(a, b)| {
            a.at.distance(b.at) < 0.01 * figure.height && a.turn.angle_between(b.turn) < 0.05
        })
    }

    /// A moment of the movement: within it, or in the next round of one that loops.
    pub fn moment(&self, time: f32) -> f32 {
        if self.length == 0.0 {
            0.0
        } else if self.loops {
            time.rem_euclid(self.length)
        } else {
            time.clamp(0.0, self.length)
        }
    }

    /// Every bone relative to its parent, without the way that the movement has gone.
    pub fn sample(&self, figure: &Figure, time: f32, out: &mut Vec<Rigid>) {
        let time = self.moment(time);
        out.clear();
        if let Some(tracks) = &self.tracks {
            out.extend(figure.bones.iter().map(|bone| bone.rest));
            for track in tracks {
                track.pose(self.start + time, &mut out[track.bone]);
            }
        } else {
            figure.locals(Rigid::IDENTITY, &self.solved(figure, time), out);
        }
        if let Some(way) = figure.way {
            let above = above(figure, way, out);
            let place = above * out[way];
            out[way] = above.inverse() * (self.way_of(place).inverse() * place);
        }
    }

    /// How far the bone that carries the figure is from where it starts, over the ground.
    fn way_of(&self, place: Rigid) -> Rigid {
        let turn = Quat::from_rotation_z(yaw_of(place.turn * self.first.turn.conjugate()));
        let at = place.at - turn * self.first.at;
        Rigid::new(turn, Vec3::new(at.x, at.y, 0.0))
    }

    /// Where the bone that carries the figure is.
    fn carrier(&self, figure: &Figure, way: usize, time: f32) -> Rigid {
        if self.tracks.is_none() {
            let world = self.solved(figure, time);
            return world[way];
        }
        let mut place = Rigid::IDENTITY;
        let mut at = Some(way);
        while let Some(bone) = at {
            place = self.local(figure, bone, time) * place;
            at = figure.bones[bone].parent;
        }
        place
    }

    /// Every bone as the model works it out, with sizes, constraints and all.
    fn solved(&self, figure: &Figure, time: f32) -> Vec<Rigid> {
        let mut pose = figure.model.rest();
        let clip = &figure.model.clips[self.clip];
        clip.apply(&figure.model, self.start + time, &mut pose);
        let solved = figure.rig.solve(&pose).nodes;
        let bones = figure.bones.iter().zip(&figure.stands);
        let place = |(bone, stands): (&crate::Bone, &Rigid)| {
            let place = apart(&solved[bone.node]).1;
            // Where the numbers run over, a bone stays as it stands in the file.
            if place.is_finite() && place.at.length() <= FARTHEST { place } else { *stands }
        };
        bones.map(place).collect()
    }

    /// One bone alone, relative to its parent.
    fn local(&self, figure: &Figure, bone: usize, time: f32) -> Rigid {
        let mut place = figure.bones[bone].rest;
        if let Some(tracks) = &self.tracks {
            let first = tracks.partition_point(|track| track.bone < bone);
            for track in tracks[first..].iter().take_while(|track| track.bone == bone) {
                track.pose(self.start + time, &mut place);
            }
        }
        place
    }

    fn way_within(&self, figure: &Figure, time: f32) -> Rigid {
        let mut way = match figure.way {
            Some(bone) => self.way_of(self.carrier(figure, bone, time)),
            None => Rigid::IDENTITY,
        };
        way.at += self.drift * time;
        way
    }

    /// How far the movement has carried the figure after some seconds, over every round of one that
    /// loops. Before its start, a movement that does not loop has gone nowhere.
    pub fn way(&self, figure: &Figure, time: f32) -> Rigid {
        let within = self.way_within(figure, self.moment(time));
        if !self.loops || self.length == 0.0 {
            return within;
        }
        let rounds = (time / self.length).floor();
        if self.whole.turn.is_near_identity() {
            return Rigid::new(within.turn, self.whole.at * rounds + within.at);
        }
        // Turning on the way: only a few rounds are ever asked for at once.
        let one = if rounds < 0.0 { self.whole.inverse() } else { self.whole };
        (0..rounds.abs().min(64.0) as usize).fold(Rigid::IDENTITY, |way, _| way * one) * within
    }

    /// The moment of a walk after some rounds. A round starts when the first leg comes down, and is
    /// halfway through when the second one does, so that the steps of different walks fall together.
    pub fn beat(&self, rounds: f32) -> f32 {
        let (whole, part) = (rounds.floor(), rounds - rounds.floor());
        let Some([first, half]) = self.beats else { return rounds * self.length };
        let within = if part < 0.5 {
            half * part * 2.0
        } else {
            half + (self.length - half) * (part * 2.0 - 1.0)
        };
        first + whole * self.length + within
    }

    /// Whether a leg stands at a moment, and otherwise when it next comes down.
    pub fn stand(&self, leg: usize, time: f32) -> Option<Stand> {
        let time = self.moment(time);
        let stands = self.stands.get(leg)?;
        let on = |stand: &&Stand| {
            time >= stand.from && time <= stand.until
                || self.loops
                    && time + self.length >= stand.from
                    && time + self.length <= stand.until
        };
        stands.iter().find(on).copied()
    }

    /// Seconds for which a leg that stands goes on standing. One that stands to the end of a movement
    /// that does not loop is not lifted at all.
    pub fn until(&self, stand: &Stand, time: f32) -> f32 {
        let always = stand.until - stand.from >= self.length - 2e-3;
        if always || !self.loops && stand.until >= self.length - 2e-3 {
            return f32::INFINITY;
        }
        let left = stand.until - self.moment(time);
        // It may stand since the round before.
        if self.loops && left > self.length { left - self.length } else { left.max(0.0) }
    }

    /// The next time that a leg comes down, and how many seconds from now that is.
    pub fn landing(&self, leg: usize, time: f32) -> Option<(f32, Stand)> {
        let time = self.moment(time);
        let stands = self.stands.get(leg)?;
        let later = stands.iter().find(|stand| stand.from > time).map(|s| (s.from - time, *s));
        later.or_else(|| {
            let first = stands.first().filter(|_| self.loops)?;
            Some((first.from + self.length - time, *first))
        })
    }
}

/// How the way of a foot goes on, whose place after each share of the time is known.
fn comes(place: impl Fn(f32) -> Vec3) -> Curve {
    let (from, to) = (place(0.0), place(1.0));
    let way = Vec3::new(to.x - from.x, to.y - from.y, 0.0);
    if !(way.length() > 0.02 && way.is_finite()) {
        return Curve::default();
    }
    let mut out = Curve([0.0; PIECES + 1]);
    for n in 1..PIECES {
        let gone = (place(n as f32 / PIECES as f32) - from).dot(way) / way.length_squared();
        out.0[n] = if gone.is_finite() { gone.clamp(out.0[n - 1], 1.0) } else { out.0[n - 1] };
    }
    out.0[PIECES] = 1.0;
    out
}

/// Where the bones above another are.
fn above(figure: &Figure, bone: usize, local: &[Rigid]) -> Rigid {
    let mut place = Rigid::IDENTITY;
    let mut at = figure.bones[bone].parent;
    while let Some(bone) = at {
        place = local[bone] * place;
        at = figure.bones[bone].parent;
    }
    place
}

/// Whether the scale that a track gives is the one the bone has at rest.
fn still(figure: &Figure, clip: &Clip, track: &wse3_model::Track) -> bool {
    let bone = &figure.bones[figure.of_node[track.node]];
    let even = bone.parent.is_none_or(|parent| figure.bones[parent].even);
    let rest = figure.model.nodes[track.node].rest.scale;
    let same = |scale: Vec3| (scale - rest).abs().max_element() <= 1e-3 * rest.abs().max_element();
    even && track.scale.as_ref().is_some_and(|scale| match scale {
        Vector::Whole(curve) => curve.values.iter().all(|v| same(*v)),
        Vector::Axes(_) => [clip.start, (clip.start + clip.end) * 0.5, clip.end]
            .iter()
            .all(|t| scale.at(*t).is_none_or(same)),
    })
}

/// Times within a movement, in order and apart from each other. In a movement that loops, one that
/// ends with it and one that starts with it become one.
fn tidy(mut times: Vec<[f32; 2]>, length: f32, loops: bool) -> Vec<[f32; 2]> {
    if length == 0.0 {
        return if times.is_empty() { times } else { vec![[0.0, 0.0]] };
    }
    times.iter_mut().for_each(|t| *t = t.map(|t| t.clamp(0.0, length)));
    times.retain(|[from, until]| until > from);
    times.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f32; 2]> = vec![];
    for time in times {
        match out.last_mut() {
            Some(last) if time[0] <= last[1] + 1e-3 => last[1] = last[1].max(time[1]),
            _ => out.push(time),
        }
    }
    if loops && out.len() > 1 && out[0][0] < 1e-3 && out[out.len() - 1][1] > length - 2e-3 {
        let first = out.remove(0);
        if let Some(last) = out.last_mut() {
            last[1] = length + first[1];
        }
    }
    out
}

/// Where the balls of the feet are throughout a movement, seen from where it has got to.
struct Feet {
    every: f32,
    /// For each leg, one place for each look.
    balls: Vec<Vec<Vec3>>,
    low: f32,
}

impl Feet {
    fn watch(figure: &Figure, movement: &Movement) -> Self {
        let bones = figure.bones.len() * figure.model.clips.len();
        let most = (MOST_LOOKED / bones.max(1)).clamp(1, MOST_LOOKS);
        let looks = ((movement.length / LOOK).ceil() as usize).clamp(1, most);
        let every = movement.length / looks as f32;
        let mut balls = vec![Vec::with_capacity(looks + 1); figure.legs.len()];
        let (mut local, mut world) = (vec![], vec![]);
        if !figure.legs.is_empty() {
            for look in 0..=looks {
                movement.sample(
                    figure,
                    (look as f32 * every).min(movement.length * 0.99999),
                    &mut local,
                );
                figure.solve(Rigid::IDENTITY, &local, &mut world);
                for (leg, balls) in figure.legs.iter().zip(&mut balls) {
                    balls.push(world[leg.ball].at);
                }
            }
        }
        let low = balls.iter().flatten().map(|p| p.z).fold(f32::MAX, f32::min);
        Self { every, balls, low }
    }

    fn ball(&self, leg: usize, time: f32) -> Vec3 {
        let balls = &self.balls[leg];
        let at = if self.every > 0.0 { time / self.every } else { 0.0 };
        let n = (at as usize).min(balls.len() - 1);
        balls[n].lerp(balls[(n + 1).min(balls.len() - 1)], (at - n as f32).clamp(0.0, 1.0))
    }

    /// Ways of a foot from look to look while it is near the ground, over the ground.
    fn low_speeds(&self) -> impl Iterator<Item = Vec3> + '_ {
        let near = self.low + 0.02;
        self.balls.iter().flat_map(|balls| balls.windows(2)).filter_map(move |pair| {
            let speed = (pair[1] - pair[0]) / self.every;
            (pair[0].z < near && pair[1].z < near).then_some(Vec3::new(speed.x, speed.y, 0.0))
        })
    }

    /// The speed of the feet while they are on the ground, seen from the figure: that of the middle
    /// one in each direction. Nothing if they hardly move.
    fn speed(&self) -> Vec3 {
        if self.every == 0.0 {
            return Vec3::ZERO;
        }
        let speeds: Vec<Vec3> = self.low_speeds().collect();
        let middle = |axis: usize| {
            let mut all: Vec<f32> = speeds.iter().map(|v| v[axis]).collect();
            all.sort_by(f32::total_cmp);
            all.get(all.len() / 2).copied().unwrap_or(0.0)
        };
        let speed = Vec3::new(middle(0), middle(1), 0.0);
        if speed.length() > 0.2 && speed.is_finite() { speed } else { Vec3::ZERO }
    }

    /// When each foot is near the ground and goes as the ground does.
    fn stands(&self, figure: &Figure, drift: Vec3) -> Vec<Vec<[f32; 2]>> {
        let near = self.low + 0.03 * figure.height.min(2.0);
        let most = 0.3 + 0.3 * drift.length();
        let of = |balls: &Vec<Vec3>| {
            if self.every == 0.0 {
                return vec![[0.0, 0.0]];
            }
            let mut out: Vec<[f32; 2]> = vec![];
            for (n, pair) in balls.windows(2).enumerate() {
                let speed = (pair[1] - pair[0]) / self.every + drift;
                if pair[0].z < near && pair[1].z < near && speed.length() < most {
                    let (from, until) = (n as f32 * self.every, (n + 1) as f32 * self.every);
                    match out.last_mut() {
                        Some(last) if last[1] >= from - self.every * 1.5 => last[1] = until,
                        _ => out.push([from, until]),
                    }
                }
            }
            // A touch in passing is none.
            out.retain(|[from, until]| until - from > 0.05);
            out
        };
        self.balls.iter().map(of).collect()
    }
}
