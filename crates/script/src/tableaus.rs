//! Tableaus: what scripts put on them, and which things wear them.

use crate::{
    Place, Position,
    campaign::{AT_HAND, Data, Thing, whole},
    machine::{Does, Given, MOST_NAME, Machine},
    program::{Part, Program},
    text::within,
};
use openwarband_module::Table;
use openwarband_screens::{Action, Lamp, Lens, Painted, Painting, Paintings, Stand, View, Worn};
use openwarband_words::say;
use std::{collections::BTreeSet, sync::Arc};

/// Kinds of items that are worn in one place only: head, body, feet, hands and horse. Those that go into the hands.
const WORN: [(i64, usize); 5] = [(12, 4), (13, 5), (14, 6), (15, 7), (1, 8)];
const WEAPONS: [i64; 12] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 17, 18];

/// The edge of the picture of an item, in points.
const ITEM_EDGE: u32 = 192;

/// Things on one tableau, and tableaus that are painted together.
const MOST_THINGS: usize = 256;
const MOST_AT_ONCE: usize = 4096;

/// A row of `tableau_materials.txt`.
pub(crate) struct TableauKind {
    material: String,
    size: [u32; 2],
    corners: [[f32; 2]; 2],
    draws: Option<Part>,
}

pub(crate) fn read(program: &mut Program, table: &Table) -> Vec<TableauKind> {
    let kind = |row: &openwarband_module::Row| {
        let text = |name: &str| row.text(name).map(|t| t.show().into_owned()).unwrap_or_default();
        let id = text("id");
        TableauKind {
            material: text("material"),
            size: ["width", "height"].map(|name| whole(row, name).clamp(1, 4096) as u32),
            corners: [["low_x", "low_y"], ["high_x", "high_y"]]
                .map(|names| names.map(|name| whole(row, name) as f32)),
            draws: crate::menus::part(program, row, "do", || id),
        }
    };
    table.rows("tableaus").iter().map(kind).collect()
}

/// What scripts do to a thing when it is made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dress {
    /// The tableau that it wears, and its value.
    pub tableau: Option<(i64, i64)>,
    /// Meshes that it gets besides its own.
    pub more: Vec<Added>,
    /// Other materials for its meshes, in the order in which they were given.
    pub materials: Vec<Repainted>,
    /// The level of detail that it is always drawn at, or 0.
    pub level: u8,
    /// Colours for all corners of one of its meshes, as red, green, blue and how much it covers.
    pub colors: Vec<(usize, u32)>,
}

/// A mesh that a thing gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub mesh: String,
    /// The material that it has instead of its own.
    pub material: Option<String>,
    /// For which levels of detail, from the first one up to before the second one.
    pub levels: [u32; 2],
    pub color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Repainted {
    /// One of its meshes, or all of them.
    pub part: Option<usize>,
    pub material: String,
    pub levels: [u32; 2],
}

/// Changes of one thing of each kind.
const MOST_CHANGES: usize = 64;
/// Levels of detail that a mesh can have.
const LEVELS: u32 = 16;

/// The levels of detail that two values name. Without them, or with 0 for the end, all are meant.
fn levels(m: &Machine, v: Given, at: usize) -> Option<[u32; 2]> {
    let [first, end] = [m.get(v, at), m.get(v, at + 1)];
    let first = u32::try_from(first).ok().filter(|first| *first < LEVELS)?;
    let end = u32::try_from(end).ok().filter(|end| *end > 0).unwrap_or(LEVELS);
    Some([first, end.min(LEVELS)])
}

/// A name as it stands in the resources.
fn name(m: &mut Machine, v: Given, at: usize) -> Option<String> {
    let text = m.known_text(v, at)?;
    Some(within(&text, MOST_NAME).replace(' ', "_"))
}

