//! Where the people of plugins have been, for whoever lets a game run and does not look: somebody who
//! falls out of the scene goes on without a mistake, and what is measured then says little.

use glam::DVec3;
use openwarband_play::{BodyId, World};
use openwarband_words::{Words, say};
use std::collections::BTreeMap;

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
    /// Where it was first in the scene.
    first: Option<DVec3>,
    last: DVec3,
    /// Steps for which it has gone down below everything without a pause.
    falls: u32,
    /// Whether it has fallen out and is not back.
    out: bool,
}

/// How a body has fallen out of the scene.
#[derive(Clone, Copy, Debug, Default)]
struct Fall {
    /// The step of the first time, and how often there was one.
    first: u64,
    times: u32,
    /// Steps below the scene in all.
    below: u64,
    /// The step in which it was back the last time.
    back: Option<u64>,
}

#[derive(Default)]
pub struct Reach {
    paths: BTreeMap<BodyId, Path>,
    lowest: Option<Seen>,
    /// With the metres along the ground from where it was at first.
    farthest: Option<(f64, Seen)>,
    falls: BTreeMap<BodyId, Fall>,
}

impl Reach {
    /// Looks where everybody is after a step.
    pub fn see(&mut self, world: &World, step: u64) {
        let bottom = world.scene.lowest_floor().map(|floor| floor - BELOW);
        for (body, about) in world.bodies().filter(|(_, body)| body.posed()) {
            let Some(place) = about.bones().first().map(|bone| bone.place.as_dvec3()) else {
                continue;
            };
            if self.paths.len() >= MOST && !self.paths.contains_key(&body) {
                continue;
            }
            let new = Path { first: None, last: place, falls: 0, out: false };
            let path = self.paths.entry(body).or_insert(new);
            let below = bottom.is_some_and(|bottom| place.z < bottom);
            path.falls = if below && place.z < path.last.z { path.falls + 1 } else { 0 };
            path.last = place;
            if below && !path.out && path.falls >= FALL {
                path.out = true;
                let before = u64::from(FALL - 1);
                let new = Fall { first: step.saturating_sub(before), ..Fall::default() };
                let fall = self.falls.entry(body).or_insert(new);
                (fall.times, fall.below) = (fall.times + 1, fall.below + before);
            }
            if path.out {
                let fall = self.falls.entry(body).or_default();
                fall.back = (!below).then_some(step);
                fall.below += u64::from(below);
                path.out = below;
            } else if below {
                // What is put away down there is nowhere.
                continue;
            }
            let seen = Seen { body, place, step };
            let far = path.first.get_or_insert(place).truncate().distance(place.truncate());
            if self.farthest.is_none_or(|(farthest, _)| far > farthest) {
                self.farthest = Some((far, seen));
            }
            if self.lowest.is_none_or(|lowest| place.z < lowest.place.z) {
                self.lowest = Some(seen);
            }
        }
    }

    /// What is worth telling at the end, line by line.
    pub fn lines(&self) -> Vec<Words> {
        /// Bodies whose falls are told one by one.
        const TOLD: usize = 5;
        let told = |Seen { body, place, step }: &Seen| {
            let (body, DVec3 { x, y, z }) = (body.0, place);
            say!(
                "body {body} at {x:.1} {y:.1} {z:.1} in step {step}",
                "{body} 号身体在 {x:.1} {y:.1} {z:.1}，第 {step} 步"
            )
        };
        let mut lines = vec![];
        if let (Some(lowest), Some((far, farthest))) = (&self.lowest, &self.farthest) {
            lines.push(say!("lowest: {told}", "最低：{told}", told = told(lowest)));
            lines.push(say!(
                "farthest: {told}, {far:.1} m from its start",
                "最远：{told}，离它开始的地方 {far:.1} 米",
                told = told(farthest)
            ));
        }
        for (body, Fall { first, times, below, back }) in self.falls.iter().take(TOLD) {
            let body = body.0;
            let fell = match times {
                1 => say!(
                    "body {body} fell out of the scene in step {first}",
                    "{body} 号身体在第 {first} 步掉出场景"
                ),
                _ => say!(
                    "body {body} fell out of the scene {times} times, first in step {first}",
                    "{body} 号身体 {times} 次掉出场景，第一次在第 {first} 步"
                ),
            };
            lines.push(match back {
                Some(back) => say!(
                    "{fell}. It was back in step {back}, after {below} steps below the scene in all",
                    "{fell}，第 {back} 步已经回来，在场景以下一共 {below} 步",
                    fell = fell
                ),
                None => say!(
                    "{fell} and has not come back. What was measured after that says nothing about the game",
                    "{fell}，一直没有回来。那以后量到的都不能说明游戏怎样",
                    fell = fell
                ),
            });
        }
        if self.falls.len() > TOLD {
            let more = self.falls.len() - TOLD;
            lines.push(say!("{more} more bodies fell out", "还有 {more} 个身体掉出过场景"));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_play::{Host, Options, Play, Ticks};

    /// What is told of somebody who walks along X, on a floor of 20 by 20 metres at a height of 1.
    fn walked(name: &str, main: &str) -> Vec<String> {
        let folder =
            std::env::temp_dir().join(format!("openwarband-reach-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("walker")).unwrap();
        std::fs::write(folder.join("walker").join("main.lua"), main).unwrap();
        let options = Options { folders: vec![folder.clone()], ..Options::default() };
        let host = Host::with_world(options, |world| {
            let corners = [[-20.0, -20.0, 1.0], [40.0, -20.0, 1.0], [-20.0, 40.0, 1.0]];
            world.scene.add_shape(&corners.map(Into::into), "stone");
            // An edge around the floor that nobody sees, and that reaches deep down.
            let edge = [[-20.0, -20.0, -200.0], [-20.0, 40.0, -200.0], [-20.0, -20.0, 200.0]];
            world.scene.add_shape(&edge.map(Into::into), "edge");
        });
        let mut play = Play::new(host.unwrap());
        let mut reach = Reach::default();
        for _ in 0..60 {
            play.frame(Ticks::STEP);
            reach.see(&play.plugins.world(), play.clock().steps());
        }
        assert!(play.plugins.problems().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
        reach.lines().into_iter().map(|line| line.en).collect()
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
        // More than ten metres below from step 12 on, and that is a fall after half a second.
        assert!(lines[2].contains("fell out of the scene in step 12 and has not"), "{lines:?}");
    }

    #[test]
    fn somebody_who_is_brought_back_is_told_with_the_steps_that_do_not_count() {
        let fall = "local z = 2 plugin.on_step(function() z = z - 1 if z < -44 then z = 2 end";
        let lines = walked("back", &format!("{BODY} {fall} at(1, 0, z) end)"));
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].contains("It was back in step 47, after 35 steps below"), "{lines:?}");
    }

    #[test]
    fn a_body_that_is_put_away_below_everything_is_nowhere() {
        // At first and at the end, as plugins do with bodies that they have in store.
        let away = "s.number < 5 or s.number > 40";
        let main = format!(
            "{BODY} plugin.on_step(function(s) if {away} then at(0, 0, -100) else at(8, 0, 2) end end)"
        );
        let lines = walked("away", &main);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("at 8.0 0.0 2.0 in step 5"), "{lines:?}");
        assert!(lines[1].contains("0.0 m from its start"), "{lines:?}");
    }
}
