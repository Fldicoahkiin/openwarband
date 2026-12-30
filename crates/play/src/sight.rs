//! What the scripts of a module do to the picture of a mission, and what they get to know of it.

use crate::{Change, Event, Module, View, World};
use glam::{Affine3A, DVec3, Vec3};
use openwarband_mission::AgentId;
use openwarband_script::{Eye, Position, Sight};

/// The bone of the head, by `hb_head` in `header_common.py`.
const HEAD: usize = 9;
/// Metres from that bone to between the eyes, upwards and to the front.
const EYES: [f64; 2] = [0.1, 0.12];

impl View {
    /// The same as scripts have it.
    fn eye(&self) -> Eye {
        let front = self.forward().as_vec3();
        let (sin, cos) = (self.yaw.sin() as f32, self.yaw.cos() as f32);
        let right = Vec3::new(cos, sin, 0.0);
        let axes = [right, front, right.cross(front)].map(|axis| axis.to_array());
        let at = Position { place: self.place.as_vec3().to_array(), axes };
        Eye { at, aperture: self.fov.to_degrees() as f32 }
    }

    /// Where a script looks from. It cannot tilt the picture to a side.
    fn of(eye: &Eye) -> Self {
        let [x, y, z] = eye.at.axes[1].map(f64::from);
        // Straight up or down, the upper edge of the picture says where the front is.
        let [x, y] = match x.hypot(y) > 1e-3 {
            true => [x, y],
            false => [0, 1].map(|n: usize| f64::from(eye.at.axes[2][n]) * -z),
        };
        Self {
            place: Vec3::from(eye.at.place).as_dvec3(),
            yaw: (-x).atan2(y),
            pitch: z.clamp(-1.0, 1.0).asin(),
            fov: f64::from(eye.height()),
        }
    }
}

impl World {
    /// What scripts do to the picture of the mission that goes on.
    pub fn sight(&self) -> Option<&Sight> {
        let machine = &self.module.as_ref()?.machine;
        machine.mission.is_some().then_some(&machine.sight)
    }

    /// Whether the picture shows what somebody of the mission sees.
    pub fn sees_through(&self, agent: AgentId) -> bool {
        let sight = self.sight().filter(|sight| sight.first_person && !sight.leads());
        sight.is_some() && self.mission().is_some_and(|m| m.player == Some(agent))
    }

    /// The place among his things of an item of this kind that somebody of the mission has where one sees it.
    pub fn shown_item(&self, agent: AgentId, kind: u32) -> Option<usize> {
        let items = &self.mission()?.agents.gear.get(agent)?.items;
        let mut places = items.iter().enumerate();
        let own = |(place, item): (usize, &Option<openwarband_mission::Item>)| {
            (item.as_ref()?.kind == kind && self.shows(agent, place)).then_some(place)
        };
        places.find_map(own)
    }

    /// Where a prop of the mission is, if it is to be seen.
    pub fn prop_place(&self, prop: i64) -> Option<Affine3A> {
        let things = &self.mission()?.things;
        let thing = things.get(things.find(prop)?).filter(|thing| thing.visible)?;
        let frame = thing.frame();
        Some(Affine3A::from_mat3_translation(frame.axes, frame.at))
    }

    /// The eyes of the player, if the picture is to be taken from there.
    pub(crate) fn eyes(&self) -> Option<DVec3> {
        self.sight().filter(|sight| sight.first_person)?;
        let mission = self.mission()?;
        let player = mission.player.filter(|player| mission.agents.is_alive(*player))?;
        let stand = self.stand(player, 1.0)?;
        let head = stand.place.transform_point3a(stand.bones.get(HEAD)?.translation);
        let [yaw, _] = self.camera_looks();
        let ahead = DVec3::new(-yaw.sin(), yaw.cos(), 0.0);
        Some(Vec3::from(head).as_dvec3() + DVec3::Z * EYES[0] + ahead * EYES[1])
    }

    /// Tells the scripts what the player sees in this step.
    pub(crate) fn tell_sight(&self, module: &mut Module, events: &[Event]) {
        let sight = &mut module.machine.sight;
        for event in events.iter().filter(|event| event.key.name() == "window") {
            if let Change::Move([width, height]) = event.change
                && width >= 1.0
                && height >= 1.0
            {
                sight.aspect = (width / height) as f32;
            }
        }
        sight.seen = self.view_of_engine().eye();
    }

    /// Takes the picture from where a script wants to have it, or from above the map.
    pub(crate) fn follow_sight(&mut self, module: &Module) {
        let sight = &module.machine.sight;
        let leads = module.machine.mission.is_some() && sight.leads();
        let view = leads.then(|| View::of(&sight.eye(sight.seen)));
        self.lead(view.or_else(|| self.overlook.seen(module)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_comes_back_from_scripts_as_it_was() {
        for (yaw, pitch) in [(0.0, 0.0), (1.0, 0.7), (-2.5, -1.2), (3.0, 0.1)] {
            let view = View { place: DVec3::new(3.0, -5.0, 2.0), yaw, pitch, fov: 0.9 };
            let back = View::of(&view.eye());
            assert!((back.yaw - yaw).abs() < 1e-5 && (back.pitch - pitch).abs() < 1e-5, "{back:?}");
            assert!((back.fov - 0.9).abs() < 1e-5 && back.place == view.place);
        }
        // Down along the wall of a tower, with the upper edge towards +X.
        let axes = [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]];
        let down = View::of(&Eye { at: Position { place: [0.0; 3], axes }, aperture: 75.0 });
        assert!((down.yaw + std::f64::consts::FRAC_PI_2).abs() < 1e-5, "{down:?}");
    }
}