/// Adds a mesh to the item that is being made, if one is.
fn add_mesh(m: &mut Machine, v: Given, has_material: bool) -> bool {
    let after = 1 + usize::from(has_material);
    let Some(mesh) = name(m, v, 0) else { return true };
    let material = if has_material { Some(name(m, v, 1)) } else { None };
    if material == Some(None) {
        return true;
    }
    // A colour that covers half or more of what is there is no colour in WSE2.
    let color = (v.count > after + 2).then(|| m.get(v, after + 2));
    let color = color.filter(|color| (0..1 << 31).contains(color)).map(|color| color as u32);
    let (levels, material) = (levels(m, v, after), material.flatten());
    if let (Some(levels), Some(made)) = (levels, m.made.as_mut())
        && made.more.len() < MOST_CHANGES
    {
        made.more.push(Added { mesh, material, levels, color });
    }
    true
}

fn set_material(m: &mut Machine, v: Given) -> bool {
    let Some(material) = name(m, v, 0) else { return true };
    let part = m.get(v, 1);
    let (part, all) = (usize::try_from(part).ok(), part == -1);
    if let (Some(levels), Some(made)) = (levels(m, v, 2), m.made.as_mut())
        && (part.is_some() || all)
        && made.materials.len() < MOST_CHANGES
    {
        made.materials.push(Repainted { part, material, levels });
    }
    true
}

fn set_color(m: &mut Machine, v: Given) -> bool {
    let (part, color) = (usize::try_from(m.get(v, 0)), m.get(v, 1) as u32);
    if let (Ok(part), Some(made)) = (part, m.made.as_mut())
        && made.colors.len() < MOST_CHANGES
    {
        made.colors.push((part, color));
    }
    true
}

/// What a script is painting, and what it has said about the next people on it.
#[derive(Debug)]
pub(crate) struct Easel {
    painting: Painting,
    /// Places whose things are left out, by `af_override_` in `header_mission_templates.py`.
    left_out: i64,
    /// Worn in addition.
    more: Vec<i64>,
}

const LEAVE_HEAD: i64 = 0x10;
const LEAVE_BODY: i64 = 0x20;
const LEAVE_FEET: i64 = 0x40;
const LEAVE_HANDS: i64 = 0x80;
const LEAVE_HORSE: i64 = 0x100;
/// Only a helmet that hides the head.
const LEAVE_FULL_HELMET: i64 = 0x200;
/// `itp_covers_head`.
const COVERS_HEAD: i64 = 0x8000_0000;

/// The places in which something is worn, with the flags that leave them out.
const PLACES: [i64; 9] = [1, 2, 4, 8, LEAVE_HEAD, LEAVE_BODY, LEAVE_FEET, LEAVE_HANDS, LEAVE_HORSE];
const HEAD: usize = 4;
const HORSE: usize = 8;

fn stand(position: Position) -> Stand {
    Stand { at: position.place, axes: position.axes }
}

fn rgb(number: i64) -> [u8; 3] {
    [16, 8, 0].map(|shift| (number >> shift & 0xff) as u8)
}

/// What somebody wears and holds: what he has put on, or else one thing of each kind that he has. `instance` tells
/// soldiers of the same kind from each other.
fn worn(data: &Data, things: &[Option<Thing>], instance: i64) -> [Option<i64>; PLACES.len()] {
    let mut worn = [None; PLACES.len()];
    let (on, has) = things.split_at(things.len().min(AT_HAND));
    for (place, thing) in worn.iter_mut().zip(on) {
        *place = thing.map(|thing| thing.item);
    }
    if worn.iter().any(Option::is_some) {
        return worn;
    }
    let kind = |item: i64| {
        let item = usize::try_from(item).ok().and_then(|item| data.items.get(item));
        item.map_or(0, |item| item.kind())
    };
    let has: Vec<i64> = has.iter().flatten().map(|thing| thing.item).collect();
    for (wanted, place) in WORN {
        let those: Vec<i64> = has.iter().copied().filter(|item| kind(*item) == wanted).collect();
        if !those.is_empty() {
            worn[place] = Some(those[instance.unsigned_abs() as usize % those.len()]);
        }
    }
    let weapons = has.iter().filter(|item| WEAPONS.contains(&kind(**item)));
    for (place, item) in worn.iter_mut().zip(weapons).take(HEAD) {
        *place = Some(*item);
    }
    worn
}

