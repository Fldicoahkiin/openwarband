//! Where pictures are taken from: by a script, or else by the engine from behind a body.

use crate::{Change, Event, Scene};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Angles are in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub place: DVec3,
    /// 0 looks towards +Y, and it grows to the left.
    pub yaw: f64,
    /// 0 is level, and it grows upwards.
    pub pitch: f64,
    /// From the lower to the upper edge of the picture.
    pub fov: f64,
}

impl View {
    pub fn forward(&self) -> DVec3 {
        let ((sin, cos), (rise, level)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        DVec3::new(-sin * level, cos * level, rise)
    }

    /// Part of the way to another view, turning the shorter way.
    fn towards(&self, other: &Self, part: f64) -> Self {
        let turn = (other.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        Self {
            place: self.place.lerp(other.place, part),
            yaw: self.yaw + turn * part,
            pitch: self.pitch + (other.pitch - self.pitch) * part,
            fov: self.fov + (other.fov - self.fov) * part,
        }
    }
}

const FOV: f64 = 50.0 * PI / 180.0;
/// Radians for one count of the mouse.
const TURN: f64 = 0.0022;
const FAR: f64 = 5.0;

/// The engine's own camera. It turns with the mouse, step by step, so that it is in the same place
/// however many pictures there are.
#[derive(Clone, Copy, Debug)]
struct Follower {
    yaw: f64,
    pitch: f64,
    /// What it looks at.
    middle: DVec3,
    fov: f64,
}

impl Follower {
    fn view(&self, scene: &Scene) -> View {
        let Self { yaw, pitch, middle, fov } = *self;
        let mut view = View { place: middle, yaw, pitch, fov };
        let back = view.forward() * -FAR;
        let free =
            scene.sweep(self.middle - DVec3::Z * 0.2, 0.2, 0.4, back).map_or(1.0, |h| h.share);
        view.place += back * free;
        view
    }
}

/// Views that belong to steps, with what is needed to show pictures between them.
#[derive(Clone, Copy, Debug)]
struct Stepped {
    before: View,
    now: View,
    step: u64,
}

impl Stepped {
    fn new(view: View, step: u64) -> Self {
        Self { before: view, now: view, step }
    }

    fn next(&mut self, view: View, step: u64) {
        if self.step != step {
            // Nothing leads here from a view that is older than one step.
            self.before = if self.step + 1 == step { self.now } else { view };
            self.step = step;
        }
        self.now = view;
    }

    fn at(&self, step: u64, part: f64) -> View {
        if self.step == step { self.before.towards(&self.now, part) } else { self.now }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    follower: Follower,
    own: Stepped,
    /// Where the scripts of the module want it, which plugins can change.
    led: Option<Stepped>,
    /// What a script gave during steps, and what it gave last otherwise.
    stepped: Option<Stepped>,
    given: Option<View>,
}

impl Default for Camera {
    fn default() -> Self {
        let middle = DVec3::new(0.0, 0.0, 1.2);
        let follower = Follower { yaw: 0.0, pitch: -0.15, middle, fov: FOV };
        let own = Stepped::new(follower.view(&Scene::default()), 0);
        Self { follower, own, led: None, stepped: None, given: None }
    }
}

impl Camera {
    /// Moves the engine's own camera. `body` is where the first body is.
    pub fn step(&mut self, step: u64, events: &[Event], body: Option<DVec3>, scene: &Scene) {
        let own = &mut self.follower;
        for event in events.iter().filter(|e| e.key.name() == "mouse") {
            if let Change::Move([right, down]) = event.change {
                own.yaw = (own.yaw - right * TURN + PI).rem_euclid(TAU) - PI;
                own.pitch = (own.pitch - down * TURN).clamp(-1.3, 1.3);
            }
        }
        if let Some(body) = body {
            let goal = body + DVec3::Z * 0.4;
            let near = goal.distance_squared(own.middle) < 25.0;
            own.middle = if near { own.middle.lerp(goal, 0.25) } else { goal };
        }
        let view = own.view(scene);
        self.own.next(view, step);
    }

    /// Looks from here in this step, instead of from behind somebody.
    pub fn see_from(&mut self, step: u64, eyes: DVec3) {
        let Follower { yaw, pitch, fov, .. } = self.follower;
        self.own.next(View { place: eyes, yaw, pitch, fov }, step);
    }

    /// How much the engine's own camera sees from the lower to the upper edge of the picture. Without a number it is
    /// as usual.
    pub fn open(&mut self, fov: Option<f64>) {
        self.follower.fov = fov.unwrap_or(FOV);
    }

    /// What the module wants to have in this step. Nothing gives the camera back to the engine.
    pub fn lead(&mut self, step: u64, view: Option<View>) {
        match (&mut self.led, view) {
            (_, None) => self.led = None,
            (Some(led), Some(view)) => led.next(view, step),
            (None, Some(view)) => self.led = Some(Stepped::new(view, step)),
        }
    }

    /// What a step would see if the module wanted nothing.
    pub fn unled(&self, step: u64) -> View {
        Self { led: None, ..*self }.in_step(step)
    }

    /// Where the engine's own camera looks: to the left of +Y, and upwards.
    pub fn looks(&self) -> [f64; 2] {
        [self.follower.yaw, self.follower.pitch]
    }

    /// Where the engine's own camera is before there is a body to follow.
    pub fn start(&mut self, middle: DVec3, yaw: f64, scene: &Scene) {
        (self.follower.middle, self.follower.yaw) = (middle, yaw);
        self.own = Stepped::new(self.follower.view(scene), 0);
    }

    pub fn set_in_step(&mut self, step: u64, view: View) {
        self.given = None;
        match &mut self.stepped {
            Some(stepped) => stepped.next(view, step),
            None => self.stepped = Some(Stepped::new(view, step)),
        }
    }

    pub fn set(&mut self, view: View) {
        self.given = Some(view);
    }

    /// Gives the camera back to the engine.
    pub fn release(&mut self) {
        (self.stepped, self.given) = (None, None);
    }

    /// What a step sees. If the step before gave a view it is that one, so that nothing that a
    /// picture did to the camera can change what happens.
    pub fn in_step(&self, step: u64) -> View {
        match (self.stepped, self.given) {
            (Some(stepped), _) if stepped.step + 1 >= step => stepped.now,
            (_, Some(given)) => given,
            (Some(stepped), None) => stepped.now,
            (None, None) => self.led.as_ref().unwrap_or(&self.own).now,
        }
    }

    /// What a picture shows, `part` of the way from the step before `step` to `step`.
    pub fn in_frame(&self, step: u64, part: f64) -> View {
        match (self.given, &self.stepped) {
            (Some(given), _) => given,
            (None, Some(stepped)) => stepped.at(step, part),
            (None, None) => self.led.as_ref().unwrap_or(&self.own).at(step, part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(yaw: f64) -> View {
        View { place: DVec3::X * yaw, yaw, pitch: 0.0, fov: 1.0 }
    }

    #[test]
    fn angles_turn_left_and_up() {
        let look = |yaw: f64, pitch: f64| View { yaw, pitch, ..view(0.0) }.forward();
        assert!(look(0.0, 0.0).distance(DVec3::Y) < 1e-12);
        assert!(look(PI / 2.0, 0.0).distance(-DVec3::X) < 1e-12);
        assert!(look(0.0, PI / 2.0).distance(DVec3::Z) < 1e-12);
    }

    #[test]
    fn views_of_steps_are_joined_the_shorter_way() {
        let mut camera = Camera::default();
        camera.set_in_step(1, view(3.0));
        camera.set_in_step(2, view(-3.0));
        let half = camera.in_frame(2, 0.5);
        assert!((half.yaw - PI).abs() < 1e-9, "{half:?}");
        assert_eq!(camera.in_frame(2, 1.0).place, view(-3.0).place);
    }

    #[test]
    fn a_view_for_a_picture_does_not_change_what_steps_see() {
        let mut camera = Camera::default();
        camera.set_in_step(1, view(1.0));
        camera.set(view(1.1));
        assert_eq!((camera.in_frame(1, 0.5), camera.in_step(2)), (view(1.1), view(1.0)));
        // Without views from steps, a step sees the last one there was.
        assert_eq!(camera.in_step(5), view(1.1));
        camera.release();
        assert!(camera.in_step(5) != view(1.1) && camera.in_frame(5, 0.0) != view(1.1));
    }

    #[test]
    fn plugins_change_what_a_module_wants() {
        let mut camera = Camera::default();
        let own = camera.in_step(1);
        camera.lead(1, Some(view(1.0)));
        camera.lead(2, Some(view(2.0)));
        assert_eq!((camera.in_frame(2, 0.5).yaw, camera.in_step(2)), (1.5, view(2.0)));
        assert_eq!(camera.unled(2), own);
        camera.set_in_step(2, view(3.0));
        assert_eq!(camera.in_step(2), view(3.0));
        camera.release();
        camera.lead(3, None);
        assert_eq!(camera.in_step(3), own);
    }

    #[test]
    fn the_engines_camera_stays_on_this_side_of_a_wall() {
        let mut scene = Scene::default();
        // Behind the body, which faces +Y.
        let c = [[-9.0, -2.0, -9.0], [9.0, -2.0, -9.0], [0.0, -2.0, 30.0]].map(glam::Vec3::from);
        scene.add_shape(&c, "stone");
        let mut camera = Camera::default();
        for step in 1..200 {
            camera.step(step, &[], Some(DVec3::Z), &scene);
        }
        let place = camera.in_step(200).place;
        assert!(place.y > -1.9 && place.y < -1.7, "{place}");
    }
}
