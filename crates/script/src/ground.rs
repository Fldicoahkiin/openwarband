//! Operations that ask the ground and the walls of a scene. Whoever shows the scene gives it to the machine as
//! [`Machine::ground`]. Without it, nothing is in the way of anything, and every place is as high as it is.

use crate::{
    Position,
    machine::{Does, Given, Machine},
};
use glam::{Mat3, Vec3, Vec3Swizzles};
use openwarband_mission::{Frame, Ground, Touch, on_what};

/// Metres that a place may be below the ground that it stands on.
const SLACK: f32 = 0.05;
/// What a question to the ground costs at least, in operations.
const QUESTION: usize = 8;
/// Metres that a ray goes if a script does not say how many, and at most.
const FAR: f32 = 10_000.0;

impl Machine {
    /// Asks the ground something. Everything that it has to look at for this counts as an operation.
    pub(crate) fn ask_ground<T>(
        &mut self,
        ask: impl FnOnce(&dyn Ground) -> Option<T>,
    ) -> Option<T> {
        let ground = self.ground.clone()?;
        let before = ground.looked();
        let answer = ask(&*ground);
        let looked = ground.looked().saturating_sub(before);
        self.look(QUESTION + usize::try_from(looked).unwrap_or(usize::MAX - QUESTION));
        answer
    }

    /// The first surface on the way from one place to another one.
    pub(crate) fn touches(&mut self, from: Vec3, to: Vec3) -> Option<Touch> {
        self.ask_ground(|ground| ground.touches(from, to))
    }

    /// The height of the ground at a place: of what is below it, or of the bare ground if it is under that.
    fn ground_below(&mut self, at: Vec3) -> Option<f32> {
        let found = self.touches(at + Vec3::Z * SLACK, at - Vec3::Z * FAR);
        found.map(|touch| touch.at.z).or_else(|| self.terrain(at))
    }

    /// Brings the place in a register to the height of the ground.
    pub(crate) fn lower_to_ground(&mut self, given: Given, at: usize) {
        let mut position = self.position(given, at);
        if let Some(height) = self.ground_below(position.place.into()) {
            position.place[2] = height;
            self.put_position(given, at, position);
        }
    }

    /// The height of the bare ground at a place.
    pub(crate) fn terrain(&mut self, at: Vec3) -> Option<f32> {
        self.ask_ground(|ground| ground.terrain(at.xy()))
    }
}

/// Writes how high a place is above something.
fn above(m: &mut Machine, v: Given, height: fn(&mut Machine, Vec3) -> Option<f32>) -> bool {
    let at = Vec3::from(m.position(v, 1).place);
    let ground = height(m, at).unwrap_or(at.z);
    m.put_real(v, 0, f64::from(at.z - ground))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("position_set_z_to_ground_level", |m, v| {
        m.lower_to_ground(v, 0);
        true
    }),
    ("position_get_distance_to_ground_level", |m, v| above(m, v, Machine::ground_below)),
    ("position_get_distance_to_terrain", |m, v| above(m, v, Machine::terrain)),
    ("position_has_line_of_sight_to_position", |m, v| {
        let [from, to] = [0, 1].map(|n| Vec3::from(m.position(v, n).place));
        m.touches(from, to).is_none()
    }),
    ("cast_ray", |m, v| {
        let Some([_, ray]) = m.known_positions(v, [1, 2]) else { return true };
        let ray = Frame::from(ray);
        let far = m.values(v).real(3);
        let far = if far == 0.0 { FAR } else { far };
        let way = ray.axes.y_axis.normalize_or_zero() * far.clamp(-FAR, FAR);
        let touch = m.touches(ray.at, ray.at + way);
        let thing = touch.and_then(|touch| touch.thing);
        m.put(v, 0, thing.map_or(-1, |thing| thing as i64));
        let Some(Touch { at, normal, .. }) = touch else { return false };
        // It looks at the surface.
        let ahead = -normal;
        let right = ahead.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
        let axes = Mat3::from_cols(right, ahead, right.cross(ahead));
        m.put_position(v, 1, Position::from(Frame { at, axes }))
    }),
    ("scene_prop_has_agent_on_it", |m, v| {
        let (Some(thing), Some(agent)) = (m.prop(v, 0), m.whom(v, 1)) else { return false };
        let at = m.mission.as_ref().map(|mission| mission.agents.frame(agent).at);
        let on = at.and_then(|at| m.ask_ground(|ground| on_what(ground, at)));
        on == Some(thing)
    }),
];
