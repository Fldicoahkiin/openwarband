//! Which meshes make up a person wearing a set of items, and what they hang from.
//!
//! The rules are adapted from OpenBRF Studio (MIT), see THIRD_PARTY.md.

use crate::{
    FaceCode, Library, Located, Result, Shape,
    carried::hangs,
    tables::{Attachment, Item, ItemKind, Skin},
};
use glam::Affine3A;

// Item flags of the module system that decide which parts of the body stay visible.
/// The boots belong to the armor.
const REPLACES_SHOES: u64 = 1 << 23;
/// On something for the head.
const LEAVES_HAIR: u64 = 1 << 24;
const COVERS_HEAD: u64 = 1 << 31;
const COVERS_BEARD: u64 = 1 << 36;
const SHOWS_BODY: u64 = 1 << 40;

/// Frames of a sheath that count.
const MOST_LEFT: usize = 16;

/// Vertex animation time at which a hand is closed around a grip.
const GRIP: i32 = 20;

#[derive(Clone)]
pub struct Part<'a> {
    pub mesh: Located<'a>,
    /// Bone that carries the mesh. Without one the mesh is skinned.
    pub bone: Option<&'static str>,
    /// Where it is as seen from that bone.
    pub offset: Affine3A,
    /// Frame of the mesh's vertex animation.
    pub frame: Option<i32>,
    /// How far it goes towards other frames.
    pub shape: Option<Shape>,
    /// Half a mesh, to be completed by its mirror image.
    pub mirror: bool,
    /// Material to use in place of the mesh's own.
    pub material: Option<String>,
    /// 0xAARRGGBB
    pub color: u32,
}

impl<'a> Part<'a> {
    /// A mesh by itself, as its file has it.
    pub fn plain(mesh: Located<'a>) -> Self {
        Self {
            mesh,
            bone: None,
            offset: Affine3A::IDENTITY,
            frame: None,
            shape: None,
            mirror: false,
            material: None,
            color: u32::MAX,
        }
    }
}

/// When something is to be seen. Without a condition, always.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct When {
    /// Only as long as somebody holds its item, or only as long as he does not.
    pub held: Option<bool>,
    /// Only as long as so many are left of it, at least and at most.
    pub left: Option<[i32; 2]>,
}

impl When {
    pub fn is_now(&self, held: bool, left: i32) -> bool {
        self.held.is_none_or(|own| own == held)
            && self.left.is_none_or(|[least, most]| (least..=most).contains(&left))
    }
}

/// Something worn or held, or a part of the body.
pub struct Piece<'a> {
    /// The name of its mesh.
    pub name: String,
    /// Levels of detail by number, from 0 for the finest to 4. Some are missing. One of them is drawn.
    pub levels: Vec<(usize, Vec<Part<'a>>)>,
    /// The place of the item that it belongs to in the list of those that somebody wears.
    pub item: Option<usize>,
    /// It sits on the head, or is the head.
    pub head: bool,
    pub when: When,
    /// It hangs on the body. Of all that somebody has put away and that belongs to the same group, only the last thing
    /// is seen.
    pub group: Option<u8>,
    pub kind: PieceKind,
}

/// What a piece of somebody is, as scripts tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    Head,
    Beard,
    Hair,
    Helmet,
    /// The bare body, or what covers it.
    Body,
    /// The left one and the right one, bare or not.
    Foot(Side),
    Hand(Side),
    /// What he holds, and what hangs on him while he does not.
    Held,
    Carried,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

pub struct Outfit<'a> {
    pub skin: &'a Skin,
    pub pieces: Vec<Piece<'a>>,
}

struct Tailor<'a> {
    library: &'a Library,
    /// Vertex animation frame of clothes for this body.
    fit: Option<i32>,
    pieces: Vec<Piece<'a>>,
    /// The place of the item that is put on now.
    item: Option<usize>,
    /// What is put on now.
    kind: PieceKind,
}

#[derive(Clone)]
struct Style {
    bone: Option<&'static str>,
    offset: Affine3A,
    when: When,
    group: Option<u8>,
    frame: Option<i32>,
    shape: Option<Shape>,
    material: Option<String>,
    color: u32,
}

const PLAIN: Style = Style {
    bone: None,
    offset: Affine3A::IDENTITY,
    when: When { held: None, left: None },
    group: None,
    frame: None,
    shape: None,
    material: None,
    color: u32::MAX,
};

