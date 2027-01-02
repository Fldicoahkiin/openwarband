//! What scripts can do with the present scene, apart from the people and things in it.

use crate::{
    dressing::Brought,
    machine::{Does, Given, Machine},
    points::Point,
    state::Kind,
};
use openwarband_mission::{AgentId, ThingId};
use std::collections::{BTreeSet, HashMap};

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

/// What `game_get_skill_modifier_for_troop` has answered, and at which time of the mission.
#[derive(Clone, Debug, Default)]
pub(crate) struct Added {
    pub time: f64,
    pub known: HashMap<(i64, i64), i64>,
}

/// What scripts have set for the present scene.
#[derive(Clone, Debug, Default)]
pub(crate) struct SceneState {
    /// What a script gives troops more of their skills in the present step, by the numbers of both.
    pub added: Added,
    /// Nothing moves.
    pub stands_still: bool,
    /// Where the next one comes in at each entry point, and how many steps the mission has had.
    pub points: Vec<Point>,
    pub steps: u64,
    /// Who touches which prop.
    pub touching: BTreeSet<(AgentId, ThingId)>,
    /// What the player came with.
    pub brought: Brought,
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

impl Machine {
    /// Lets the troop that is named first live somewhere else, see [`crate::Campaign::homes`].
    fn move_home(&mut self, v: Given, home: i64) -> bool {
        if self.has(Kind::Troop, v, 0) {
            self.state.campaign.homes.insert(self.get(v, 0), home);
        }
        true
    }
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
        let (scene, entry) = (m.get(v, 1), m.get(v, 2));
        m.move_home(v, scene & 0xffff | (entry & 0xff) << 16)
    }),
    // Wherever it lives, as in the original.
    ("remove_troop_from_site", |m, v| m.move_home(v, 0)),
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
        let number = usize::try_from(m.get(v, 0)).ok();
        number.into_iter().for_each(|number| m.move_point(number, m.steps_left()));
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
