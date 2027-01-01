//! Faces, as numbers and as the text that scripts and the console know: 64 hexadecimal digits.

use crate::{
    machine::{Does, Given, Machine},
    shown::or,
    state::Kind,
};
use openwarband_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Face(pub [u64; 4]);

/// Part of the first number of a face: where it begins, six bits each.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    Hair = 0,
    Beard = 6,
    Skin = 12,
    HairTexture = 18,
    HairColor = 24,
    Age = 30,
    SkinColor = 36,
}

const SIX_BITS: u64 = 0x3f;
/// Hexadecimal digits of a face.
const DIGITS: usize = 64;
/// How many parts the first number has.
const PARTS: u32 = 7;

/// The second and the third number have room for so many keys of the shape each, three bits for every one. Nothing uses the
/// fourth.
const KEYS: usize = 21;

impl Face {
    /// Reads the text, with or without `0x` before it. One that is no face is none.
    pub fn read(text: &str) -> Option<Self> {
        let digits = text.trim().trim_start_matches("0x");
        if digits.len() != DIGITS || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let number = |at: usize| u64::from_str_radix(&digits[at * 16..at * 16 + 16], 16).ok();
        Some(Self([number(0)?, number(1)?, number(2)?, number(3)?]))
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|number| format!("{number:016x}")).collect()
    }

    fn part(&self, part: Part) -> i64 {
        ((self.0[0] >> part as u32) & SIX_BITS) as i64
    }

    fn set_part(&mut self, part: Part, value: i64) {
        let at = part as u32;
        self.0[0] = (self.0[0] & !(SIX_BITS << at)) | ((value as u64 & SIX_BITS) << at);
    }

    /// One of the faces that lie between two, each part and each key of it for itself. The same number gives the same
    /// face.
    pub fn between(self, other: Self, choice: u32) -> Self {
        let mut mixed = u64::from(choice).wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut pick = |a: u64, b: u64| {
            mixed = (mixed ^ (mixed >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9).rotate_left(31);
            a.min(b) + (mixed >> 33) % (a.abs_diff(b) + 1)
        };
        let mut face = [0; 4];
        for (at, number) in face.iter_mut().enumerate() {
            // The first number has parts of six bits, and the others keys of three.
            let (bits, count) = if at == 0 { (6, PARTS) } else { (3, KEYS as u32) };
            for n in 0..count {
                let [a, b] =
                    [self.0[at], other.0[at]].map(|all| all >> (n * bits) & ((1 << bits) - 1));
                *number |= pick(a, b) << (n * bits);
            }
        }
        Self(face)
    }

    /// Where a key of the shape stands: which number, and how far up.
    fn key(at: i64) -> Option<(usize, u32)> {
        let at = usize::try_from(at).ok().filter(|at| *at < KEYS * 2)?;
        Some((at / KEYS + 1, (at % KEYS * 3) as u32))
    }
}

impl Machine {
    /// The face of somebody of a troop. Heroes have their own, and all others one between the two of their troop.
    pub fn face_of(&self, troop: i64, dna: u32) -> Face {
        let Some(troop) = self.state.campaign.troop(troop) else { return Face::default() };
        let [first, second] = troop.faces;
        if troop.is_hero() { first } else { first.between(second, dna) }
    }

    /// Gives heroes who are to have any face one of those between their two.
    pub(crate) fn choose_faces(&mut self) {
        for troop in 0..self.state.campaign.troops.len() {
            let known = &self.state.campaign.troops[troop];
            if known.is_hero() && known.flags & ANY_FACE != 0 {
                let choice = self.state.random_between(0, 1 << 31) as u32;
                let faces = &mut self.state.campaign.troops[troop].faces;
                faces[0] = faces[0].between(faces[1], choice);
            }
        }
    }
}

/// `tf_randomize_face` in `header_troops.py`.
const ANY_FACE: i64 = 0x8000;

/// The face in the text register that a value names.
pub(crate) fn face(m: &mut Machine, v: Given, at: usize) -> Option<Face> {
    let text = m.known_text(v, at)?;
    let face = Face::read(&text);
    if face.is_none() {
        let start: String = text.chars().take(20).collect();
        m.wrong(say!(
            "{start:?} is no face; one has 64 hexadecimal digits",
            "{start:?} 不是脸部代码；要有 64 个十六进制数字"
        ));
    }
    face
}

fn get(m: &mut Machine, v: Given, part: Part) -> bool {
    if let Some(face) = face(m, v, 1) {
        m.put(v, 0, face.part(part));
    }
    true
}

