//! Soldiers of a module, in their own gear.

use crate::{
    ground::chance,
    place::Placed,
    scene::{Army, Person},
};
use anyhow::{Result, ensure};
use glam::{Affine3A, Vec2, Vec3};
use openwarband_assets::{Item, ItemKind, Library, Troop};
use std::collections::HashMap;

/// Metres that people keep from walls and other props.
const ROOM: f32 = 0.4;
/// Degrees of the ground beyond which nobody stands.
const STEEPEST: f32 = 40.0;

/// What a soldier can do with what is in the right hand.
fn actions(weapon: &Item, shield: bool) -> &'static [&'static str] {
    // The first eight bits of an item's flags are its type.
    match (weapon.kind, weapon.flags & 255) {
        (ItemKind::Bow, _) => &["stand", "walk_forward", "run_forward", "ready_bow", "release_bow"],
        (ItemKind::Crossbow, _) => {
            &["stand_crossbow", "ready_crossbow", "release_crossbow", "reload_crossbow"]
        }
        (_, 3) => &[
            "stand_greatsword",
            "walk_forward_greatsword",
            "run_forward_greatsword",
            "walk_backward_greatsword",
            "release_slashright_twohanded",
            "release_slashleft_twohanded",
            "release_overswing_twohanded",
            "release_thrust_twohanded",
            "defend_up_twohanded_keep",
            "cheer",
        ],
        (_, 4) => &[
            "stand_staff",
            "walk_forward_staff",
            "run_forward_staff",
            "walk_backward_staff",
            "release_overswing_staff",
            "release_thrust_staff",
            "release_slashleft_staff",
            "defend_forward_staff_keep",
        ],
        _ if shield => &[
            "stand_single",
            "walk_forward_onehanded",
            "run_forward_onehanded",
            "walk_left_onehanded",
            "release_slashright_onehanded",
            "release_overswing_onehanded",
            "defend_shield_keep",
            "defend_shield_parry_1",
        ],
        _ => &[
            "stand_single",
            "walk_forward_onehanded",
            "run_forward_onehanded",
            "walk_backward_onehanded",
            "release_slashright_onehanded",
            "release_slashleft_onehanded",
            "release_thrust_onehanded",
            "defend_up_onehanded_keep",
            "cheer",
        ],
    }
}

/// Chooses with numbers that belong to one soldier.
struct Dice {
    soldier: i32,
    throws: u32,
}

impl Dice {
    fn throw(&mut self) -> f32 {
        self.throws += 1;
        chance(self.soldier, 0, 40 + self.throws)
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> Option<&'a T> {
        from.get((self.throw() * from.len() as f32) as usize)
    }
}

/// A kind of soldier and what each of them may wear and hold.
struct Kind<'a> {
    troop: &'a Troop,
    clothes: Vec<Vec<&'a Item>>,
    weapons: Vec<&'a Item>,
    shields: Vec<&'a Item>,
}

/// Kinds of soldiers with a body armour, boots and a weapon.
fn kinds(library: &Library) -> Vec<Kind<'_>> {
    let mut kinds = vec![];
    for troop in library.troops.iter().filter(|troop| !troop.hero()) {
        let items: Vec<&Item> = troop.items.iter().filter_map(|&i| library.items.get(i)).collect();
        let of = |kinds: &[ItemKind]| -> Vec<&Item> {
            items.iter().copied().filter(|item| kinds.contains(&item.kind)).collect()
        };
        let clothes = [ItemKind::Body, ItemKind::Foot, ItemKind::Head, ItemKind::Hand];
        let kind = Kind {
            troop,
            clothes: clothes.map(|kind| of(&[kind])).into(),
            weapons: of(&[ItemKind::Melee, ItemKind::Bow, ItemKind::Crossbow]),
            shields: of(&[ItemKind::Shield]),
        };
        if !(kind.clothes[0].is_empty() || kind.clothes[1].is_empty() || kind.weapons.is_empty()) {
            kinds.push(kind);
        }
    }
    kinds
}

