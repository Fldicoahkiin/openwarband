//! What one scene has and another has not, as commands that lead from the first to the second.

use crate::{
    Command, Ground, Height, Names, ObjectId, Spot, Turn, What,
    command::{Cells, Target},
};
use openwarband_assets::{GroundPaint, LayerId, Object, ObjectKind, Record, SceneDocument, Values};
use openwarband_words::{Words, say};
use std::collections::HashMap;

/// The way from one scene to another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    /// Numbers of objects are those of the first file.
    pub commands: Vec<Command>,
    /// Differences that no command can make.
    pub left: Vec<Words>,
}

/// Everything about an object that a scene can say, bit by bit.
#[derive(PartialEq, Eq, Hash)]
struct Content<'a>(ObjectKind, &'a str, [u32; 2], [u32; 15]);

fn content(object: &Object) -> Content<'_> {
    let Object { kind, name, axes, position, scale, entry, variation, .. } = object;
    let numbers = axes.as_flattened().iter().chain(position).chain(scale);
    let mut bits = [0; 15];
    bits.iter_mut().zip(numbers).for_each(|(bits, number)| *bits = number.to_bits());
    Content(*kind, name, [*entry, *variation], bits)
}

/// What makes two objects the same one that has only been moved or changed a little.
fn identity(object: &Object) -> (ObjectKind, &str, u32) {
    let number = match object.kind {
        ObjectKind::Entry => object.entry,
        ObjectKind::Passage => object.variation,
        _ => 0,
    };
    (object.kind, &object.name, number)
}

/// The longest run of pairs that goes up on both sides. The pairs come in the order of the first.
fn rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // The last pair of the best run of each length, and the pair before each.
    let mut ends: Vec<usize> = vec![];
    let mut before: Vec<Option<usize>> = vec![None; pairs.len()];
    for (i, pair) in pairs.iter().enumerate() {
        let length = ends.partition_point(|&end| pairs[end].1 < pair.1);
        before[i] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length == ends.len() { ends.push(i) } else { ends[length] = i }
    }
    let mut run = vec![];
    let mut at = ends.last().copied();
    while let Some(i) = at {
        run.push(pairs[i]);
        at = before[i];
    }
    run.reverse();
    run
}

