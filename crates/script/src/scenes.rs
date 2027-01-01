//! What scripts can do with the present scene, apart from the people and things in it.

use crate::{
    armies::SCENE_SOURCE,
    battle::{APART, Comes, ROW, ROWS_APART, Record},
    dressing::Brought,
    machine::{Does, Given, Machine},
};
use glam::Vec3;
use openwarband_mission::{AgentId, Entry, Frame, ThingId};
use std::collections::{BTreeMap, BTreeSet};

/// Troops that may live in all scenes together.
const MOST_RESIDENTS: usize = 1 << 14;

/// How blows meet allies and props, in hundredths of the animation: before and behind that they pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touching {
    pub allies: [i64; 2],
    /// For blows from below, the right, the left and above.
    pub props: [[i64; 2]; 4],
    /// Horses are hurt by those of their own side.
    pub horses: bool,
}

impl Default for Touching {
    fn default() -> Self {
        Self { allies: [45, 60], props: [[40, 80], [40, 80], [40, 80], [40, 75]], horses: true }
    }
}

/// What scripts have set for the present scene.
#[derive(Clone, Debug, Default)]
pub(crate) struct SceneState {
    /// Nothing moves.
    pub stands_still: bool,
    /// Where entry points were at first, and how often each was moved on.
    shifted: BTreeMap<i64, (Frame, i64)>,
    /// Who touches which prop.
    pub touching: BTreeSet<(AgentId, ThingId)>,
    /// What the player came with.
    pub brought: Brought,
}

impl SceneState {
    /// Where an entry point stood before it was moved on, if it was.
    pub(crate) fn begun(&self, entry: i64) -> Option<Frame> {
        self.shifted.get(&entry).map(|(first, _)| *first)
    }
}

/// Where the one with this number of a group stands: to the right of the first one, and behind him once the row is full.
/// Every other row begins half a place to the left.
pub(crate) fn in_group(first: Frame, number: i64) -> Frame {
    let (column, row) = (number % ROW, number / ROW);
    let right = column as f32 - if row % 2 == 1 { 0.5 } else { 0.0 };
    let offset = Vec3::new(right * APART, -(row as f32) * ROWS_APART, 0.0);
    Frame { at: first.at + first.axes * offset, ..first }
}

impl Machine {
    /// Lets the troops come that scripts have put into this scene. False if there is no more room.
    pub(crate) fn bring_residents(&mut self, scene: i64, records: &[Record]) -> bool {
        for (line, record) in records.iter().enumerate() {
            let line = line as i64;
            let residents = self.state.campaign.residents.get(&(scene, line));
            let Some(residents) = residents.filter(|_| record.flags & SCENE_SOURCE != 0) else {
                continue;
            };
            for (number, troop) in (0..).zip(residents.clone()) {
                let entry = self.mission.as_ref().and_then(|mission| mission.entry(record.entry));
                let Some(entry) = entry else { break };
                let at = in_group(entry.frame, number);
                let (team, record) = (record.team(), Some(record));
                let who = Comes {
                    troop,
                    at,
                    team,
                    entry: line,
                    dna: None,
                    record,
                    player: None,
                    party: -1,
                    group: None,
                };
                if !self.bring(&who) {
                    return false;
                }
            }
        }
        true
    }
}

fn store(m: &mut Machine, v: Given, value: i64) -> bool {
    m.put(v, 0, value);
    true
}

/// Two shares of an animation, the lower one first.
/// Two shares in hundredths, or nothing if one of them is none.
fn band(m: &Machine, v: Given, at: usize) -> Option<[i64; 2]> {
    let ends = [m.get(v, at), m.get(v, at + 1)];
    ends.iter().all(|end| (0..=100).contains(end)).then_some(ends)
}

impl Touching {
    /// For which shares of a strike it meets props, where that is not as usual.
    pub(crate) fn of_props(&self) -> [Option<[f32; 2]>; 4] {
        let usual = Self::default().props;
        std::array::from_fn(|way| {
            let own = self.props[way];
            (own != usual[way]).then(|| own.map(|end| end as f32 / 100.0))
        })
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("add_troop_to_site", |m, v| {
        let (troop, scene, entry) = (m.get(v, 0), m.get(v, 1), m.get(v, 2));
        let residents = &mut m.state.campaign.residents;
        let count: usize = residents.values().map(Vec::len).sum();
        let is_new = residents.get(&(scene, entry)).is_none_or(|own| !own.contains(&troop));
        if is_new && count < MOST_RESIDENTS {
            residents.entry((scene, entry)).or_default().push(troop);
        }
        m.look(count);
        true
    }),
    ("remove_troop_from_site", |m, v| {
        let (troop, scene) = (m.get(v, 0), m.get(v, 1));
        m.look(m.state.campaign.residents.len());
        for ((of, _), troops) in &mut m.state.campaign.residents {
            if *of == scene {
                troops.retain(|own| *own != troop);
            }
        }
        m.state.campaign.residents.retain(|_, troops| !troops.is_empty());
        true
    }),
    ("store_cur_mission_template_no", |m, v| {
        store(m, v, m.mission.as_ref().map_or(-1, |mission| mission.template.into()))
    }),
    // As long as the player lives, the camera is with him.
    // Whoever has fallen looks at himself, and the camera goes to nobody else.
    ("get_spectated_agent_no", |m, v| store(m, v, -1)),
    ("stop_time", |m, v| {
        let stops = m.get(v, 0) != 0;
        if m.online.role == crate::Role::Alone && m.may_cheat() {
            m.scene.stands_still = stops;
        }
        true
    }),
    ("get_water_level", |m, v| {
        let scene = m.mission.as_ref().map(|mission| mission.scene);
        let level = scene.and_then(|scene| m.scene_water(scene)).unwrap_or(0.0);
        m.put_real(v, 0, level)
    }),
    ("get_camera_position", |m, v| {
        let at = m.sight.eye(m.sight.seen).at;
        m.put_position(v, 0, at)
    }),
    ("shift_entry_point", |m, v| {
        let number = m.get(v, 0);
        let Some(mission) = &mut m.mission else { return true };
        let Some(entry) = mission.entry(number) else { return true };
        let (first, count) = m.scene.shifted.entry(number).or_insert((entry.frame, 0));
        *count += 1;
        let frame = in_group(*first, *count);
        mission.set_entry(number, Entry { frame, ..entry });
        true
    }),
    ("set_ally_collision_threshold", |m, v| {
        m.touching.allies = band(m, v, 0).unwrap_or(m.touching.allies);
        true
    }),
    ("set_prop_collision_threshold", |m, v| {
        let (direction, band) = (usize::try_from(m.get(v, 0)), band(m, v, 1));
        let own = direction.ok().and_then(|at| m.touching.props.get_mut(at));
        if let Some((own, band)) = own.zip(band) {
            *own = band;
        }
        if let Some(mission) = &mut m.mission {
            mission.meets_props = m.touching.of_props();
        }
        true
    }),
    ("set_horse_friendly_fire", |m, v| {
        m.touching.horses = m.get(v, 0) != 0;
        true
    }),
    ("store_zoom_amount", |m, v| m.put_real(v, 0, m.zoom)),
    ("set_zoom_amount", |m, v| {
        m.zoom = m.real(v, 0).clamp(0.01, 100.0);
        true
    }),
];
