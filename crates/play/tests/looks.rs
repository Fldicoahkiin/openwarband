//! What scripts hear about the look of the ground.

#[allow(dead_code)]
mod support;

use glam::{DVec2, DVec3, Vec3};
use openwarband_play::{Host, Look, Looks, Model, Play};
use std::{cell::Cell, rc::Rc};
use support::{Folder, log, no_problems};

/// A meadow left of X 0 and a wooden floor to the right of it, with a bush at X -5. Models are of slate.
#[derive(Debug, Default)]
struct Meadow {
    /// How often somebody has asked for something.
    asked: Rc<Cell<u32>>,
}

impl Looks for Meadow {
    fn look(
        &self,
        models: &mut dyn Iterator<Item = &Model>,
        point: DVec3,
        normal: DVec3,
    ) -> Option<Look> {
        self.asked.set(self.asked.get() + 1);
        assert_eq!(normal, DVec3::Z);
        let look = |material: &str, color| Some(Look { material: material.into(), color });
        let at = point.as_vec3();
        let here = |model: &Model| model.place.transform_point3(Vec3::ZERO).distance(at) < 1.0;
        if models.filter(|model| here(model)).count() > 0 {
            return look("slate", [0.125; 3]);
        }
        match point.x {
            x if x > 8.0 => None,
            x if x > 0.0 => look("planks", [0.5, 0.25, 0.125]),
            _ if point.z > 0.5 => look("leaves", [0.0, 0.5, 0.0]),
            _ => look("turf", [0.25, 0.75, 0.0]),
        }
    }

    fn soil(&self, place: DVec2) -> Option<&str> {
        self.asked.set(self.asked.get() + 1);
        (place.x < 0.0).then_some("turf")
    }
}

const MEADOW: &str = r#"
    plugin.scene.add_shape({ -9, -9, 0, 9, -9, 0, 9, 9, 0, -9, -9, 0, 9, 9, 0, -9, 9, 0 }, "floor")
    plugin.scene.add_shape({ -6, -1, 1, -4, -1, 1, -5, 1, 1 }, "spr_bush")
"#;
const LOOK: &str = r#"
    for _, x in ipairs({ -1, -5, 1, 8.5 }) do
        local s = plugin.scene.surface(x, 0, 2, 5)
        plugin.log("%g %s %s %s %s %s", s.z, tostring(s.soil), tostring(s.surface), tostring(s.r), tostring(s.g), tostring(s.b))
    end
"#;

/// A plugin with this script in a meadow, and how often it has asked what that looks like.
fn meadow(name: &str, script: &str) -> (Folder, Play, Rc<Cell<u32>>) {
    let folder = Folder::new(name);
    folder.write("a/main.lua", &(MEADOW.to_owned() + script));
    folder.write("a/slab.glb", "no plugin looks into it here");
    let asked = Rc::new(Cell::new(0));
    let looks = Meadow { asked: asked.clone() };
    let host = Host::with_world(folder.options(), |world| world.looks = Some(Box::new(looks)));
    let mut play = Play::new(host.unwrap());
    no_problems(&mut play);
    (folder, play, asked)
}

#[test]
fn a_surface_tells_its_kind_its_material_and_its_colour() {
    let (_folder, mut play, _) = meadow("looks", LOOK);
    let lines = [
        "0 turf turf 0.25 0.75 0",
        "1 turf leaves 0 0.5 0",
        "0 nil planks 0.5 0.25 0.125",
        "0 nil nil nil nil nil",
    ];
    assert_eq!(log(&mut play), lines);
}

#[test]
fn a_model_that_a_plugin_puts_up_is_seen() {
    let script = r#"
        plugin.scene.add_model("slab.glb", 3, 0, 0, 0)
        for _, x in ipairs({ 3, 5 }) do plugin.log(plugin.scene.surface(x, 0, 0.5).surface) end
    "#;
    let (_folder, mut play, _) = meadow("looks-model", script);
    assert_eq!(log(&mut play), ["slate", "planks"]);
}

#[test]
fn who_asks_for_the_ground_asks_for_no_colour() {
    let ground = "for i = 1, 100 do plugin.log(plugin.scene.ground(-1, 0, 2, 5).material) end";
    let (_folder, mut play, asked) = meadow("looks-ground", ground);
    assert_eq!((log(&mut play).len(), asked.get()), (100, 0));
    let (_folder, _play, asked) = meadow("looks-surface", "plugin.scene.surface(-1, 0, 2, 5)");
    assert_eq!(asked.get(), 2, "once for what is seen, and once for the kind of ground");
}

#[test]
fn a_surface_is_looked_for_a_metre_below() {
    let script = r#"
        local s = plugin.scene
        plugin.log("%s %s %s", s.surface(-1, 0, 0.9) ~= nil, s.surface(-1, 0, 1.1) ~= nil, s.surface(-1, 0, 1.1, 2) ~= nil)
    "#;
    let (_folder, mut play, _) = meadow("looks-reach", script);
    assert_eq!(log(&mut play), ["true false true"]);
}

#[test]
fn nobody_has_to_know_what_the_ground_looks_like() {
    let folder = Folder::new("no-looks");
    folder.write("a/main.lua", &(MEADOW.to_owned() + LOOK));
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["0", "1", "0", "0"].map(|z| format!("{z} nil nil nil nil nil")));
}