/// Objects of two lists that go together, in the order of both.
fn pairs(a: &[&Object], b: &[&Object]) -> Vec<(usize, usize)> {
    /// Larger gaps than this between objects that stayed the same are taken as they come.
    const MOST: usize = 4_000_000;
    if a.len() * b.len() > MOST {
        let mut from = 0;
        let mut found = vec![];
        for (i, one) in a.iter().enumerate() {
            let other = b[from..].iter().position(|other| identity(one) == identity(other));
            if let Some(step) = other {
                found.push((i, from + step));
                from += step + 1;
            }
        }
        return found;
    }
    // The most pairs that the rests of both lists can have.
    let width = b.len() + 1;
    let mut most = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            most[i * width + j] = if identity(a[i]) == identity(b[j]) {
                most[(i + 1) * width + j + 1] + 1
            } else {
                most[(i + 1) * width + j].max(most[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut found = vec![];
    while i < a.len() && j < b.len() {
        if identity(a[i]) == identity(b[j]) {
            found.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if most[(i + 1) * width + j] >= most[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    found
}

/// Says in commands what leads from scene `a` to scene `b`.
///
/// Numbers of the tables and words without a meaning are not looked at.
pub fn diff(a: &SceneDocument, b: &SceneDocument, names: &Names) -> Diff {
    let mut diff = Diff::default();
    if a.version() != b.version() {
        if (2..4).contains(&a.version()) && b.version() == 4 {
            diff.commands.push(Command::Upgrade);
        } else {
            let (one, other) = (a.version(), b.version());
            diff.left.push(say!(
                "the files have versions {one} and {other}",
                "两个文件的版本是 {one} 和 {other}"
            ));
        }
    }
    diff.objects(a, b, names);
    match (&a.ground, &b.ground) {
        (Some(a), Some(b)) if [a.columns, a.rows] == [b.columns, b.rows] => diff.ground(a, b),
        (None, None) => {}
        (one, other) => {
            let size = |ground: &Option<GroundPaint>| match ground {
                Some(ground) => format!("{} × {}", ground.columns, ground.rows),
                None => "0".into(),
            };
            let (one, other) = (size(one), size(other));
            diff.left.push(say!(
                "the grounds have {one} and {other} corners",
                "两边的地面有 {one} 和 {other} 个角"
            ));
        }
    }
    if !a.same_walk_mesh(b) {
        diff.left.push(say!(
            "soldiers can walk elsewhere: the mesh for that differs",
            "士兵能走的地方不同：寻路网格不一样"
        ));
    }
    diff
}

impl Diff {
    fn objects(&mut self, a: &SceneDocument, b: &SceneDocument, names: &Names) {
        let list = |document: &SceneDocument| -> Vec<Object> {
            document.objects.iter().map(|record: &Record| record.object().clone()).collect()
        };
        let (a, b) = (list(a), list(b));
        // Objects that are the same on both sides and nowhere else hold everything together.
        let places = |objects: &'_ [Object]| {
            let mut places: HashMap<_, Option<usize>> = HashMap::new();
            for (i, object) in objects.iter().enumerate() {
                let bits = content(object);
                let key = (bits.0, bits.1.to_owned(), bits.2, bits.3);
                places.entry(key).and_modify(|place| *place = None).or_insert(Some(i));
            }
            places
        };
        let (ones, others) = (places(&a), places(&b));
        let mut same: Vec<(usize, usize)> = ones
            .iter()
            .filter_map(|(key, place)| Some(((*place)?, (*others.get(key)?)?)))
            .collect();
        same.sort_unstable();
        let mut held = rising(&same);
        held.push((a.len(), b.len()));

        let mut next = a.len() as u32;
        let (mut i, mut j) = (0, 0);
        for (to_i, to_j) in held {
            let (from_a, from_b): (Vec<&Object>, Vec<&Object>) =
                (a[i..to_i].iter().collect(), b[j..to_j].iter().collect());
            let mut both = pairs(&from_a, &from_b);
            both.push((from_a.len(), from_b.len()));
            let (mut x, mut y) = (0, 0);
            for (to_x, to_y) in both {
                for (gone, object) in from_a.iter().enumerate().take(to_x).skip(x) {
                    self.commands.push(Command::Delete { object: target(i + gone, object, names) });
                }
                // New ones go before the next one that stays.
                let follower = i + to_x;
                let before = (follower < a.len()).then_some(ObjectId(follower as u32));
                for new in &from_b[y..to_y] {
                    self.commands.push(place(new, names, ObjectId(next), before));
                    next += 1;
                }
                if to_x < from_a.len() {
                    self.change(i + to_x, from_a[to_x], from_b[to_y], names);
                }
                (x, y) = (to_x + 1, to_y + 1);
            }
            (i, j) = (to_i + 1, to_j + 1);
        }
    }

    fn change(&mut self, at: usize, a: &Object, b: &Object, names: &Names) {
        let object = || target(at, a, names);
        let differ =
            |a: &[f32], b: &[f32]| a.iter().zip(b).any(|(a, b)| a.to_bits() != b.to_bits());
        if differ(&a.position, &b.position) {
            let [x, y, z] = b.position;
            self.commands
                .push(Command::Move { object: object(), to: Spot { x, y, z: Height::At(z) } });
        }
        if differ(a.axes.as_flattened(), b.axes.as_flattened()) {
            self.commands.push(Command::Turn { object: object(), to: Turn::exactly(b.axes) });
        }
        if differ(&a.scale, &b.scale) {
            self.commands.push(Command::Scale { object: object(), to: b.scale });
        }
        let var = |a: u32, b: u32| (a != b).then_some(b);
        let vars = [var(a.entry, b.entry), var(a.variation, b.variation)];
        if vars != [None; 2] {
            self.commands.push(Command::Set { object: object(), vars });
        }
    }

    fn ground(&mut self, a: &GroundPaint, b: &GroundPaint) {
        let corners = a.columns * a.rows;
        let name = |id: LayerId, name: &str| match id {
            LayerId::Heights => Ground::Heights,
            LayerId::Colors => Ground::Colors,
            LayerId::Ground(_) => Ground::Kind(name.to_owned()),
        };
        let find = |ground: &GroundPaint, wanted: &Ground| {
            let mut layers = ground.layers().iter();
            layers
                .find(|layer| name(layer.id(), layer.name()) == *wanted)
                .map(|l| l.values().clone())
        };
        let mut layers: Vec<Ground> = vec![];
        for layer in b.layers().iter().chain(a.layers()) {
            let layer = name(layer.id(), layer.name());
            if !layers.contains(&layer) {
                layers.push(layer);
            }
        }
        for layer in layers {
            let empty = |values: &Values| match values {
                Values::Shares(_) => Values::Shares(vec![0; corners].into()),
                Values::Heights(_) => Values::Heights(vec![0.0; corners].into()),
                Values::Colors(_) => Values::Colors(vec![0; corners].into()),
            };
            let (one, other) = match (find(a, &layer), find(b, &layer)) {
                (Some(one), Some(other)) => (one, other),
                (Some(one), None) => (one.clone(), empty(&one)),
                (None, Some(other)) => (empty(&other), other),
                (None, None) => continue,
            };
            let columns = a.columns;
            match (&one, &other) {
                (Values::Shares(a), Values::Shares(b)) => {
                    self.cells(&layer, columns, a, b, |a, b| a == b, Cells::Shares);
                }
                (Values::Heights(a), Values::Heights(b)) => {
                    let same = |a: &f32, b: &f32| a.to_bits() == b.to_bits();
                    self.cells(&layer, columns, a, b, same, Cells::Heights);
                }
                (Values::Colors(a), Values::Colors(b)) => {
                    self.cells(&layer, columns, a, b, |a, b| a == b, Cells::Colors);
                }
                _ => {}
            }
        }
    }

    /// Lines with the values of `b` wherever they are others than in `a`.
    fn cells<T: Copy>(
        &mut self,
        layer: &Ground,
        columns: usize,
        a: &[T],
        b: &[T],
        same: impl Fn(&T, &T) -> bool,
        cells: impl Fn(Vec<T>) -> Cells,
    ) {
        /// Two parts of a row with no more than this between them are one line.
        const NEAR: usize = 4;
        for (row, (a, b)) in a.chunks(columns).zip(b.chunks(columns)).enumerate() {
            let mut parts: Vec<[usize; 2]> = vec![];
            for column in (0..columns).filter(|&column| !same(&a[column], &b[column])) {
                match parts.last_mut() {
                    Some([_, end]) if column - *end <= NEAR => *end = column + 1,
                    _ => parts.push([column, column + 1]),
                }
            }
            for [from, to] in parts {
                self.commands.push(Command::Cells {
                    layer: layer.clone(),
                    column: from as u32,
                    row: row as u32,
                    values: cells(b[from..to].to_vec()),
                });
            }
        }
    }
}

fn target(at: usize, object: &Object, names: &Names) -> Target {
    Target { id: ObjectId(at as u32), name: Some(names.what(object).to_string()) }
}

fn place(object: &Object, names: &Names, id: ObjectId, before: Option<ObjectId>) -> Command {
    let what = names.what(object);
    let vars = match what {
        What::Entry(_) => [0, object.variation],
        What::Passage(_) => [object.entry, 0],
        What::Named(..) => [object.entry, object.variation],
    };
    let [x, y, z] = object.position;
    let at = Spot { x, y, z: Height::At(z) };
    let turn = Turn::exactly(object.axes);
    Command::Place { what, at, turn, scale: object.scale, vars, id: Some(id), before }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_rising_run_is_found() {
        let pairs = [(0, 5), (1, 0), (2, 1), (3, 9), (4, 2), (5, 3)];
        assert_eq!(rising(&pairs), [(1, 0), (2, 1), (4, 2), (5, 3)]);
        assert_eq!(rising(&[]), []);
    }
}