impl Machine {
    /// How wide and how high a tableau is on a screen, in units.
    pub fn size_of(&self, tableau: i64) -> Option<[f32; 2]> {
        let kind = usize::try_from(tableau).ok().and_then(|at| self.tables.tableaus.get(at))?;
        let [low, high] = kind.corners;
        Some([high[0] - low[0], high[1] - low[1]])
    }

    /// Runs the script of a tableau, and gives what it has put there. None if there is no such tableau.
    pub fn paint(&mut self, tableau: i64, value: i64) -> Option<Painting> {
        let tables = self.tables.clone();
        let kind = usize::try_from(tableau).ok().and_then(|at| tables.tableaus.get(at))?;
        let painting = Painting {
            size: kind.size,
            material: kind.material.clone(),
            corners: kind.corners,
            background: [0.0; 4],
            ambient: [1.0; 3],
            mask: false,
            lens: Lens {
                stand: Stand::default(),
                perspective: false,
                sees: [1.0; 2],
                near: 0.0,
                far: 1000.0,
            },
            lamps: vec![],
            things: vec![],
        };
        let easel = Easel { painting, left_out: 0, more: vec![] };
        let before = self.easel.replace(easel);
        if let Some(draws) = kind.draws {
            self.run(draws, &[value]);
        }
        std::mem::replace(&mut self.easel, before).map(|easel| easel.painting)
    }

    /// Something may have changed about the people and things that screens show, so they are looked at once more.
    pub fn look_anew(&mut self) {
        self.looks_anew = true;
    }

    /// Paints what is new on the open screens, and forgets what has gone from them. A tableau is painted once for
    /// as long as it is there.
    pub(crate) fn paint_screens(&mut self) {
        let mut known = std::mem::take(&mut self.screens.paintings);
        let mut wanted: Vec<_> = self.screens.tableaus().collect();
        let (views, anew): (Vec<_>, _) =
            (self.screens.views().collect(), std::mem::take(&mut self.looks_anew));
        let mut seen = BTreeSet::new();
        for (key, view) in views {
            // Many places may have the same thing in them.
            if !seen.insert(key) {
                continue;
            }
            wanted.push(key);
            if known.contains_key(&key) && !anew {
                continue;
            }
            match self.viewed(&view) {
                // What is the same stays the same picture.
                Some(now) if known.get(&key).is_some_and(|own| **own == now) => {}
                Some(now) => _ = known.insert(key, Arc::new(now)),
                None => _ = known.remove(&key),
            }
        }
        self.screens.paintings = self.painted(wanted, known);
    }

    /// Tableaus with all that are on them. Those that are known already are not painted again.
    pub fn painted(&mut self, mut wanted: Vec<(i64, i64)>, mut known: Paintings) -> Paintings {
        let mut seen = Paintings::new();
        while let Some(key) = wanted.pop() {
            if seen.contains_key(&key) || seen.len() >= MOST_AT_ONCE {
                continue;
            }
            let painting = known.remove(&key);
            let painting = painting.or_else(|| self.paint(key.0, key.1).map(Arc::new));
            if let Some(painting) = painting {
                wanted.extend(painting.others());
                seen.insert(key, painting);
            }
        }
        seen
    }

    /// What a view of a screen shows.
    fn viewed(&mut self, view: &View) -> Option<Painting> {
        if let Some([item, modifier]) = view.item {
            return self.viewed_item(view, item, modifier);
        }
        let action = Action::Named(view.action.clone());
        let person = self.person(view.person, Stand::default(), action, 0, (view.left_out, &[]))?;
        Some(Painting {
            size: [512, 512],
            material: String::new(),
            corners: [[0.0; 2], [100.0; 2]],
            background: [0.0; 4],
            ambient: view.ambient,
            mask: false,
            lens: view.lens,
            lamps: vec![view.sun],
            things: vec![person],
        })
    }

