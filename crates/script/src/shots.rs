//! What scripts hear of missiles, and what they can do with them.

use crate::{
    battle::{ON_MISSILE_HIT, ON_WEAPON_ATTACK},
    machine::{Does, Machine},
    state::Position,
    triggers::{Happened, Place},
};
use glam::{Mat3, Vec3};
use openwarband_mission::{Frame, Item, Missile};

/// `ti_on_init_missile` and `ti_on_missile_dive` in the additions of WSE2 to `header_triggers.py`.
const ON_INIT_MISSILE: i64 = -101;
const ON_MISSILE_DIVE: i64 = -104;

fn about(item: Item) -> [i64; 2] {
    [item.kind.into(), item.modifier.into()]
}

/// What the triggers of a missile get.
fn values(missile: &Missile) -> Vec<i64> {
    let ([weapon, weapon_modifier], [item, modifier]) =
        (about(missile.weapon), about(missile.item));
    vec![missile.by as i64, weapon, weapon_modifier, item, modifier, missile.number.into()]
}

/// Where it is, looking the way it flies.
fn place(missile: &Missile) -> Position {
    let ahead = missile.flies.normalize_or(Vec3::Y);
    let side = ahead.cross(Vec3::Z).normalize_or(Vec3::X);
    let axes = Mat3::from_cols(side, ahead, side.cross(ahead));
    Position::from(Frame { at: missile.at, axes })
}

impl Machine {
    pub(crate) fn tell_shot(&mut self, missile: &Missile) {
        let at = self.mission.as_ref().map(|mission| mission.agents.frame(missile.by));
        let told = Happened {
            kind: ON_WEAPON_ATTACK,
            values: vec![missile.by as i64],
            positions: at.map(|at| (1, Position::from(at))).into_iter().collect(),
            ..Happened::default()
        };
        self.happen(Place::Item(missile.weapon.kind), &told);
        self.event(Place::Item(missile.item.kind), ON_INIT_MISSILE, &values(missile));
        // The parameters as the module of Persistent World names them.
        let [weapon, _] = about(missile.weapon);
        let given = [missile.by as i64, weapon, weapon, missile.item.kind.into()];
        self.consult("game_missile_launch", &given);
    }

    /// Something that was shot has met the scene, and lies there unless its trigger takes it away.
    pub(crate) fn tell_landing(&mut self, missile: &Missile) {
        let told = Happened {
            kind: ON_MISSILE_HIT,
            values: vec![missile.by as i64],
            positions: vec![(1, place(missile))],
            ..Happened::default()
        };
        self.removes_missile = false;
        self.happen(Place::Item(missile.item.kind), &told);
        if std::mem::take(&mut self.removes_missile)
            && let Some(mission) = &mut self.mission
        {
            mission.missiles.retain(|own| own.number != missile.number);
        }
    }

    pub(crate) fn tell_dive(&mut self, missile: &Missile) {
        let at = place(missile);
        if let Some(register) = self.state.positions.get_mut(1) {
            *register = at;
        }
        let ([weapon, weapon_modifier], [item, modifier]) =
            (about(missile.weapon), about(missile.item));
        // In the order of `module_scripts_addon.py` of WSE2.
        let by = missile.by as i64;
        let given = [item, weapon, by, modifier, weapon_modifier, missile.number.into()];
        self.consult("game_missile_dives_into_water", &given);
        let told = Happened {
            kind: ON_MISSILE_DIVE,
            values: values(missile),
            positions: vec![(0, at)],
            ..Happened::default()
        };
        self.happen(Place::Item(missile.item.kind), &told);
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("missile_is_valid", |m, v| {
        let number = m.get(v, 0);
        m.look(m.mission.as_ref().map_or(0, |mission| mission.missiles.len()));
        m.mission.as_ref().is_some_and(|mission| mission.missile(number).is_some())
    }),
    ("missile_get_cur_position", |m, v| {
        let number = m.get(v, 1);
        m.look(m.mission.as_ref().map_or(0, |mission| mission.missiles.len()));
        let at = m.mission.as_ref().and_then(|mission| mission.missile(number)).map(place);
        at.is_none_or(|at| m.put_position(v, 0, at))
    }),
    ("missile_remove", |m, v| {
        let number = m.get(v, 0);
        m.look(m.mission.as_ref().map_or(0, |mission| mission.missiles.len()));
        m.with_mission(|mission| {
            mission.missiles.retain(|own| own.lies || i64::from(own.number) != number);
        })
    }),
];