/// Changes the face in a register.
fn change(m: &mut Machine, v: Given, how: impl FnOnce(&mut Face)) -> bool {
    if let Some(mut face) = face(m, v, 0) {
        how(&mut face);
        m.put_text(v, 0, face.text());
    }
    true
}

fn set(m: &mut Machine, v: Given, part: Part) -> bool {
    let value = m.get(v, 1);
    change(m, v, |face| face.set_part(part, value))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("str_store_troop_face_keys", |m, v| {
        let other = usize::from(or(m, v, 2, 0) != 0);
        let face = m.state.campaign.troop(m.get(v, 1)).map(|troop| troop.faces[other]);
        m.put_text(v, 0, face.unwrap_or_default().text());
        true
    }),
    ("troop_set_face_keys", |m, v| {
        let (troop, other) = (m.get(v, 0), usize::from(or(m, v, 2, 0) != 0));
        if m.has(Kind::Troop, v, 0)
            && let Some(face) = face(m, v, 1)
            && let Some(troop) = m.state.campaign.troop_mut(troop)
        {
            troop.faces[other] = face;
        }
        true
    }),
    // The player has only one face so far, whatever he plays.
    ("troop_set_face_key_from_current_profile", |m, v| {
        let face = m.state.campaign.troop(0).map(|player| player.faces[0]);
        let troop = m.get(v, 0);
        if let (Some(face), Some(troop)) = (face, m.state.campaign.troop_mut(troop)) {
            troop.faces[0] = face;
        }
        true
    }),
    ("str_store_multiplayer_profile_face_keys", |m, v| {
        let face = m.state.campaign.troop(0).map(|player| player.faces[0]);
        // There is one profile.
        if m.get(v, 1) == 0 || m.known_register(v, 0).is_none() {
            m.put_text(v, 0, face.unwrap_or_default().text());
        }
        true
    }),
    ("face_keys_get_hair", |m, v| get(m, v, Part::Hair)),
    ("face_keys_set_hair", |m, v| set(m, v, Part::Hair)),
    ("face_keys_get_beard", |m, v| get(m, v, Part::Beard)),
    ("face_keys_set_beard", |m, v| set(m, v, Part::Beard)),
    ("face_keys_get_face_texture", |m, v| get(m, v, Part::Skin)),
    ("face_keys_set_face_texture", |m, v| set(m, v, Part::Skin)),
    ("face_keys_get_hair_texture", |m, v| get(m, v, Part::HairTexture)),
    ("face_keys_set_hair_texture", |m, v| set(m, v, Part::HairTexture)),
    ("face_keys_get_hair_color", |m, v| get(m, v, Part::HairColor)),
    ("face_keys_set_hair_color", |m, v| set(m, v, Part::HairColor)),
    ("face_keys_get_age", |m, v| get(m, v, Part::Age)),
    ("face_keys_set_age", |m, v| set(m, v, Part::Age)),
    ("face_keys_get_skin_color", |m, v| get(m, v, Part::SkinColor)),
    ("face_keys_set_skin_color", |m, v| set(m, v, Part::SkinColor)),
    ("face_keys_get_morph_key", |m, v| {
        let place = Face::key(m.get(v, 2));
        if let (Some(face), Some((number, at))) = (face(m, v, 1), place) {
            m.put(v, 0, ((face.0[number] >> at) & 7) as i64);
        }
        true
    }),
    ("face_keys_set_morph_key", |m, v| {
        let (place, value) = (Face::key(m.get(v, 1)), m.get(v, 2) as u64 & 7);
        change(m, v, |face| {
            if let Some((number, at)) = place {
                face.0[number] = (face.0[number] & !(7 << at)) | (value << at);
            }
        })
    }),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_face_between_two_has_each_part_from_one_to_the_other() {
        // Hair from 2 to 5 and age from 10 to 40, and the first key from 7 down to 3.
        let ends = [Face([2 | 10 << 30, 7, 0, 0]), Face([5 | 40 << 30, 3, 0, 0])];
        let faces: Vec<_> = (0..200).map(|choice| ends[0].between(ends[1], choice)).collect();
        let hair: BTreeSet<_> = faces.iter().map(|face| face.part(Part::Hair)).collect();
        assert_eq!(hair.into_iter().collect::<Vec<_>>(), [2, 3, 4, 5]);
        assert!(faces.iter().all(|face| (10..=40).contains(&face.part(Part::Age))));
        assert!(
            faces.iter().all(|face| (3..=7).contains(&face.0[1]) && face.part(Part::Beard) == 0)
        );
        assert_eq!(faces[7], ends[0].between(ends[1], 7));
    }
}
