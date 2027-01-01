//! What a tableau has on it: a small scene that a script puts together, and that is seen on a part of a screen or
//! on a thing in the game.

use crate::{Color, Place};
use std::{collections::BTreeMap, sync::Arc};

/// A place and the directions of right, front and up, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub at: [f32; 3],
    pub axes: [[f32; 3]; 3],
}

impl Default for Stand {
    fn default() -> Self {
        Self { at: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
    }
}

/// A camera. It looks down its own Z, with Y up in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub stand: Stand,
    /// Without it, all things are as large as they are, however far away.
    pub perspective: bool,
    /// How much it sees across and up, in metres. With perspective, that is at `near`.
    pub sees: [f32; 2],
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub stand: Stand,
    pub color: [f32; 3],
    /// It shines everywhere in one direction, and otherwise from its place.
    pub sun: bool,
}

/// An item that somebody has on a tableau.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    /// Its name in `item_kinds1.txt`.
    pub item: String,
    /// The tableau that is on it, and its value.
    pub tableau: Option<(i64, i64)>,
}

/// A movement in `actions.txt`, of which the first moment is seen.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Number(i64),
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Painted {
    /// A mesh by its number in the module.
    Mesh {
        mesh: i64,
        stand: Stand,
        scale: [f32; 3],
        alpha: f32,
        color: Option<[u8; 3]>,
    },
    /// Another tableau, on the mesh that belongs to it.
    Tableau {
        tableau: i64,
        value: i64,
        stand: Stand,
    },
    Person {
        stand: Stand,
        /// The number of the skin in `skins.txt`.
        skin: usize,
        /// The key of the face.
        face: [u64; 4],
        /// What is worn and held.
        items: Vec<Worn>,
        action: Action,
    },
    Horse {
        item: String,
        stand: Stand,
        action: Action,
    },
    /// An icon of the map, by the name of its mesh.
    Icon {
        mesh: String,
        stand: Stand,
    },
    /// An item by itself, as a window shows it. It fills the picture.
    Item {
        /// Its name in `item_kinds1.txt`, and its modifier by `imod_`.
        item: String,
        modifier: i64,
        stand: Stand,
        /// The tableau that is on it, and its value.
        tableau: Option<(i64, i64)>,
        /// Meshes that scripts have added to its own, each with another material if it has one.
        more: Vec<(String, Option<String>)>,
        /// Other materials for one of its meshes, or for all of them.
        materials: Vec<(Option<usize>, String)>,
    },
}

impl Painted {
    pub fn stand(&self) -> &Stand {
        match self {
            Self::Mesh { stand, .. }
            | Self::Tableau { stand, .. }
            | Self::Person { stand, .. }
            | Self::Horse { stand, .. }
            | Self::Icon { stand, .. }
            | Self::Item { stand, .. } => stand,
        }
    }
}

/// Tableaus by their numbers and values.
pub type Paintings = BTreeMap<(i64, i64), Arc<Painting>>;

/// Somebody whom a part of a screen shows, seen by a camera of its own. He stands at the origin and looks along +Y. It
/// can also be an item, which fills the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The number of the troop.
    pub person: i64,
    /// The number of an item, and its modifier.
    pub item: Option<[i64; 2]>,
    pub lens: Lens,
    pub ambient: [f32; 3],
    pub sun: Lamp,
    /// The name of a movement in `actions.txt`.
    pub action: String,
    /// Places whose things he leaves out, by `af_override_` in `header_mission_templates.py`.
    pub left_out: i64,
}

/// A tableau with one value, as its script has left it.
#[derive(Clone, Debug, PartialEq)]
pub struct Painting {
    /// Width and height in points.
    pub size: [u32; 2],
    /// The material that things get their look from when they wear it.
    pub material: String,
    /// The corners of the mesh that belongs to it, in thousandths of a metre: on a screen these are units.
    pub corners: [Place; 2],
    pub background: Color,
    pub ambient: [f32; 3],
    /// Only where something is counts, and not what it looks like.
    pub mask: bool,
    pub lens: Lens,
    pub lamps: Vec<Lamp>,
    pub things: Vec<Painted>,
}

impl Painting {
    /// Whether it shows an item by itself.
    pub fn is_item(&self) -> bool {
        matches!(&self.things[..], [Painted::Item { .. }])
    }

    /// Tableaus that are on this one, or on what people there wear.
    pub fn others(&self) -> impl Iterator<Item = (i64, i64)> {
        self.things.iter().flat_map(|thing| {
            let (own, items) = match thing {
                Painted::Tableau { tableau, value, .. } => (Some((*tableau, *value)), &[][..]),
                Painted::Person { items, .. } => (None, &items[..]),
                Painted::Item { tableau, .. } => (*tableau, &[][..]),
                _ => (None, &[][..]),
            };
            own.into_iter().chain(items.iter().filter_map(|worn| worn.tableau))
        })
    }
}
