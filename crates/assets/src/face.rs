//! What the numbers of a face mean: which hair and skin, how old, and how far the shape is from the usual one.

use crate::tables::{Face, FaceKey, Skin};
use std::sync::Arc;

/// Keys of the shape in one number, three bits each.
const KEYS: usize = 21;
const LAST_KEY: f32 = 7.0;
/// The largest number of all other parts, which have six bits.
const MOST: u64 = 0x3f;

/// How far a mesh with frames goes towards each of them, by their times.
pub type Shape = Arc<[(i32, f32)]>;

/// The four numbers of a face, of which `troops.txt` has two for each troop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FaceCode(pub [u64; 4]);

impl FaceCode {
    fn part(self, at: u32) -> usize {
        (self.0[0] >> at & MOST) as usize
    }

    /// The mesh of the hair. With 0 there is none.
    pub fn hair(self, skin: &Skin) -> Option<&str> {
        skin.hair.get(self.part(0).checked_sub(1)?).map(String::as_str)
    }

    /// The mesh of the beard and its material.
    pub fn beard(self, skin: &Skin) -> Option<(&str, &str)> {
        let mesh = skin.beards.get(self.part(6).checked_sub(1)?)?;
        let (hair, _) = self.hair_look(skin)?;
        // Beards have a material for each one of hair.
        let at = skin.hair_materials.iter().position(|known| known == hair);
        Some((mesh, skin.beard_materials.get(at.unwrap_or(0))?))
    }

    /// The skin of the face. A number that is too large means the last one.
    pub fn face(self, skin: &Skin) -> Option<&Face> {
        skin.faces.get(self.part(12)).or(skin.faces.last())
    }

    /// The material of the hair, and its colour as 0xAARRGGBB, which goes through those of the face.
    pub fn hair_look(self, skin: &Skin) -> Option<(&str, u32)> {
        let face = self.face(skin)?;
        let material = face.hair.get(self.part(18)).or(face.hair.first())?;
        let share = self.part(24) as f32 / MOST as f32;
        let along = share * face.hair_colors.len().saturating_sub(1) as f32;
        let color = |at: f32| face.hair_colors.get(at as usize).copied().unwrap_or(u32::MAX);
        let (low, high) = (color(along.floor()), color(along.ceil()));
        let mix = |shift: u32| {
            let [low, high] = [low, high].map(|color| (color >> shift & 0xff) as f32);
            ((low + (high - low) * along.fract()).round() as u32) << shift
        };
        Some((material, 0xff << 24 | mix(16) | mix(8) | mix(0)))
    }

    /// How old it is, from 0 to 1.
    pub fn age(self) -> f32 {
        self.part(30) as f32 / MOST as f32
    }

    /// How far the head goes towards each of its frames.
    pub fn shape(self, skin: &Skin) -> Shape {
        let share = |(at, key): (usize, &FaceKey)| {
            let number = self.0.get(at / KEYS + 1).copied().unwrap_or(0);
            let value = (number >> (at % KEYS * 3) & 7) as f32 / LAST_KEY;
            (key.time, key.ends[0] + (key.ends[1] - key.ends[0]) * value)
        };
        skin.keys.iter().enumerate().map(share).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin() -> Skin {
        let face = Face {
            material: "young".into(),
            color: 0xffff_ffff,
            hair: vec!["hair_red".into()],
            hair_colors: vec![0xff00_0000, 0xff80_4020],
        };
        let key = |time, ends| FaceKey { time, ends };
        Skin {
            hair: vec!["short".into(), "long".into()],
            beards: vec!["full".into()],
            hair_materials: vec!["hair_blonde".into(), "hair_red".into()],
            beard_materials: vec!["beard_blonde".into(), "beard_red".into()],
            keys: vec![key(20, [0.7, -0.7]), key(260, [0.0, 1.4])],
            faces: vec![face],
            ..Skin::default()
        }
    }

    #[test]
    fn numbers_choose_hair_skin_and_age() {
        let skin = skin();
        let code = FaceCode([2 | 1 << 6 | 63 << 24 | 63 << 30, 0, 0, 0]);
        assert_eq!(code.hair(&skin), Some("long"));
        assert_eq!(code.beard(&skin), Some(("full", "beard_red")));
        assert_eq!(code.hair_look(&skin), Some(("hair_red", 0xff80_4020)));
        assert_eq!(code.age(), 1.0);
        let bald = FaceCode::default();
        assert_eq!((bald.hair(&skin), bald.beard(&skin)), (None, None));
    }

    #[test]
    fn keys_move_the_head_from_one_end_to_the_other() {
        let shape = |keys| FaceCode([0, keys, 0, 0]).shape(&skin());
        assert_eq!(shape(0)[..], [(20, 0.7), (260, 0.0)]);
        assert_eq!(shape(7 | 7 << 3)[..], [(20, -0.7), (260, 1.4)]);
    }
}
