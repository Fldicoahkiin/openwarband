//! What lies over the picture of a scene: how the player is, what is in his hands, and who is before him.

use crate::Module;
use glam::{Quat, Vec3};
use openwarband_mission::{
    AgentId, Ground, Item, ItemKind, ItemType, Mission, PropKind, WEAPON_SLOTS,
};
use openwarband_screens::{Data, Datum};
use openwarband_script::{Machine, Role};

/// What is before the player, by `tooltip_` in the additions of WSE2 to `header_common.py`.
const HINT_PERSON: i64 = 1;
const HINT_PROP: i64 = 9;
const HINT_BREAKABLE: i64 = 10;

/// `sokf_type_container` in `header_scene_props.py`, and the part of the flags that says what a prop is.
const CONTAINER: u64 = 5;
const TYPE: u64 = 0xff;

/// Metres from the feet of somebody to his eyes.
const EYES: f32 = 1.6;

/// The pictures of a shield have so many steps.
const STEPS: f32 = 5.0;

/// The key to use things with, by `gk_` in `header_triggers.py`.
const USE: i64 = 4;

/// The ammunition that a weapon takes. What is thrown is its own.
fn ammunition(what: ItemType) -> Option<ItemType> {
    match what {
        ItemType::Bow => Some(ItemType::Arrows),
        ItemType::Crossbow => Some(ItemType::Bolts),
        ItemType::Pistol | ItemType::Musket => Some(ItemType::Bullets),
        ItemType::Thrown => Some(ItemType::Thrown),
        _ => None,
    }
}

fn share(mission: &Mission, agent: AgentId) -> f64 {
    let life = &mission.agents.lives[agent];
    f64::from((life.health / life.most.max(1.0)).clamp(0.0, 1.0))
}

/// What the page of a scene is given. Nothing if there is nobody whom the player steers.
pub(crate) fn data(mission: &Mission, name: &str, has_crosshair: bool) -> Option<Data> {
    let player = mission.player.filter(|own| mission.agents.is_alive(*own))?;
    let kinds = &mission.rules.items;
    let gear = &mission.agents.gear[player];
    let kind = |item: &Item| -> Option<&ItemKind> { item.of(kinds) };
    let held = gear.held.map(|place| gear.items.get(usize::from(place?))?.as_ref());
    let [right, left] = held;
    let takes = right.and_then(kind).and_then(|kind| ammunition(kind.what));
    let is_taken = |item: &&Item| kind(item).map(|kind| kind.what) == takes;
    let weapons = gear.items[..WEAPON_SLOTS].iter().flatten();
    let ammo: i32 = match takes {
        // Of things to throw, those in the hand count.
        Some(ItemType::Thrown) => right.map_or(0, |item| item.ammo),
        Some(_) => weapons.filter(is_taken).map(|item| item.ammo.max(0)).sum(),
        None => 0,
    };
    let shield = left.and_then(|item| Some((item, kind(item)?)));
    let shield = shield.filter(|(_, kind)| kind.what == ItemType::Shield);
    let shield = shield.map(|(item, kind)| {
        let share = item.hit_points as f32 / (kind.hit_points as f32).max(1.0);
        (share.clamp(0.0, 1.0) * STEPS).ceil().max(1.0) * 100.0 / STEPS
    });
    let horse = mission.agents.riding[player].horse;
    let flag = |on: bool| Datum::Number(on.into());
    let all = [
        ("health", Datum::Number(share(mission, player))),
        ("rides", flag(horse.is_some())),
        ("horse_health", Datum::Number(horse.map_or(0.0, |horse| share(mission, horse)))),
        ("shoots", flag(takes.is_some())),
        ("ammo", Datum::Number(ammo.into())),
        ("is_loaded", flag(right.is_some_and(|item| !item.is_empty) && ammo > 0)),
        ("has_shield", flag(shield.is_some())),
        ("shield", Datum::Number(shield.unwrap_or(0.0).into())),
        ("crosshair", flag(has_crosshair)),
        ("name", Datum::Text(name.to_owned())),
    ];
    Some(all.map(|(name, datum)| (name.to_owned(), datum)).into())
}

