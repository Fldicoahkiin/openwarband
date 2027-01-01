//! What scripts change about scenes, whether somebody is there or not: `scene_set_…` of WSE2, by the comments of its
//! `header_operations_addon.py`. A change counts from the next time that somebody goes there.

use crate::{
    machine::{Does, Given, MOST_NAME, Machine},
    text::within,
};
use openwarband_assets::{Code, SceneChange};
use openwarband_words::say;

impl Machine {
    /// What scripts have changed about a scene. It lasts until the game is closed, like the lines of the module.
    pub fn scene_change(&self, scene: i64) -> SceneChange {
        self.sites.get(&scene).cloned().unwrap_or_default()
    }

    /// `sf_` of a scene, as it is now.
    pub(crate) fn scene_flags(&self, scene: i64) -> Option<i64> {
        let own = usize::try_from(scene).ok().and_then(|at| self.data().scene_flags.get(at));
        let change = self.sites.get(&scene).and_then(|change| change.flags);
        own.map(|own| change.map_or(*own, i64::from))
    }

    /// How high its water stands.
    pub(crate) fn scene_water(&self, scene: i64) -> Option<f64> {
        let own = usize::try_from(scene).ok().and_then(|at| self.data().water.get(at));
        let change = self.sites.get(&scene).and_then(|change| change.water);
        own.map(|own| change.map_or(*own, f64::from))
    }
}

fn change(m: &mut Machine, v: Given, does: impl FnOnce(&mut SceneChange)) -> bool {
    let scene = m.get(v, 0);
    let known = usize::try_from(scene).is_ok_and(|at| at < m.data().names.scenes.len());
    match known {
        true => does(m.sites.entry(scene).or_default()),
        false => m.wrong(say!("there is no scene {scene}", "没有编号是 {scene} 的场景")),
    }
    true
}

/// Changes one part of the code that the ground of a scene is made from to the nearest value that it can have.
fn ground(m: &mut Machine, v: Given, most: u32, set: fn(&mut Code, u32)) -> bool {
    let value = m.get(v, 1).clamp(0, most.into()) as u32;
    change_code(m, v, |code| set(code, value))
}

/// The same for the beginning of random numbers, of which the lowest 31 bits count.
fn seed(m: &mut Machine, v: Given, set: fn(&mut Code, u32)) -> bool {
    let value = (m.get(v, 1) & 0x7fff_ffff) as u32;
    change_code(m, v, |code| set(code, value))
}

/// The same for a part that cannot be below 0. Nothing changes then.
fn part(m: &mut Machine, v: Given, set: fn(&mut Code, u32)) -> bool {
    let value = m.get(v, 1);
    match u32::try_from(value.min(u32::MAX.into())) {
        Ok(value) => change_code(m, v, |code| set(code, value)),
        Err(_) => {
            m.wrong(say!("{value} is below 0", "{value} 小于 0"));
            true
        }
    }
}

fn change_code(m: &mut Machine, v: Given, does: impl FnOnce(&mut Code)) -> bool {
    let scene = m.get(v, 0);
    let own = usize::try_from(scene).ok().and_then(|at| m.data().terrain.get(at)).cloned();
    change(m, v, |change| {
        let present = change.terrain.take().or(own).unwrap_or_default();
        let mut code: Code = present.parse().unwrap_or_default();
        does(&mut code);
        change.terrain = Some(code.to_string());
    })
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("scene_set_flags", |m, v| {
        let flags = m.get(v, 1) as u32;
        change(m, v, |change| change.flags = Some(flags))
    }),
    ("scene_set_water_level", |m, v| {
        let level = m.values(v).real(1);
        change(m, v, |change| change.water = Some(level))
    }),
    ("scene_set_bounds", |m, v| {
        let [low_x, low_y, high_x, high_y] = [1, 2, 3, 4].map(|at| m.values(v).real(at));
        change(m, v, |change| change.limits = Some([[low_x, low_y], [high_x, high_y]]))
    }),
    ("scene_set_outer_terrain", |m, v| {
        // A text has spaces where its file has underscores, and no mesh has a space in its name.
        let Some(name) = m.known_text(v, 1) else { return true };
        let name = within(&name, MOST_NAME).replace(' ', "_");
        // As the tables have it for a scene without one.
        let name = if name == "0" { String::new() } else { name };
        change(m, v, |change| change.surroundings = Some(name))
    }),
    ("scene_set_terrain_seed", |m, v| seed(m, v, Code::set_seed)),
    ("scene_set_river_seed", |m, v| seed(m, v, Code::set_river_seed)),
    ("scene_set_flora_seed", |m, v| seed(m, v, Code::set_plant_seed)),
    ("scene_set_deep_water", |m, v| ground(m, v, 1, Code::set_deep_water)),
    ("scene_set_place_river", |m, v| ground(m, v, 1, Code::set_river)),
    ("scene_set_disable_grass", |m, v| ground(m, v, 2, Code::set_bare)),
    ("scene_set_valley_size", |m, v| ground(m, v, 99, Code::set_valley)),
    ("scene_set_hill_height", |m, v| ground(m, v, 127, Code::set_hill_height)),
    ("scene_set_ruggedness", |m, v| part(m, v, Code::set_ruggedness)),
    ("scene_set_vegetation", |m, v| ground(m, v, 99, Code::set_vegetation)),
    ("scene_set_size", |m, v| {
        let sizes = [1, 2].map(|at| u32::try_from(m.get(v, at).min(u32::MAX.into())));
        let [Ok(width), Ok(length)] = sizes else {
            m.wrong(say!("a scene cannot be smaller than 0", "场景的大小不能小于 0"));
            return true;
        };
        change_code(m, v, |code| {
            code.set_width(width);
            code.set_length(length);
        })
    }),
    // What is beyond the last kind of country counts as none.
    ("scene_set_region_type", |m, v| {
        part(m, v, |code, kind| code.set_region(if kind < 16 { kind } else { 0 }))
    }),
    ("scene_set_region_detail", |m, v| part(m, v, Code::set_coarseness)),
    ("scene_set_region_variant", |m, v| ground(m, v, 127, Code::set_variant)),
];
