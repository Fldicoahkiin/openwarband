//! What scripts hear about the look of the ground.

#[allow(dead_code)]
mod support;

use glam::{DVec2, DVec3};
use support::{Folder, log, no_problems};
use wse3_play::{Host, Look, Looks, MaterialId, Play};

/// A meadow left of X 0 and a wooden floor to the right of it, with a bush at X -5.
#[derive(Debug)]
struct Meadow {
    turf: MaterialId,
    planks: MaterialId,
    leaves: MaterialId,
}

impl Looks for Meadow {
    fn look(&self, point: DVec3, normal: DVec3) -> Option<Look> {
        assert_eq!(normal, DVec3::Z);
        match point.x {
            x if x > 8.0 => None,
            x if x > 0.0 => Some(Look { material: self.planks, color: [0.5, 0.25, 0.125] }),
            _ if point.z > 0.5 => Some(Look { material: self.leaves, color: [0.0, 0.5, 0.0] }),
            _ => Some(Look { material: self.turf, color: [0.25, 0.75, 0.0] }),
        }
    }

    fn soil(&self, place: DVec2) -> Option<MaterialId> {
        (place.x < 0.0).then_some(self.turf)
    }
}

const ASK: &str = r#"
    plugin.scene.add_shape({ -9, -9, 0, 9, -9, 0, 9, 9, 0, -9, -9, 0, 9, 9, 0, -9, 9, 0 }, "floor")
    plugin.scene.add_shape({ -6, -1, 1, -4, -1, 1, -5, 1, 1 }, "spr_bush")
    for _, x in ipairs({ -1, -5, 1, 8.5 }) do
        local g = plugin.scene.ground(x, 0, 2, 5)
        plugin.log("%g %s %s %s %s %s %s", g.z, g.material, tostring(g.soil), tostring(g.surface), tostring(g.r), tostring(g.g), tostring(g.b))
    end
"#;

#[test]
fn the_ground_tells_its_kind_its_material_and_its_colour() {
    let folder = Folder::new("looks");
    folder.write("a/main.lua", ASK);
    let host = Host::with_world(folder.options(), |world| {
        let [turf, planks, leaves] =
            ["turf", "planks", "leaves"].map(|name| world.scene.material_id(name));
        world.looks = Some(Box::new(Meadow { turf, planks, leaves }));
    });
    let mut play = Play::new(host.unwrap());
    no_problems(&mut play);
    let lines = [
        "0 floor turf turf 0.25 0.75 0",
        "1 spr_bush turf leaves 0 0.5 0",
        "0 floor nil planks 0.5 0.25 0.125",
        "0 floor nil nil nil nil nil",
    ];
    assert_eq!(log(&mut play), lines);
}

#[test]
fn nobody_has_to_know_what_the_ground_looks_like() {
    let folder = Folder::new("no-looks");
    folder.write("a/main.lua", ASK);
    let mut play = folder.play();
    no_problems(&mut play);
    let lines = ["0 floor", "1 spr_bush", "0 floor", "0 floor"];
    assert_eq!(log(&mut play), lines.map(|line| format!("{line} nil nil nil nil nil")));
}