impl<'a> Tailor<'a> {
    fn add(&mut self, name: &str, style: Style) -> Result<()> {
        if name.is_empty() || name.eq_ignore_ascii_case("none") {
            return Ok(());
        }
        let part = |mesh: Located<'a>| Part {
            mesh,
            bone: style.bone.filter(|_| !mesh.mesh.skinned),
            offset: style.offset,
            frame: style.frame,
            shape: style.shape.clone().filter(|_| !mesh.mesh.frames.is_empty()),
            mirror: style.material.is_some() && mesh.mesh.half,
            material: style.material.clone(),
            color: style.color,
        };
        let mut levels = vec![];
        for (level, meshes) in self.library.levels(name)? {
            levels.push((level, meshes.into_iter().map(part).collect()));
        }
        let head = style.bone == Some("head");
        self.pieces.push(Piece {
            name: name.to_owned(),
            levels,
            item: self.item,
            head,
            when: style.when,
            group: style.group,
            kind: self.kind,
        });
        Ok(())
    }

    /// What is on his body while he does not hold it, and the sheath that stays there while he does.
    ///
    /// The second frame of a sheath is the empty one, and those behind it have one, two and so on in them, as far
    /// as there are any. The first one is for all that is more.
    fn carry(&mut self, item: &Item) -> Result<()> {
        let Some(hangs) = hangs(item.carries, item.length) else { return Ok(()) };
        self.kind = PieceKind::Carried;
        let (bone, offset, group) = (Some(hangs.bone), hangs.offset, Some(hangs.group));
        let library = self.library;
        let mut add = |mesh: &str, held: bool, left: Option<[i32; 2]>, frame: Option<i32>| {
            let when = When { held: Some(held), left };
            self.add(mesh, Style { bone, offset, when, group, frame, ..PLAIN })
        };
        let Some(sheath) = &item.sheath else { return add(&item.mesh, false, None, None) };
        let meshes = library.meshes(sheath).unwrap_or_default();
        let frames = meshes.first().map_or(&[][..], |own| &own.mesh.frames).to_vec();
        let holds_many = matches!(item.kind, ItemKind::Thrown) || item.is_ammo;
        for held in [false, true] {
            if held && !item.keeps_sheath {
                continue;
            }
            if !holds_many || frames.len() < 3 {
                let empty = frames.get(1).copied().filter(|_| held);
                add(sheath, held, None, empty)?;
                continue;
            }
            // One of them is in his hand.
            let out = i32::from(held);
            let most = frames.len().min(MOST_LEFT) as i32 - 2;
            for (left, frame) in frames[1..].iter().take(most as usize + 1).enumerate() {
                let left = left as i32 + out;
                let least = if left == out { i32::MIN } else { left };
                add(sheath, held, Some([least, left]), Some(*frame))?;
            }
            add(sheath, held, Some([most + out + 1, i32::MAX]), None)?;
        }
        Ok(())
    }

    /// The left mesh and its counterpart, named with R in place of the final L.
    fn pair(
        &mut self,
        kind: fn(Side) -> PieceKind,
        name: &str,
        bones: [&'static str; 2],
        frames: [Option<i32>; 2],
        color: u32,
    ) -> Result<()> {
        self.kind = kind(Side::Left);
        let Some(base) = name.strip_suffix(['l', 'L']) else {
            return self.add(name, Style { frame: frames[0], color, ..PLAIN });
        };
        let right = format!("{base}R");
        let sides = [Side::Left, Side::Right].map(kind);
        let all = [name, &right].into_iter().zip(bones.into_iter().zip(frames)).zip(sides);
        for ((name, (bone, frame)), kind) in all {
            self.kind = kind;
            self.add(name, Style { bone: Some(bone), frame, color, ..PLAIN })?;
        }
        Ok(())
    }
}

impl Library {
    /// A person of this skin with these items, held or worn, and with this face. Without one it is the first that
    /// the skin offers, with neither hair nor beard.
    pub fn dress(&self, skin: &str, items: &[&str], code: Option<FaceCode>) -> Result<Outfit<'_>> {
        let skin = self.skin(skin)?;
        let items: Vec<&Item> = items.iter().map(|id| self.item(id)).collect::<Result<_>>()?;
        let worn = |kind| items.iter().copied().find(|item| item.kind == kind);
        let flags = |kind| worn(kind).map_or(0, |item| item.flags);

        let body_type = (skin.flags & 7) as i32;
        let mut tailor = Tailor {
            library: self,
            fit: (body_type > 0).then_some(body_type * 10),
            pieces: vec![],
            item: None,
            kind: PieceKind::Body,
        };
        let face = code.map_or(skin.faces.first(), |code| code.face(skin));
        let color = face.map_or(u32::MAX, |face| face.color);
        let held = |kind| items.iter().any(|item| hold(item) == Some(kind));
        // The left hand also holds the strap of a shield.
        let left = held("item.L") || held("forearm.L");
        let hands = [left, held("item.R")].map(|closed| closed.then_some(GRIP));