    /// An item as the player has it, so that shields and armour have his arms.
    fn viewed_item(&mut self, view: &View, number: i64, modifier: i64) -> Option<Painting> {
        let at = usize::try_from(number).ok()?;
        let item = self.data.names.items.get(at)?.clone();
        let player = self.state.campaign.player_troop;
        // No agent has it, so the trigger is told of the troop alone.
        let dress = self.dress_of(Place::Item(u32::try_from(at).ok()?), &[-1, player, modifier]);
        let more = dress.more.into_iter().map(|own| (own.mesh, own.material)).collect();
        let materials = dress.materials.into_iter().map(|own| (own.part, own.material)).collect();
        let (stand, tableau) = (Stand::default(), dress.tableau);
        Some(Painting {
            size: [ITEM_EDGE; 2],
            material: String::new(),
            corners: [[0.0; 2], [100.0; 2]],
            background: [0.0; 4],
            ambient: view.ambient,
            mask: false,
            lens: view.lens,
            lamps: vec![],
            things: vec![Painted::Item { item, modifier, stand, tableau, more, materials }],
        })
    }

    /// Changes what a script is painting. Elsewhere such an operation does nothing.
    fn easel(&mut self, change: impl FnOnce(&mut Easel)) -> bool {
        if let Some(easel) = &mut self.easel {
            change(easel);
        }
        true
    }

    fn put_on(&mut self, thing: Painted) -> bool {
        if self.easel.as_ref().is_some_and(|easel| easel.painting.things.len() >= MOST_THINGS) {
            return self.stop_for(say!(
                "a tableau has at most {MOST_THINGS} things on it",
                "一个 tableau 上最多 {MOST_THINGS} 样东西"
            ));
        }
        self.easel(|easel| easel.painting.things.push(thing))
    }

    fn three(&self, given: Given, at: usize) -> [f32; 3] {
        [0, 1, 2].map(|n| self.real(given, at + n) as f32)
    }

    /// A number that stands for the usual one if it is 0 or not there.
    fn or_usual(&self, given: Given, at: usize) -> f32 {
        let value = if given.count > at { self.real(given, at) as f32 } else { 0.0 };
        if value == 0.0 { 1.0 } else { value }
    }

    fn put_mesh(&mut self, given: Given, scale: [f32; 3], alpha: f32, color: Option<i64>) -> bool {
        let (mesh, stand) = (self.get(given, 0), stand(self.position(given, 1)));
        self.put_on(Painted::Mesh { mesh, stand, scale, alpha, color: color.map(rgb) })
    }

    fn put_troop(&mut self, given: Given) -> bool {
        let (troop, action) = (self.get(given, 0), self.get(given, 2));
        let instance = if given.count > 3 { self.get(given, 3) } else { 0 };
        let stand = stand(self.position(given, 1));
        let Some(easel) = &self.easel else { return true };
        let (left_out, more, action) = (easel.left_out, easel.more.clone(), Action::Number(action));
        let person = self.person(troop, stand, action, instance, (left_out, &more));
        person.is_none_or(|person| self.put_on(person))
    }

