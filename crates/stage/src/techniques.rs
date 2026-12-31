//! The techniques of the original: how each kind of material takes light.
//!
//! A material names a shader, and `core_shaders.brf` says which technique that is. Each file in `techniques` has
//! the rule for a family of them, and the constants here say which member it is. The rules are those of
//! `mbsrc.fx`, the shader source that TaleWorlds gives to authors of modules.

use anyhow::{Context, Result};
use openwarband_render::{Renderer, TechniqueCode, TechniqueId};
use std::{collections::BTreeSet, sync::Mutex};

/// A family, and what its member has or does not have.
#[derive(Debug)]
struct Rule {
    names: &'static [&'static str],
    text: &'static str,
    constants: &'static [(&'static str, &'static str)],
}

/// Sun, sky, lamps, shadows and normal maps as functions, for the text of a technique.
pub const COMMON: &str = include_str!("techniques/common.wgsl");
const PLAIN: &str = include_str!("techniques/plain.wgsl");
const DIFFUSE: &str = include_str!("techniques/diffuse.wgsl");
const BUMP: &str = include_str!("techniques/bump.wgsl");
const INTERIOR: &str = include_str!("techniques/interior.wgsl");
const STANDARD: &str = include_str!("techniques/standard.wgsl");
const FACE: &str = include_str!("techniques/face.wgsl");
const HAIR: &str = include_str!("techniques/hair.wgsl");
const PLANTS: &str = include_str!("techniques/plants.wgsl");
const MIRROR: &str = include_str!("techniques/mirror.wgsl");
const WATER: &str = include_str!("techniques/water.wgsl");
const MAP: &str = include_str!("techniques/map.wgsl");
const MAP_WATER: &str = include_str!("techniques/map_water.wgsl");
const REMADE: &str = include_str!("techniques/remade.wgsl");

const YES: &str = "true";
const NO: &str = "false";

/// The technique of the ground, whose kinds lie over each other.
pub const GROUND: &str = "dot3_multitex";
/// What stands in for a technique that nobody knows.
const USUAL: &str = "diffuse";

const fn standard(
    names: &'static [&'static str],
    constants: &'static [(&'static str, &'static str)],
) -> Rule {
    Rule { names, text: STANDARD, constants }
}