        let fit = tailor.fit;
        let body = flags(ItemKind::Body);
        if worn(ItemKind::Body).is_none() || body & SHOWS_BODY != 0 {
            tailor.add(&skin.body, Style { frame: fit, color, ..PLAIN })?;
        }
        if worn(ItemKind::Foot).is_none() && body & REPLACES_SHOES == 0 {
            tailor.pair(PieceKind::Foot, &skin.calf, ["calf.L", "calf.R"], [fit; 2], color)?;
        }
        if worn(ItemKind::Hand).is_none() {
            tailor.pair(PieceKind::Hand, &skin.hand, ["hand.L", "hand.R"], hands, color)?;
        }
        if flags(ItemKind::Head) & COVERS_HEAD == 0
            && let Some(face) = face
        {
            let bone = Some("head");
            // The transparency of a face says how old it is.
            let age = code.map_or(0.0, FaceCode::age);
            let color = ((age * 255.0).round() as u32) << 24 | 0xff_ffff;
            let (shape, material) =
                (code.map(|code| code.shape(skin)), Some(face.material.clone()));
            tailor.kind = PieceKind::Head;
            tailor.add(&skin.head, Style { bone, shape, material, color, ..PLAIN })?;
            let helmet = worn(ItemKind::Head).map_or(LEAVES_HAIR, |item| item.flags);
            if let Some(code) = code
                && let Some((material, color)) = code.hair_look(skin)
            {
                let hair = code.hair(skin).filter(|_| helmet & LEAVES_HAIR != 0);
                let beard = code.beard(skin).filter(|_| helmet & COVERS_BEARD == 0);
                let hair = hair.map(|mesh| (PieceKind::Hair, mesh, material));
                let beard = beard.map(|(mesh, material)| (PieceKind::Beard, mesh, material));
                for (kind, mesh, material) in hair.into_iter().chain(beard) {
                    tailor.kind = kind;
                    let material = Some(material.to_owned());
                    tailor.add(mesh, Style { bone, material, color, ..PLAIN })?;
                }
            }
        }

        for (n, item) in items.iter().enumerate() {
            tailor.item = Some(n);
            let bone = match item.kind {
                ItemKind::Foot if item.attachment != Attachment::Armature => {
                    tailor.pair(
                        PieceKind::Foot,
                        &item.mesh,
                        ["calf.L", "calf.R"],
                        [fit; 2],
                        u32::MAX,
                    )?;
                    continue;
                }
                ItemKind::Hand if item.attachment != Attachment::Armature => {
                    tailor.pair(
                        PieceKind::Hand,
                        &item.mesh,
                        ["hand.L", "hand.R"],
                        hands,
                        u32::MAX,
                    )?;
                    continue;
                }
                ItemKind::Head => Some("head"),
                _ => hold(item),
            };
            let frame = fit.filter(|_| matches!(item.kind, ItemKind::Body | ItemKind::Foot));
            // What nobody wears is in his hand, or it is not to be seen.
            let is_worn = matches!(
                item.kind,
                ItemKind::Head | ItemKind::Body | ItemKind::Foot | ItemKind::Hand
            );
            let when = When { held: (!is_worn).then_some(true), left: None };
            tailor.kind = match item.kind {
                ItemKind::Head => PieceKind::Helmet,
                ItemKind::Body => PieceKind::Body,
                ItemKind::Foot => PieceKind::Foot(Side::Left),
                ItemKind::Hand => PieceKind::Hand(Side::Left),
                _ => PieceKind::Held,
            };
            tailor.add(&item.mesh, Style { bone, frame, when, ..PLAIN })?;
            tailor.carry(item)?;
        }
        Ok(Outfit { skin, pieces: tailor.pieces })
    }
}

impl Library {
    /// A horse, by its item. It hangs on the skeleton `skel_horse`.
    pub fn saddle(&self, item: &str) -> Result<Vec<Piece<'_>>> {
        let mut tailor = Tailor {
            library: self,
            fit: None,
            pieces: vec![],
            item: Some(0),
            kind: PieceKind::Body,
        };
        tailor.add(&self.item(item)?.mesh, PLAIN)?;
        Ok(tailor.pieces)
    }
}

/// The bone a held item hangs from.
fn hold(item: &Item) -> Option<&'static str> {
    match (item.attachment, item.kind) {
        (Attachment::Armature, _) => None,
        (Attachment::LeftHand, _) => Some("item.L"),
        (Attachment::RightHand, _) => Some("item.R"),
        (Attachment::LeftForearm, _) | (_, ItemKind::Shield) => Some("forearm.L"),
        (_, ItemKind::Bow | ItemKind::Crossbow) => Some("item.L"),
        (_, ItemKind::Melee | ItemKind::Thrown | ItemKind::Firearm) => Some("item.R"),
        _ => None,
    }
}
