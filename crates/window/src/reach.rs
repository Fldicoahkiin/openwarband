//! Where the people of plugins have been, for whoever lets a game run and does not look: somebody who
//! falls out of the scene goes on without a mistake, and what is measured then says little.

use glam::DVec3;
use std::collections::BTreeMap;
use wse3_play::{BodyId, World};

/// Metres below the lowest surface from which on nobody stands or swims any more.
const BELOW: f64 = 10.0;
/// Steps for which somebody goes down there without a pause until it is a fall. Plugins also keep bodies
/// there that they do not need, and those stay where they are.
const FALL: u32 = 30;
/// Bodies that are followed. Plugins that make more have crowds, and some of them are enough.
const MOST: usize = 1000;

/// A body somewhere, and the number of the step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    body: BodyId,
    place: DVec3,
    step: u64,
}

/// What is known of one body.
#[derive(Clone, Copy, Debug)]
struct Path {
    first: DVec3,
    last: DVec3,
    /// Steps for which it has gone down below everything.
    falls: u32,
}

#[derive(Default)]
pub struct Reach {
    paths: BTreeMap<BodyId, Path>,
    lowest: Option<Seen>,
    /// With the metres along the ground from where it was at first.
    farthest: Option<(f64, Seen)>,
    /// Who was the first to fall out of the scene, and where the lowest surface was.
    fallen: Option<(Seen, f64)>,
}

impl Reach {
    /// Looks where everybody is after a step.
    pub fn see(&mut self, world: &World, step: u64) {
        let mut ground = None;
        for (body, about) in world.bodies().filter(|(_, body)| body.posed()) {
            let Some(place) = about.bones().first().map(|bone| bone.place.as_dvec3()) else {
                continue;
            };
            if self.paths.len() >= MOST && !self.paths.contains_key(&body) {
                continue;
            }
            let path =
                self.paths.entry(body).or_insert(Path { first: place, last: place, falls: 0 });
            let seen = Seen { body, place, step };
            let far = path.first.truncate().distance(place.truncate());
            if self.farthest.is_none_or(|(farthest, _)| far > farthest) {
                self.farthest = Some((far, seen));
            }
            if self.lowest.is_none_or(|lowest| place.z < lowest.place.z) {
                self.lowest = Some(seen);
            }
            let falls = place.z < path.last.z;
            path.last = place;
            if !falls || self.fallen.is_some() {
                path.falls = 0;
                continue;
            }
            // Asked for once in a step, and only if somebody goes down.
            let bounds = ground.get_or_insert_with(|| world.scene.bounds().map(|[low, _]| low.z));
            path.falls = match bounds {
                Some(low) if place.z < *low - BELOW => path.falls + 1,
                _ => 0,
            };
            if let (FALL, Some(low)) = (path.falls, *bounds) {
                self.fallen = Some((seen, low));
            }
        }
    }

    /// What is worth telling at the end, line by line.
    pub fn lines(&self) -> Vec<String> {
        let told = |Seen { body, place, step }: &Seen| {
            let DVec3 { x, y, z } = place;
            format!("body {} at {x:.1} {y:.1} {z:.1} in step {step}", body.0)
        };
        let mut lines = vec![];
        if let (Some(lowest), Some((far, farthest))) = (&self.lowest, &self.farthest) {
            lines.push(format!("lowest: {}", told(lowest)));
            lines.push(format!("farthest: {}, {far:.1} m from its start", told(farthest)));
        }
        if let Some((seen, ground)) = &self.fallen {
            let Seen { body, step, place } = seen;
            lines.push(format!(
                "body {} has fallen out of the scene: in step {step} it was at {:.1}, still going down, and the lowest surface is at {ground:.1}. What was measured after that says nothing about the game",
                body.0, place.z
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wse3_play::{Host, Options, Play, Ticks};

    /// What is told of somebody who walks along X, on a floor of 20 by 20 metres at a height of 1.
    fn walked(name: &str, main: &str) -> Vec<String> {
        let folder = std::env::temp_dir().join(format!("wse3-reach-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("walker")).unwrap();
        std::fs::write(folder.join("walker").join("main.lua"), main).unwrap();
        let options = Options { folders: vec![folder.clone()], ..Options::default() };
        let host = Host::with_world(options, |world| {
            let corners = [[-20.0, -20.0, 1.0], [40.0, -20.0, 1.0], [-20.0, 40.0, 1.0]];
            world.scene.add_shape(&corners.map(Into::into), "stone");
        });
        let mut play = Play::new(host.unwrap());
        let mut reach = Reach::default();
        for _ in 0..60 {
            play.frame(Ticks::STEP);
            reach.see(&play.plugins.world(), play.clock().steps());
        }
        assert!(play.plugins.problems().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
        reach.lines()
    }

    const BODY: &str = "local body = plugin.body({ bones = { { name = 'hips' } } })
local function at(x, y, z) body:pose({ x, y, z, 0, 0, 0, 1, 1, 1, 1 }) end\n";

    #[test]
    fn somebody_who_stays_is_told_without_a_warning() {
        let lines = walked(
            "stays",
            &format!("{BODY} plugin.on_step(function(s) at(3 + s.number / 10, 0, 2) end)"),
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("at 3.1 0.0 2.0 in step 1"), "{lines:?}");
        assert!(lines[1].contains("at 9.0 0.0 2.0 in step 60, 5.9 m from its start"), "{lines:?}");
    }

    #[test]
    fn somebody_who_falls_out_of_the_scene_is_noticed_with_the_step() {
        let lines = walked(
            "falls",
            &format!("{BODY} plugin.on_step(function(s) at(100, 0, 2 - s.number) end)"),
        );
        assert!(lines[0].contains("100.0 0.0 -58.0 in step 60"), "{lines:?}");
        assert!(lines[2].contains("the lowest surface is at 1.0"), "{lines:?}");
        // From step 11 on it is more than ten metres below, and goes on for half a second.
        assert!(lines[2].contains("in step 41 it was at -39.0"), "{lines:?}");
    }

    #[test]
    fn a_body_that_is_put_away_below_everything_has_not_fallen() {
        let main =
            format!("{BODY} plugin.on_step(function(s) at(0, 0, s.number < 9 and 2 or -100) end)");
        let lines = walked("away", &main);
        assert!(lines.len() == 2 && lines[0].contains("0.0 0.0 -100.0 in step 9"), "{lines:?}");
    }
}
