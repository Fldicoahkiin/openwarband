//! What is there.

use crate::{Character, Desk, Done, list, log, needs_test, number, object, round, told, words};
use glam::DVec3;
use openwarband_play::{Play, Scene, View, World};
use openwarband_version::VERSION;
use openwarband_words::{Words, say};
use serde_json::{Map, Value, json};

/// Something that stands in the scene, with the corners of the box around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub name: String,
    pub low: DVec3,
    pub high: DVec3,
}

/// The eight directions, clockwise.
const AROUND: [&str; 8] =
    ["ahead", "ahead_right", "right", "back_right", "back", "back_left", "left", "ahead_left"];

impl Thing {
    pub fn middle(&self) -> DVec3 {
        (self.low + self.high) / 2.0
    }

    /// How far its box is from a place.
    pub fn away(&self, from: DVec3) -> f64 {
        from.distance(from.clamp(self.low, self.high))
    }

    /// Whether some part of it can be seen from here, with nothing in between.
    fn is_seen(&self, scene: &Scene, eye: DVec3) -> bool {
        let (middle, half) = (self.middle(), (self.high - self.low) / 2.0);
        let points = [DVec3::ZERO, DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y, DVec3::Z];
        let low = self.low - 0.3;
        let high = self.high + 0.3;
        points.iter().any(|side| {
            let way = middle + half * *side * 0.8 - eye;
            scene
                .ray(eye, way)
                .is_none_or(|hit| hit.point.cmpge(low).all() && hit.point.cmple(high).all())
        })
    }
}

/// Degrees to turn to the right to look from here to there.
pub fn to_the_right(view: &View, from: DVec3, to: DVec3) -> f64 {
    let way = to - from;
    let left = (-way.x).atan2(way.y) - view.yaw;
    -(left + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU).to_degrees() + 180.0
}

impl Desk {
    /// Things whose names have this text in them, the nearest first. A player only gets those that can
    /// be seen from the character or from where the picture is taken.
    fn things_near(&self, world: &World, from: DVec3, within: f64, name: &str) -> Vec<usize> {
        let near = |&i: &usize| {
            let thing = &self.things[i];
            thing.away(from) <= within && thing.name.contains(name)
        };
        let mut found: Vec<usize> = (0..self.things.len()).filter(near).collect();
        found.sort_by(|a, b| {
            let away = |i: &usize| self.things[*i].away(from);
            away(a).total_cmp(&away(b)).then(a.cmp(b))
        });
        if !self.access.sees_all() {
            let eyes = [from + DVec3::Z * 1.6, world.view_of_step().place];
            found.retain(|&i| eyes.iter().any(|eye| self.things[i].is_seen(&world.scene, *eye)));
        }
        found
    }