    /// Somebody of a troop as he stands on a tableau. `left_out` and `more` are places without their things, and
    /// things that are worn in addition.
    fn person(
        &mut self,
        troop: i64,
        stand: Stand,
        action: Action,
        instance: i64,
        (left_out, more): (i64, &[i64]),
    ) -> Option<Painted> {
        let (data, number_of) = (self.data.clone(), troop);
        let troop = self.state.campaign.troops.get(usize::try_from(troop).ok()?)?;
        let item = |number: i64| usize::try_from(number).ok().and_then(|at| data.items.get(at));
        let mut worn = worn(&data, &troop.things, instance);
        for (place, flag) in worn.iter_mut().zip(PLACES) {
            if left_out & flag != 0 {
                *place = None;
            }
        }
        let hides = |number: i64| item(number).is_some_and(|item| item.flags & COVERS_HEAD != 0);
        if left_out & LEAVE_FULL_HELMET != 0 {
            worn[HEAD] = worn[HEAD].filter(|helmet| !hides(*helmet));
        }
        for number in more {
            let kind = item(*number).map(|item| item.kind());
            let place = WORN.iter().find(|(worn, _)| Some(*worn) == kind).map(|(_, place)| *place);
            let place = place.or_else(|| worn[..HEAD].iter().position(Option::is_none));
            if let Some(place) = place {
                worn[place] = Some(*number);
            }
        }
        worn[HORSE] = None;
        let skin = (troop.flags & 15) as usize;
        let face = self.face_of(number_of, instance as u32).0;
        let items = worn.into_iter().flatten().filter_map(|number| {
            let place = Place::Item(u32::try_from(number).ok()?);
            // No agent has it, so the trigger is told of the troop alone.
            let tableau = self.tableau_of(place, &[-1, number_of]);
            Some(Worn { item: data.names.items.get(number as usize)?.clone(), tableau })
        });
        let items = items.collect();
        Some(Painted::Person { stand, skin, face, items, action })
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("cur_tableau_render_as_alpha_mask", |m, _| m.easel(|easel| easel.painting.mask = true)),
    ("cur_tableau_set_background_color", |m, v| {
        let color = m.get(v, 0);
        let [r, g, b] = rgb(color).map(|part| f32::from(part) / 255.0);
        let alpha = (color >> 24 & 0xff) as f32 / 255.0;
        m.easel(|easel| easel.painting.background = [r, g, b, alpha])
    }),
    ("cur_tableau_set_ambient_light", |m, v| {
        let color = m.three(v, 0);
        m.easel(|easel| easel.painting.ambient = color)
    }),
    ("cur_tableau_set_camera_position", |m, v| {
        let stand = stand(m.position(v, 0));
        m.easel(|easel| easel.painting.lens.stand = stand)
    }),
    ("cur_tableau_set_camera_parameters", |m, v| {
        let perspective = m.get(v, 0) != 0;
        let [width, height, near] = m.three(v, 1);
        let far = m.real(v, 4) as f32;
        m.easel(|easel| {
            let stand = easel.painting.lens.stand;
            easel.painting.lens = Lens { stand, perspective, sees: [width, height], near, far };
        })
    }),
    ("cur_tableau_add_point_light", |m, v| add_lamp(m, v, false)),
    ("cur_tableau_add_sun_light", |m, v| add_lamp(m, v, true)),
    ("cur_tableau_add_mesh", |m, v| {
        let (scale, alpha) = (m.or_usual(v, 2), m.or_usual(v, 3));
        m.put_mesh(v, [scale; 3], alpha, None)
    }),
    ("cur_tableau_add_mesh_with_vertex_color", |m, v| {
        let (scale, alpha, color) = (m.or_usual(v, 2), m.or_usual(v, 3), m.get(v, 4));
        m.put_mesh(v, [scale; 3], alpha, Some(color))
    }),
    ("cur_tableau_add_mesh_with_scale_and_vertex_color", |m, v| {
        let (scale, alpha, color) = (m.position(v, 2).place, m.or_usual(v, 3), m.get(v, 4));
        m.put_mesh(v, scale, alpha, Some(color))
    }),
    ("cur_tableau_add_map_icon", |m, v| {
        let (icon, stand) = (usize::try_from(m.get(v, 0)), stand(m.position(v, 1)));
        let mesh = icon.ok().and_then(|icon| m.data().icons.get(icon)).cloned();
        mesh.is_none_or(|mesh| m.put_on(Painted::Icon { mesh, stand }))
    }),
    ("cur_tableau_add_tableau_mesh", |m, v| {
        let (tableau, value) = (m.get(v, 0), m.get(v, 1));
        let stand = stand(m.position(v, 2));
        m.put_on(Painted::Tableau { tableau, value, stand })
    }),
    ("cur_tableau_add_troop", |m, v| m.put_troop(v)),
    ("cur_tableau_add_horse", |m, v| {
        let (item, stand, action) = (m.get(v, 0), stand(m.position(v, 1)), m.get(v, 2));
        let item = usize::try_from(item).ok().and_then(|item| m.data().names.items.get(item));
        match item.cloned() {
            Some(item) => m.put_on(Painted::Horse { item, stand, action: Action::Number(action) }),
            None => true,
        }
    }),
    ("cur_tableau_set_override_flags", |m, v| {
        let flags = m.get(v, 0);
        m.easel(|easel| easel.left_out = flags)
    }),
    ("cur_tableau_clear_override_items", |m, _| m.easel(|easel| easel.more.clear())),
    ("cur_tableau_add_override_item", |m, v| {
        let item = m.get(v, 0);
        m.easel(|easel| {
            if easel.more.len() < MOST_THINGS {
                easel.more.push(item);
            }
        })
    }),
    ("cur_item_add_mesh", |m, v| add_mesh(m, v, false)),
    ("cur_item_add_mesh_with_material", |m, v| add_mesh(m, v, true)),
    ("cur_item_set_material", set_material),
    ("cur_item_mesh_set_color", set_color),
    ("cur_item_set_tableau_material", |m, v| m.wear(v)),
    ("cur_scene_prop_set_tableau_material", |m, v| m.wear(v)),
    ("cur_map_icon_set_tableau_material", |m, v| m.wear(v)),
    // Nobody draws the banners above people yet.
    ("cur_agent_set_banner_tableau_material", |m, v| {
        let number = m.get(v, 0);
        if usize::try_from(number).is_ok_and(|at| at < m.tables.tableaus.len()) {
            return true;
        }
        m.wrong(say!("there is no tableau {number}", "没有编号是 {number} 的 tableau"));
        true
    }),
];

fn add_lamp(m: &mut Machine, v: Given, sun: bool) -> bool {
    let lamp = Lamp { stand: stand(m.position(v, 0)), color: m.three(v, 1), sun };
    m.easel(|easel| {
        if easel.painting.lamps.len() < MOST_THINGS {
            easel.painting.lamps.push(lamp);
        }
    })
}

impl Machine {
    /// The thing that is just made wears a tableau from here on.
    fn wear(&mut self, given: Given) -> bool {
        // Banners have the number of the troop that they stand for, and no value of their own.
        let value = if given.count > 1 { self.get(given, 1) } else { 0 };
        let tableau = Some((self.get(given, 0), value));
        self.made.get_or_insert_default().tableau = tableau;
        true
    }

    /// Runs what a thing does when it is made, and gives the tableau that it wears then and its value. `values` are
    /// what its trigger is told: for an item who has it, by the number of the agent and of the troop.
    pub fn tableau_of(&mut self, thing: Place, values: &[i64]) -> Option<(i64, i64)> {
        self.dress_of(thing, values).tableau
    }

    /// The same with everything else that scripts do to how it looks.
    pub fn dress_of(&mut self, thing: Place, values: &[i64]) -> Dress {
        // `ti_on_init_item`, `ti_on_init_scene_prop` and `ti_on_init_map_icon`.
        let begins = match thing {
            Place::Item(_) => -50,
            Place::Prop(_) => -40,
            Place::Icon(_) => -70,
            _ => return Dress::default(),
        };
        let outside = self.made.replace(Dress::default());
        self.event(thing, begins, values);
        std::mem::replace(&mut self.made, outside).unwrap_or_default()
    }
}