fn soldier(library: &Library, kinds: &[Kind], number: i32, position: Vec3) -> Option<Person> {
    let mut dice = Dice { soldier: number, throws: 0 };
    let kind = dice.pick(kinds)?;
    let weapon = *dice.pick(&kind.weapons)?;
    let one_handed = weapon.kind == ItemKind::Melee && weapon.flags & 255 == 2;
    let shield = dice.pick(&kind.shields).filter(|_| one_handed);
    let worn = kind.clothes.iter().filter_map(|choice| dice.pick(choice));
    let items: Vec<_> = worn.chain(shield).map(|item| item.id.clone()).collect();
    let known = |action: &&&str| library.action(action).is_ok();
    let actions: Vec<_> = actions(weapon, shield.is_some()).iter().filter(known).collect();
    let action = dice.pick(&actions)?;
    let variants = library.action(action).map_or(1, |action| action.sequences.len());
    Some(Person {
        skin: library.skins.get(kind.troop.skin())?.name.clone(),
        horse: false,
        face: None,
        items: items.into_iter().chain([weapon.id.clone()]).collect(),
        action: (**action).to_string(),
        variant: (dice.throw() * variants as f32) as usize,
        progress: None,
        ahead: dice.throw() * 20.0,
        position: position.into(),
        heading: dice.throw() * 360.0,
        ..Person::default()
    })
}

/// Boxes around props, in their own axes.
struct Boxes(Vec<(Affine3A, Vec3, Vec3)>);

impl Boxes {
    fn new(library: &Library, props: &[(String, Affine3A)]) -> Result<Self> {
        let mut known: HashMap<&str, (Vec3, Vec3)> = HashMap::new();
        let mut boxes = vec![];
        for (name, place) in props {
            if !known.contains_key(name.as_str()) {
                let mut around = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                // Props without a mesh are on the list of what is missing already.
                for mesh in library.meshes(name).unwrap_or_default() {
                    for vertex in mesh.archive.geometry(mesh.mesh, None)?.vertices {
                        let point = Vec3::from(vertex.position);
                        around = (around.0.min(point), around.1.max(point));
                    }
                }
                known.insert(name, around);
            }
            let (low, high) = known[name.as_str()];
            boxes.push((place.inverse(), low - ROOM, high + ROOM));
        }
        Ok(Self(boxes))
    }

    fn free(&self, point: Vec3) -> bool {
        !self.0.iter().any(|(inverse, low, high)| {
            let point = inverse.transform_point3(point);
            point.cmpge(*low).all() && point.cmple(*high).all()
        })
    }
}

/// As many soldiers as wanted, around a middle, where there is room for them.
pub fn muster(library: &Library, place: Option<&Placed>, army: &Army) -> Result<Vec<Person>> {
    ensure!(army.spacing > 0.0, "soldiers {} m apart", army.spacing);
    let kinds = kinds(library);
    ensure!(!kinds.is_empty(), "the module has no soldiers with armour, boots and a weapon");
    let heights = place.and_then(|place| place.heights.as_ref());
    let entry = place.and_then(|place| place.entries.iter().min_by_key(|entry| entry.number));
    let middle = match army.position {
        Some(position) => position.into(),
        None => entry.map_or(Vec2::ZERO, |entry| entry.position.truncate()),
    };
    let floor = entry.map_or(0.0, |entry| entry.position.z);
    let boxes = Boxes::new(library, place.map_or(&[], |place| &place.obstacles))?;

    let mut soldiers = vec![];
    let reach = (army.soldiers as f32).sqrt().ceil() as i32 * 2;
    let mut spots: Vec<_> =
        (-reach..=reach).flat_map(|y| (-reach..=reach).map(move |x| (x, y))).collect();
    spots.sort_by_key(|&(x, y)| (x * x + y * y, y, x));
    for (x, y) in spots {
        if soldiers.len() == army.soldiers as usize {
            break;
        }
        let shift = Vec2::new(chance(x, y, 31), chance(x, y, 32)) - 0.5;
        let spot = middle + (Vec2::new(x as f32, y as f32) + shift * 0.5) * army.spacing;
        let position = match heights {
            None => spot.extend(floor),
            Some(heights) => {
                let inside = spot.cmpge(Vec2::ZERO).all() && spot.cmple(heights.size()).all();
                if !inside || heights.normal(spot).z < STEEPEST.to_radians().cos() {
                    continue;
                }
                spot.extend(heights.at(spot))
            }
        };
        // At the height of the chest, above low steps and thresholds.
        if !boxes.free(position + Vec3::Z) {
            continue;
        }
        soldiers.extend(soldier(library, &kinds, soldiers.len() as i32, position));
    }
    ensure!(
        soldiers.len() == army.soldiers as usize,
        "there is room for {} of {} soldiers",
        soldiers.len(),
        army.soldiers
    );
    Ok(soldiers)
}
