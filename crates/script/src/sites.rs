//! What scripts change about scenes, whether somebody is there or not: `scene_set_…` of WSE2, by the comments of its
//! `header_operations_addon.py`. A change counts from the next time that somebody goes there.

use crate::machine::{Does, Given, Machine};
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

/// Changes the code that the ground of a scene is made from. Values beyond the range of a part become the nearest one
/// in it.
fn ground(m: &mut Machine, v: Given, does: impl FnOnce(&mut Code, &[u32])) -> bool {
    let scene = m.get(v, 0);
    let values = [1, 2].map(|at| if at < v.count { m.get(v, at) } else { 0 });
    let values = values.map(|value| value.clamp(0, u32::MAX.into()) as u32);
    let own = usize::try_from(scene).ok().and_then(|at| m.data().terrain.get(at)).cloned();
    change(m, v, |change| {
        let present = change.terrain.take().or(own).unwrap_or_default();
        let mut code: Code = present.parse().unwrap_or_default();
        does(&mut code, &values);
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
        let name = m.short_text(v, 1).replace(' ', "_");
        // As the tables have it for a scene without one.
        let name = if name == "0" { String::new() } else { name };
        change(m, v, |change| change.surroundings = Some(name))
    }),
    ("scene_set_terrain_seed", |m, v| ground(m, v, |code, v| code.set_seed(v[0]))),
    ("scene_set_river_seed", |m, v| ground(m, v, |code, v| code.set_river_seed(v[0]))),
    ("scene_set_flora_seed", |m, v| ground(m, v, |code, v| code.set_plant_seed(v[0]))),
    ("scene_set_deep_water", |m, v| ground(m, v, |code, v| code.set_deep_water(v[0]))),
    ("scene_set_place_river", |m, v| ground(m, v, |code, v| code.set_river(v[0]))),
    ("scene_set_disable_grass", |m, v| ground(m, v, |code, v| code.set_bare(v[0].min(1)))),
    ("scene_set_valley_size", |m, v| ground(m, v, |code, v| code.set_valley(v[0]))),
    ("scene_set_hill_height", |m, v| ground(m, v, |code, v| code.set_hill_height(v[0]))),
    ("scene_set_ruggedness", |m, v| ground(m, v, |code, v| code.set_ruggedness(v[0]))),
    ("scene_set_vegetation", |m, v| ground(m, v, |code, v| code.set_vegetation(v[0]))),
    ("scene_set_size", |m, v| {
        ground(m, v, |code, v| {
            code.set_width(v[0]);
            code.set_length(v[1]);
        })
    }),
    ("scene_set_region_type", |m, v| ground(m, v, |code, v| code.set_region(v[0]))),
    ("scene_set_region_detail", |m, v| ground(m, v, |code, v| code.set_coarseness(v[0]))),
];