/// What is before the player, and what stands on the plate about it.
#[derive(Debug, Default)]
pub(crate) struct Ahead {
    /// The number of a prop that he can use, and somebody he can talk to.
    what: (Option<i64>, Option<AgentId>),
    /// The chest before him, by the number that its place in the scene has.
    chest: Option<i64>,
    pub name: String,
}

/// The chest that somebody looks at and can reach.
fn chest_before(mission: &Mission, ground: &dyn Ground, own: AgentId) -> Option<i64> {
    let look = mission.agents.bodies[own].look;
    let ahead = Quat::from_rotation_z(look.x) * Quat::from_rotation_x(look.y) * Vec3::Y;
    let eye = mission.agents.frame(own).at + Vec3::Z * EYES;
    let seen = ground.touches(eye, eye + ahead * mission.walking.uses)?.thing?;
    let thing = mission.things.get(seen).filter(|thing| thing.there)?;
    let kind = mission.rules.props.get(usize::try_from(thing.kind).ok()?)?;
    let is_chest = thing.sort.is_prop() && kind.flags & TYPE == CONTAINER;
    is_chest.then(|| thing.variations[0].into())
}

/// Opens the chest before the player if he uses it now.
pub(crate) fn open_chest(module: &mut Module) {
    let machine = &mut module.machine;
    let is_free = machine.dealing().is_none() && machine.state.campaign.shown.talk.is_none();
    let is_alone = machine.online.role == Role::Alone;
    if let Some(chest) = module.ahead.chest
        && is_free
        && is_alone
        && machine.keys.clicks(USE)
        && let Err(why) = machine.open_chest(chest)
    {
        module.said.push(why.to_string());
    }
}

/// Looks at what is before the player now.
pub(crate) fn look_ahead(module: &mut Module, ground: &dyn Ground) {
    let mission = module.machine.mission.as_ref();
    let player = mission.and_then(|mission| Some((mission, mission.player?)));
    let player = player.filter(|(mission, own)| mission.agents.is_alive(*own));
    let what = player.map_or((None, None), |(mission, own)| {
        let hides = |kind: i64| module.hidden_hints.contains(&kind);
        let prop = mission.usable_for(ground, own).and_then(|thing| mission.things.get(thing));
        let prop = prop.filter(|prop| {
            let kind = usize::try_from(prop.kind).ok().and_then(|at| mission.rules.props.get(at));
            let breaks = kind.is_some_and(PropKind::is_destructible);
            !hides(if breaks { HINT_BREAKABLE } else { HINT_PROP })
        });
        let person = mission.person_ahead(own);
        let person = person.filter(|other| mission.relation(own, *other) >= 0);
        let person = person.filter(|_| !hides(HINT_PERSON));
        (prop.map(|prop| prop.kind), person)
    });
    let chest = player.and_then(|(mission, own)| chest_before(mission, ground, own));
    // The words come from a script, which does not have to run each time.
    if module.ahead.what != what || module.ahead.chest != chest {
        let name = match (chest, what) {
            (Some(_), (None, None)) if !module.hidden_hints.contains(&HINT_PROP) => {
                module.word("ui_chest", "Chest")
            }
            _ => name(&mut module.machine, what.0, what.1),
        };
        module.ahead = Ahead { what, chest, name };
    }
}

/// How something can be used, or the name of somebody.
fn name(machine: &mut Machine, prop: Option<i64>, person: Option<AgentId>) -> String {
    if let Some(text) = prop.and_then(|prop| machine.use_text(prop)).filter(|text| !text.is_empty())
    {
        return text;
    }
    let origins = machine.mission.as_ref().map(|mission| &mission.agents.origins);
    let troop = person.and_then(|agent| Some(origins?.get(agent)?.troop));
    let troop = troop.and_then(|troop| usize::try_from(troop).ok());
    let troop = troop.and_then(|at| machine.state.campaign.troops.get(at));
    troop.map(|troop| troop.name.clone()).unwrap_or_default()
}