/// Members that differ only in how a graphics card gets them, such as those that draw many at once, share a
/// rule.
static RULES: &[Rule] = &[
    Rule {
        names: &["notexture"],
        text: PLAIN,
        constants: &[("TEXTURED", NO), ("TAKES", "1u"), ("HAS_ALPHA", YES)],
    },
    Rule {
        names: &["no_shading", "soft_particle_add", "soft_sunflare"],
        text: PLAIN,
        constants: &[("TEXTURED", YES), ("TAKES", "0u"), ("HAS_ALPHA", YES)],
    },
    Rule {
        names: &["soft_particle_modulate"],
        text: PLAIN,
        constants: &[("TEXTURED", YES), ("TAKES", "2u"), ("HAS_ALPHA", YES)],
    },
    Rule {
        names: &["no_shading_no_alpha"],
        text: PLAIN,
        constants: &[("TEXTURED", YES), ("TAKES", "0u"), ("HAS_ALPHA", NO)],
    },
    Rule {
        names: &["simple_shading", "simple_shading_no_filter"],
        text: PLAIN,
        constants: &[("TEXTURED", YES), ("TAKES", "1u"), ("HAS_ALPHA", YES)],
    },
    Rule {
        names: &["diffuse", "diffuse_dynamic", "diffuse_dynamic_Instanced", "skin_diffuse"],
        text: DIFFUSE,
        constants: &[("IN_SHADOW", YES)],
    },
    Rule { names: &["diffuse_no_shadow"], text: DIFFUSE, constants: &[("IN_SHADOW", NO)] },
    Rule {
        names: &["bumpmap"],
        text: BUMP,
        constants: &[
            ("LAYERED", NO),
            ("PACKED", YES),
            ("ROUGH", NO),
            ("TWICE", NO),
            ("LEAST", "0.03"),
        ],
    },
    Rule {
        names: &["dot3"],
        text: BUMP,
        constants: &[
            ("LAYERED", NO),
            ("PACKED", NO),
            ("ROUGH", YES),
            ("TWICE", YES),
            ("LEAST", "0.15"),
        ],
    },
    Rule {
        names: &[GROUND],
        text: BUMP,
        constants: &[
            ("LAYERED", YES),
            ("PACKED", NO),
            ("ROUGH", YES),
            ("TWICE", NO),
            ("LEAST", "0.15"),
        ],
    },
    Rule {
        names: &["bumpmap_interior"],
        text: INTERIOR,
        constants: &[("PACKED", YES), ("SHINES", NO)],
    },
    Rule {
        names: &["bumpmap_interior_new"],
        text: INTERIOR,
        constants: &[("PACKED", NO), ("SHINES", NO)],
    },
    Rule {
        names: &["bumpmap_interior_new_specmap"],
        text: INTERIOR,
        constants: &[("PACKED", NO), ("SHINES", YES)],
    },
    standard(
        &["standart_noskin_nobump_nospec", "standart_skin_nobump_nospec"],
        &[("BUMPS", NO), ("SHINE", "0u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &[
            "standart_noskin_bump_nospec",
            "standart_skin_bump_nospec",
            "standart_noskin_bump_nospec_high",
            "standart_skin_bump_nospec_high",
            "standart_noskin_bump_nospec_high_Instanced",
        ],
        &[("BUMPS", YES), ("SHINE", "0u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &[
            "standart_noskin_bump_nospec_noterraincolor",
            "standart_noskin_bump_nospec_high_noterraincolor",
            "standart_noskin_bump_nospec_high_noterraincolor_Instanced",
        ],
        &[("BUMPS", YES), ("SHINE", "0u"), ("SILK", NO), ("ROUND", NO)],
    ),
    standard(
        &[
            "standart_noskin_nobump_nospecmap",
            "standart_skin_nobump_nospecmap",
            "standart_noskin_nobump_nospecmap_Instanced",
        ],
        &[("BUMPS", NO), ("SHINE", "1u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &[
            "standart_noskin_nobump_specmap",
            "standart_skin_nobump_specmap",
            "standart_noskin_nobump_specmap_Instanced",
        ],
        &[("BUMPS", NO), ("SHINE", "2u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &[
            "standart_noskin_bump_nospecmap",
            "standart_skin_bump_nospecmap",
            "standart_noskin_bump_nospecmap_high",
            "standart_skin_bump_nospecmap_high",
            "standart_noskin_bump_nospecmap_Instanced",
            "standart_noskin_bump_nospecmap_high_Instanced",
        ],
        &[("BUMPS", YES), ("SHINE", "1u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &[
            "standart_noskin_bump_specmap",
            "standart_skin_bump_specmap",
            "standart_noskin_bump_specmap_high",
            "standart_skin_bump_specmap_high",
            "standart_skin_bump_specmap_high_fresnel",
            "standart_noskin_bump_specmap_Instanced",
            "standart_noskin_bump_specmap_high_Instanced",
        ],
        &[("BUMPS", YES), ("SHINE", "2u"), ("SILK", NO), ("ROUND", YES)],
    ),
    standard(
        &["standart_skin_bump_nospecmap_high_aniso"],
        &[("BUMPS", YES), ("SHINE", "1u"), ("SILK", YES), ("ROUND", YES)],
    ),
    standard(
        &["standart_skin_bump_specmap_high_aniso"],
        &[("BUMPS", YES), ("SHINE", "2u"), ("SILK", YES), ("ROUND", YES)],
    ),
    Rule { names: &["face_shader_high"], text: FACE, constants: &[("BUMPS", YES), ("SHINES", NO)] },
    Rule {
        names: &["faceshader_high_specular"],
        text: FACE,
        constants: &[("BUMPS", YES), ("SHINES", YES)],
    },
    Rule {
        names: &["faceshader_simple", "face_shader"],
        text: FACE,
        constants: &[("BUMPS", NO), ("SHINES", NO)],
    },
    Rule { names: &["hair_shader"], text: HAIR, constants: &[("THREADS", NO)] },
    Rule {
        names: &["hair_shader_aniso", "hair_shader_aniso_static"],
        text: HAIR,
        constants: &[("THREADS", YES)],
    },
    Rule {
        names: &["flora", "flora_Instanced"],
        text: PLANTS,
        constants: &[
            ("SUN", "0.34"),
            ("THROUGH", "0.06"),
            ("LEAST", "0.05"),
            ("FADES", NO),
            ("IN_LIGHT", YES),
        ],
    },
    Rule {
        names: &["grass"],
        text: PLANTS,
        constants: &[
            ("SUN", "0.55"),
            ("THROUGH", "0.0"),
            ("LEAST", "0.1"),
            ("FADES", YES),
            ("IN_LIGHT", YES),
        ],
    },
    Rule {
        names: &["grass_no_shadow"],
        text: PLANTS,
        constants: &[
            ("SUN", "0.0"),
            ("THROUGH", "0.0"),
            ("LEAST", "0.1"),
            ("FADES", YES),
            ("IN_LIGHT", NO),
        ],
    },
    Rule {
        names: &["envmap_specular_diffuse", "envmap_specular_diffuse_Instanced", "envmap_metal"],
        text: MIRROR,
        constants: &[],
    },
    Rule {
        names: &["watermap", "watermap_high"],
        text: WATER,
        constants: &[("LEVEL", YES), ("MUD", NO)],
    },
    Rule {
        names: &["watermap_mud", "watermap_mud_high"],
        text: WATER,
        constants: &[("LEVEL", YES), ("MUD", YES)],
    },
    Rule {
        names: &["watermap_for_objects"],
        text: WATER,
        constants: &[("LEVEL", NO), ("MUD", NO)],
    },
    map(&["diffuse_map"], &[("BUMPS", NO), ("SNOWS", NO), ("SHADED", NO)]),
    map(&["diffuse_map_bump"], &[("BUMPS", YES), ("SNOWS", NO), ("SHADED", NO)]),
    map(&["map_mountain"], &[("BUMPS", NO), ("SNOWS", YES), ("SHADED", NO)]),
    map(&["map_mountain_bump"], &[("BUMPS", YES), ("SNOWS", YES), ("SHADED", NO)]),
    Rule { names: &["map_water"], text: MAP_WATER, constants: &[("WAVES", NO), ("SHADED", NO)] },
    Rule {
        names: &["map_water_high"],
        text: MAP_WATER,
        constants: &[("WAVES", YES), ("SHADED", NO)],
    },
    // The same for the ground of the map of a campaign, which gets darker where it is turned away from the sun.
    map(&["diffuse_map on the map"], &[("BUMPS", NO), ("SNOWS", NO), ("SHADED", YES)]),
    map(&["diffuse_map_bump on the map"], &[("BUMPS", YES), ("SNOWS", NO), ("SHADED", YES)]),
    map(&["map_mountain on the map"], &[("BUMPS", NO), ("SNOWS", YES), ("SHADED", YES)]),
    map(&["map_mountain_bump on the map"], &[("BUMPS", YES), ("SNOWS", YES), ("SHADED", YES)]),
    Rule {
        names: &["map_water on the map"],
        text: MAP_WATER,
        constants: &[("WAVES", NO), ("SHADED", YES)],
    },
    Rule {
        names: &["map_water_high on the map"],
        text: MAP_WATER,
        constants: &[("WAVES", YES), ("SHADED", YES)],
    },
    // Materials of a remaster, one for each way in which the original lights what they stand next to.
    made(&["remade_as_props"], &[("ROUND", YES), ("SKY", YES), ("ROUGH", NO), ("LEAST", "0.05")]),
    made(
        &["remade_as_props_of_rooms"],
        &[("ROUND", NO), ("SKY", YES), ("ROUGH", NO), ("LEAST", "0.05")],
    ),
    made(&["remade_as_plain"], &[("ROUND", NO), ("SKY", YES), ("ROUGH", NO), ("LEAST", "0.0")]),
    made(&["remade_as_walls"], &[("ROUND", NO), ("SKY", YES), ("ROUGH", NO), ("LEAST", "0.03")]),
    made(&["remade_as_houses"], &[("ROUND", NO), ("SKY", YES), ("ROUGH", YES), ("LEAST", "0.15")]),
    made(&["remade_as_rooms"], &[("ROUND", NO), ("SKY", NO), ("ROUGH", NO), ("LEAST", "0.0")]),
];

const fn map(
    names: &'static [&'static str],
    constants: &'static [(&'static str, &'static str)],
) -> Rule {
    Rule { names, text: MAP, constants }
}

const fn made(
    names: &'static [&'static str],
    constants: &'static [(&'static str, &'static str)],
) -> Rule {
    Rule { names, text: REMADE, constants }
}

/// The technique of large pieces such as walls. Of all lamps, only the one that shines brightest on the place
/// of a piece reaches it.
pub const ONE_LAMP: &str = "bumpmap";

/// The rule for a material of a remaster that takes the place of one with this technique, so that both are as bright
/// next to each other. Also whether a single lamp shines on it.
pub fn remade(technique: &str) -> (usize, bool) {
    let old = known(technique).map(|rule| &RULES[rule]);
    let is = |text: &str| old.is_some_and(|old| old.text == text);
    let has = |constant| old.is_some_and(|old| old.constants.contains(&constant));
    let name = match () {
        () if is(BUMP) && has(("ROUGH", YES)) => "remade_as_houses",
        () if is(BUMP) => "remade_as_walls",
        () if is(INTERIOR) => "remade_as_rooms",
        () if is(DIFFUSE) => "remade_as_plain",
        () if has(("ROUND", NO)) => "remade_as_props_of_rooms",
        () => "remade_as_props",
    };
    (known(name).unwrap_or_default(), technique == ONE_LAMP)
}

/// Whether it takes colours as light, and not as the numbers of a texture.
pub fn takes_light(rule: usize) -> bool {
    RULES[rule].text == REMADE
}

/// The rule of a technique, by its name in the shader file. `None` for one that nobody has written yet.
pub fn known(name: &str) -> Option<usize> {
    RULES.iter().position(|rule| rule.names.contains(&name))
}

/// What the ground of the map of a campaign has in place of a rule, if there is something.
pub fn on_map(rule: usize) -> usize {
    let name = RULES[rule].names.first().map(|name| format!("{name} on the map"));
    name.and_then(|name| known(&name)).unwrap_or(rule)
}

/// Share of its colour that a surface shows to who looks straight at it.
pub fn straight(rule: usize) -> f32 {
    if RULES[rule].constants.contains(&("ROUGH", YES)) { 0.6 } else { 1.0 }
}

/// Whether it is drawn after everything else, and reads the picture behind it.
pub fn after(rule: usize) -> bool {
    RULES[rule].constants.contains(&("LEVEL", YES))
}

/// The rule for a technique that nobody has written yet.
pub fn usual() -> usize {
    known(USUAL).unwrap_or_default()
}

fn constants(rule: &Rule) -> String {
    let line = |(name, value): &(&str, &str)| format!("const {name} = {value};\n");
    rule.constants.iter().map(line).collect()
}

/// All rules, by their numbers.
pub fn all(with_remade: bool) -> BTreeSet<usize> {
    (0..RULES.len()).filter(|rule| with_remade || !takes_light(*rule)).collect()
}

/// Makes these rules ready on a renderer that does not have them yet, on as many threads as there are, and
/// gives their numbers there. What a program has made under one of the names of a rule takes its place.
pub fn ready(
    renderer: &mut Renderer,
    rules: &BTreeSet<usize>,
) -> Result<Vec<(usize, TechniqueId)>> {
    let known = |renderer: &Renderer, rule: usize| {
        RULES[rule].names.iter().find_map(|name| renderer.technique(name))
    };
    let missing = |rule: &&usize| known(renderer, **rule).is_none();
    let missing: Vec<usize> = rules.iter().filter(missing).copied().collect();
    let api = renderer.adapter().api;
    let made = Mutex::new(vec![]);
    let next = Mutex::new(missing.iter());
    std::thread::scope(|threads| {
        let count = std::thread::available_parallelism().map_or(4, usize::from).min(missing.len());
        for _ in 0..count {
            threads.spawn(|| {
                while let Some(rule) = next.lock().ok().and_then(|mut next| next.next()) {
                    let Rule { names, text, .. } = &RULES[*rule];
                    let parts = [COMMON, &constants(&RULES[*rule]), text];
                    let code =
                        TechniqueCode::new(names[0], &parts, api, openwarband_render::one_by_one);
                    if let Ok(mut made) = made.lock() {
                        made.push((*rule, code));
                    }
                }
            });
        }
    });
    let mut made = made.into_inner().unwrap_or_default();
    made.sort_by_key(|(rule, _)| *rule);
    for (rule, code) in made {
        renderer.create_technique(code.with_context(|| RULES[rule].names[0])?);
    }
    let id = |rule: &usize| {
        let found = known(renderer, *rule);
        Ok((*rule, found.with_context(|| format!("no technique {}", RULES[*rule].names[0]))?))
    };
    rules.iter().map(id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_render::{Api, one_by_one};

    #[test]
    fn every_rule_becomes_a_shader() {
        for rule in RULES {
            let parts = [COMMON, &constants(rule), rule.text];
            TechniqueCode::new(rule.names[0], &parts, Api::Vulkan, one_by_one)
                .map_err(|error| error.to_string())
                .unwrap();
        }
    }

    #[test]
    fn no_technique_has_two_rules() {
        let mut names: Vec<_> = RULES.iter().flat_map(|rule| rule.names).collect();
        names.sort_unstable();
        assert!(names.windows(2).all(|two| two[0] != two[1]));
        assert!(known("dot3") != known(GROUND) && known("nobody").is_none());
    }
}