    pub fn look(&mut self, play: &mut Play, arguments: &Map<String, Value>) -> Done {
        let parts = list(arguments, "what")
            .unwrap_or_else(|| vec!["character", "around", "things", "plugins"]);
        let wants = |part: &str| parts.contains(&part);
        let within = number(arguments, "within").unwrap_or(30.0);
        let world = play.plugins.world();
        let view = world.view_of_step();
        let character = Character::find(&world);
        let mut told = object(json!({ "engine": VERSION, "scene": self.place }));
        if wants("character") {
            let character = character.as_ref().map(|character| {
                let ground = world.scene.ground(character.foot + DVec3::Z * 0.5, 200.0);
                json!({
                    "place": self::told(character.foot),
                    "ground": ground.map(|ground| world.scene.material(ground.material).to_owned()),
                    "height": character.height.map(round),
                    "looks": self::told(view.forward()),
                })
            });
            told.insert("character".into(), character.unwrap_or(Value::Null));
        }
        let from = character.as_ref().map_or(view.place, |character| character.foot);
        if wants("around") {
            let way = |i: usize| {
                let turn = view.yaw - (i as f64) * std::f64::consts::FRAC_PI_4;
                let way = DVec3::new(-turn.sin(), turn.cos(), 0.0) * within;
                // A little above the ground, so that steps and slopes are no walls.
                let hit = world.scene.sweep(from + DVec3::Z * 0.5, 0.3, 1.3, way);
                hit.map(|hit| round(hit.share * within))
            };
            let around =
                AROUND.iter().enumerate().map(|(i, name)| ((*name).to_owned(), json!(way(i))));
            told.insert("around".into(), Value::Object(around.collect()));
        }
        if wants("things") {
            let name = words(arguments, "name").unwrap_or_default();
            let found = self.things_near(&world, from, within, name);
            let most = number(arguments, "most").unwrap_or(8.0) as usize;
            let list: Vec<Value> = found
                .iter()
                .take(most)
                .map(|&i| {
                    let thing = &self.things[i];
                    json!({
                        "thing": i,
                        "name": thing.name,
                        "place": self::told(thing.middle().with_z(thing.low.z)),
                        "size": self::told(thing.high - thing.low),
                        "metres": round(thing.away(from)),
                        "right": to_the_right(&view, from, thing.middle()).round(),
                    })
                })
                .collect();
            told.insert("more_things".into(), (found.len() - list.len()).into());
            told.insert("things".into(), list.into());
            self.seen.extend(found.into_iter().take(most));
        }
        if wants("plugins") {
            let list = play.plugins.plugins();
            let list = list.map(|plugin| (plugin.id.to_owned(), log::state(plugin.status).into()));
            told.insert("plugins".into(), Value::Object(list.collect()));
        }
        if wants("visuals") {
            let visuals = &world.visuals;
            let pick = |words: &Words| words.pick(self.language).to_owned();
            let round = |time: f32| (f64::from(time) * 100.0).round() / 100.0;
            let effects = visuals.effects.iter().map(|effect| {
                let on = world.parameters.is_on(&format!("visuals.{}.on", effect.name));
                json!({ "name": effect.name, "title": pick(&effect.title), "on": on, "ms": round(effect.milliseconds) })
            });
            let passes = visuals.passes.iter();
            let passes: Vec<_> = passes.map(|(name, ms)| json!([name, round(*ms)])).collect();
            let mut own = object(json!({ "passes": passes }));
            if !visuals.effects.is_empty() || !visuals.presets.is_empty() {
                own.insert("name".into(), pick(&visuals.name).into());
                own.insert("about".into(), pick(&visuals.about).into());
                own.insert("presets".into(), visuals.presets.iter().map(pick).collect());
                own.insert("effects".into(), effects.collect());
            }
            told.insert("visuals".into(), Value::Object(own));
        }
        if wants("entries") {
            if !self.access.sees_all() {
                return Err(needs_test(say!("the list of entries", "入口点的清单")));
            }
            let entries = world.entries.iter();
            let entries =
                entries.map(|(number, (place, _))| (number.to_string(), self::told(*place)));
            told.insert("entries".into(), Value::Object(entries.collect()));
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_is_where_the_clock_goes() {
        let view = View { place: DVec3::ZERO, yaw: 0.0, pitch: 0.0, fov: 1.0 };
        let right = |view: &View, x: f64, y: f64| {
            to_the_right(view, DVec3::ZERO, DVec3::new(x, y, 0.0)).round()
        };
        assert_eq!(right(&view, 0.0, 1.0), 0.0);
        assert_eq!(right(&view, 1.0, 0.0), 90.0);
        assert_eq!(right(&view, -1.0, 0.0), -90.0);
        let west = View { yaw: std::f64::consts::FRAC_PI_2, ..view };
        assert_eq!(right(&west, 0.0, 1.0), 90.0);
    }

    #[test]
    fn a_thing_behind_a_wall_is_not_seen() {
        let mut scene = Scene::default();
        let wall = [[-9.0, 5.0, -1.0], [9.0, 5.0, -1.0], [0.0, 5.0, 30.0]].map(Into::into);
        scene.add_shape(&wall, "wall");
        let at = |y: f64| Thing {
            name: "crate".into(),
            low: DVec3::new(-0.5, y, 0.0),
            high: DVec3::new(0.5, y + 1.0, 1.0),
        };
        let eye = DVec3::new(0.0, 0.0, 1.6);
        assert!(at(2.0).is_seen(&scene, eye) && !at(8.0).is_seen(&scene, eye));
        // Standing right in front of the wall is no reason not to be seen.
        assert!(at(4.0).is_seen(&scene, eye));
    }
}
