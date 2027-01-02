//! A pack of visuals with the values that somebody has chosen, for the time and the weather of a scene.
//!
//! Every value of a pack is a parameter of the engine, `visuals.occlusion.radius`. So modules, plugins, players and
//! AI change them like all others, and a preset is one more of those who do.

use crate::{
    flames::{Fire, burns},
    scene::Place,
    stage::Moment,
};
use anyhow::{Context, Result};
use openwarband_render::{
    Api, EffectValues, Frame, Job, LampShadows, Light, LightKind, Pack, Preset, Renderer,
    VisualsCode, VisualsId,
};
use openwarband_table::{By, Form, Parameter, Parameters, Weights, Words, say};
pub use openwarband_visuals::{PARAMETERS, VIEWS};
use openwarband_visuals::{Place as Pass, When};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Metres of sight in fog that counts as such in full.
const FOGGY: f32 = 180.0;
/// What the names of all values of a pack begin with.
pub const PREFIX: &str = "visuals.";
/// Which part of the picture is seen alone, or 0.
pub const SHOWS: &str = "picture.shows";
/// Which preset counts, by its place in the list of the pack.
pub const PRESET: &str = "visuals.preset";

/// A pack on a renderer.
struct Loaded {
    folder: PathBuf,
    pack: Arc<Pack>,
    id: VisualsId,
}

/// What a picture has beyond the light of the scene: a pack, if there is one, and shadows of lamps.
#[derive(Default)]
pub struct Visuals {
    loaded: Option<Loaded>,
    effects: Vec<EffectValues>,
    lamps: Option<LampShadows>,
    /// How bright fires without a lamp are, and lamps without a fire.
    shine: Option<[f32; 2]>,
    /// The most light that one lamp gives.
    brightest: f32,
    /// The lights of the scene, and fires.
    lights: Vec<Light>,
    /// Some fire has got light that the scene has none for.
    fires: bool,
    /// The lights are not those of the scene.
    relit: bool,
}

/// The parameter for one of the numbers of a value: `name`, or `name[2]` for the second of several.
fn number(effect: &str, value: &str, count: usize, n: usize) -> String {
    match count {
        1 => format!("{PREFIX}{effect}.{value}"),
        _ => format!("{PREFIX}{effect}.{value}[{}]", n + 1),
    }
}

/// The values of a pack as parameters, for [`Parameters::renew`] with [`PREFIX`]. `preset` is the place of the one that
/// counts at first.
pub fn parameters(pack: &Pack, preset: usize) -> Vec<Parameter> {
    let mut out = vec![];
    if !pack.presets.is_empty() {
        let names = |pick: fn(&Words) -> &str| {
            let all = pack.presets.iter().zip(0..);
            all.map(|(preset, n)| format!("{n} {}", pick(&preset.name))).collect::<Vec<_>>()
        };
        let (en, zh) = (names(|name| &name.en).join(", "), names(|name| &name.zh).join("，"));
        let text = say!("The preset of the pack: {en}.", "画面包的预设：{zh}。");
        let most = (pack.presets.len() - 1) as f64;
        out.push(Parameter::own(PRESET.into(), preset as f64, [0.0, most], Form::Whole, text));
    }
    for effect in pack.effects.iter().filter(|effect| effect.name != VIEWS) {
        let name = format!("{PREFIX}{}.on", effect.name);
        let on = f64::from(u8::from(effect.on));
        let Words { en, zh } = &effect.title;
        let text = say!("{en}: on or off.", "{zh}：开或关。");
        out.push(Parameter::own(name, on, [0.0, 1.0], Form::Switch, text));
        for value in &effect.values {
            let form = if value.switch { Form::Switch } else { Form::Number };
            for (n, start) in value.start.iter().enumerate() {
                let name = number(&effect.name, &value.name, value.start.len(), n);
                let wide = |v: f32| v.to_string().parse().unwrap_or(f64::from(v));
                let limits = value.range.map(wide);
                let one = Parameter::own(name, wide(*start), limits, form, value.text.clone());
                out.push(one.varying());
            }
        }
    }
    out
}

/// Gives the parameters the values of a preset, and those that it has for this scene, in place of any other preset.
/// What the engine does not know is told, and the rest counts.
pub fn choose(preset: &Preset, scene: &str, parameters: &mut Parameters) -> Vec<Words> {
    parameters.take_back(|by| matches!(by, By::Preset(_)));
    let own = preset.scenes.iter().filter(|(name, _)| name == scene).flat_map(|(_, values)| values);
    let values = preset.values.iter().chain(own).map(|(name, numbers)| (PREFIX, name, numbers));
    let engine = preset.engine.iter().map(|(name, numbers)| ("", name, numbers));
    let mut wrong = vec![];
    for (prefix, name, numbers) in values.chain(engine) {
        if name == PRESET {
            wrong.push(say!("a preset cannot choose a preset", "预设里不能再选预设"));
            continue;
        }
        let (plain, moment) = name.split_once('@').map_or((&**name, None), |(a, b)| (a, Some(b)));
        for (n, value) in numbers.iter().enumerate() {
            let place = if numbers.len() > 1 { format!("[{}]", n + 1) } else { String::new() };
            let moment = moment.map(|moment| format!("@{moment}")).unwrap_or_default();
            let name = format!("{prefix}{plain}{place}{moment}");
            let form = parameters.find(&name).map(|parameter| parameter.form);
            let by = By::Preset(preset.id.clone());
            let set = match form {
                Some(Form::Switch) => parameters.set(by, &name, *value > 0.5),
                _ => parameters.set(by, &name, *value),
            };
            wrong.extend(set.err());
        }
    }
    wrong
}

/// Does all parts of a job on as many threads as there are.
pub fn on_threads(count: usize, job: Job) {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(count);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let n = next.fetch_add(1, Ordering::Relaxed)
                    && n < count
                {
                    job(n);
                }
            });
        }
    });
}

/// A pack with its shaders.
pub type Read = (Arc<Pack>, VisualsCode);

/// Reads a folder and makes its shaders. Any thread can do this.
pub fn read(folder: &Path, api: Api) -> Result<Read> {
    let pack = Pack::read(folder).map_err(|problem| anyhow::anyhow!("{problem}"))?;
    prepare(pack, api).with_context(|| folder.display().to_string())
}

/// What shows a part of the picture alone, for when there is no pack.
pub fn read_views(api: Api) -> Result<Read> {
    prepare(Pack::default(), api)
}

fn prepare(pack: Pack, api: Api) -> Result<Read> {
    let pack = pack.with_views().map_err(|problem| anyhow::anyhow!("{problem}"))?;
    let pack = Arc::new(pack);
    let code = VisualsCode::new(pack.clone(), api, on_threads)?;
    Ok((pack, code))
}

impl Visuals {
    /// Puts a pack onto the renderer, in place of the one that was there.
    pub fn put(
        &mut self,
        renderer: &mut Renderer,
        folder: &Path,
        (pack, code): Read,
    ) -> Result<()> {
        let id = renderer.create_visuals(&code)?;
        self.remove(renderer)?;
        self.loaded = Some(Loaded { folder: folder.to_owned(), pack, id });
        Ok(())
    }

    pub fn remove(&mut self, renderer: &mut Renderer) -> Result<()> {
        self.effects.clear();
        match self.loaded.take() {
            Some(loaded) => Ok(renderer.destroy_visuals(loaded.id)?),
            None => Ok(()),
        }
    }

    /// There is something that changes the picture.
    pub fn any(&self) -> bool {
        self.loaded.is_some() || self.lamps.is_some() || self.brightest > 0.0 || self.relit
    }

    /// The pack that is there, and its folder.
    pub fn pack(&self) -> Option<(&Arc<Pack>, &Path)> {
        self.loaded.as_ref().map(|loaded| (&loaded.pack, &*loaded.folder))
    }

    /// Looks up what the parameters are at present. They have the values of this pack.
    pub fn follow(&mut self, parameters: &Parameters, weights: &Weights) {
        let value = |name: &str| parameters.value_at(name, weights) as f32;
        let shows = parameters.value(SHOWS) as f32;
        // Whether steps of the pack find out where some light gets to.
        let looks = |place| {
            self.loaded.as_ref().is_some_and(|loaded| {
                let mut own =
                    loaded.pack.steps.iter().filter(|step| step.when == When::Instead(place));
                own.any(|step| {
                    let effect = &loaded.pack.effects[step.effect].name;
                    value(&format!("{PREFIX}{effect}.on")) > 0.5
                })
            })
        };
        let effect = |effect: &openwarband_render::PackEffect| match &*effect.name {
            VIEWS => {
                let own = [Pass::SunLight, Pass::LampLight]
                    .map(|place| f32::from(u8::from(looks(place))));
                EffectValues { on: shows > 0.0, numbers: vec![shows, own[0], own[1]] }
            }
            name => EffectValues {
                on: value(&format!("{PREFIX}{name}.on")) > 0.5,
                numbers: (effect.values.iter())
                    .flat_map(|value| {
                        let count = value.start.len();
                        (0..count).map(move |n| number(name, &value.name, count, n))
                    })
                    .map(|name| value(&name))
                    .collect(),
            },
        };
        let effects = self.loaded.iter().flat_map(|loaded| &loaded.pack.effects);
        self.effects = effects.map(effect).collect();
        self.lamps = lamp_shadows(parameters);
        self.brightest = parameters.value_at("lamps.brightest", weights) as f32;
        let shine = ["lamps.fires", "lamps.hidden"];
        self.shine = Some(shine.map(|name| parameters.value_at(name, weights) as f32));
    }

    /// Works out how bright the lamps of a scene and its fires are, and which of them cast shadows.
    /// So many of the lights belong to the scene, and people carry the others.
    pub fn light(&mut self, lights: &[Light], own: usize, fires: &[Fire]) {
        let [bright, hidden] = self.shine.unwrap_or([0.0, 1.0]);
        self.lights = lights.to_vec();
        let lamps = || lights.iter().filter(|light| light.kind == LightKind::Point);
        let theirs = self.lights.iter_mut().take(own);
        for light in theirs.filter(|light| light.kind == LightKind::Point) {
            light.casts_shadow = burns(fires, light.place.into());
            if !light.casts_shadow {
                light.color = light.color.map(|color| color * hidden);
            }
        }
        let lit = |fire: &&Fire| lamps().any(|lamp| burns([*fire], lamp.place.into()));
        let unlit = self.loaded.as_ref().map_or(&[][..], |loaded| &loaded.pack.unlit);
        let may = |fire: &&Fire| !unlit.iter().any(|name| **name == *fire.prop);
        let dark = fires.iter().filter(|fire| bright > 0.0 && may(fire) && !lit(fire));
        let before = self.lights.len();
        self.lights.extend(dark.map(|fire| {
            let color = fire.light * bright;
            Light {
                kind: LightKind::Point,
                place: fire.place.into(),
                color: (color * std::f32::consts::PI).into(),
                // As for the lamps of props.
                range: color.element_sum() * 10.0,
                casts_shadow: true,
            }
        }));
        self.fires = self.lights.len() > before;
        self.relit = self.fires || hidden != 1.0;
    }

    /// Whether lamps throw shadows.
    pub(crate) fn has_lamp_shadows(&self) -> bool {
        self.lamps.is_some()
    }

    /// The frame with all of this. It stays as it is if there is nothing.
    pub fn over<'f>(&'f self, frame: Frame<'f>, moment: &Moment, room: bool) -> Frame<'f> {
        if !self.any() {
            return frame;
        }
        let steps = self.loaded.as_ref().map(|loaded| loaded.id);
        let visuals = openwarband_render::Visuals {
            steps,
            effects: &self.effects,
            lamps: self.lamps,
            brightest: self.brightest,
            still: moment.still,
            room,
        };
        // One lamp for a whole wall was never meant for a fire next to it.
        let only_light = if self.fires { &[] } else { frame.only_light };
        Frame { visuals: Some(visuals), lights: &self.lights, only_light, ..frame }
    }
}

/// Shadows of lamps, if any have some.
pub fn lamp_shadows(parameters: &Parameters) -> Option<LampShadows> {
    let [count, resolution] =
        ["lamps.shadows", "lamps.shadow_size"].map(|name| parameters.value(name) as u32);
    (count > 0).then_some(LampShadows { count, resolution })
}

/// The same for a scene at its hour and in its weather.
pub fn weights_of(place: &Place, room: bool) -> Weights {
    let fog = match place.fog_distance {
        Some(metres) => f64::from(FOGGY / metres.max(1.0)),
        None => f64::from(place.haze) / 100.0,
    };
    weights(f64::from(place.hour), f64::from(place.clouds) / 100.0, fog.min(1.0), room)
}

/// How much a scene is one of the times that values can be for. Skies change with whole hours, at 5, 7, 18 and 20. The
/// hour before each is the way there.
pub fn weights(hour: f64, clouds: f64, fog: f64, room: bool) -> Weights {
    let since = |from: f64| (hour.rem_euclid(24.0) - from).clamp(0.0, 1.0);
    let night = 1.0 - since(4.0) + since(19.0);
    let dawn = since(4.0) - since(6.0) + since(17.0) - since(19.0);
    Weights { dawn, night, clouds, fog, room: f64::from(u8::from(room)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn evening() -> Pack {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/visuals/evening");
        Pack::read(Path::new(folder)).unwrap()
    }

    #[test]
    fn values_of_a_pack_are_parameters() {
        let pack = evening();
        let mut all = Parameters::of(&PARAMETERS);
        all.renew(PREFIX, parameters(&pack, 0));
        let names = all.iter().map(|one| one.name()).filter(|name| name.starts_with(PREFIX));
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "visuals.evening.corners",
                "visuals.evening.haze",
                "visuals.evening.on",
                "visuals.evening.tint[1]",
                "visuals.evening.tint[2]",
                "visuals.evening.tint[3]",
                "visuals.preset",
            ]
        );
        let haze = all.find("visuals.evening.haze").unwrap();
        assert_eq!(
            (haze.start, haze.limits, haze.text().zh),
            (0.15, [0.0, 1.0], "光散开多少".into())
        );
        assert_eq!(choose(&pack.presets[1], "scn_any", &mut all), []);
        let night = Weights { night: 1.0, ..Weights::default() };
        assert_eq!(all.value_at("visuals.evening.haze", &night), 0.6);
        assert_eq!(choose(&pack.presets[0], "scn_any", &mut all), []);
        assert_eq!(all.value_at("visuals.evening.haze", &night), 0.0);
        assert_eq!(all.value("visuals.evening.corners"), 0.35);
    }

    #[test]
    fn a_scene_has_values_of_its_own() {
        let text = "return { values = { [\"evening.haze\"] = 0.2 }, engine = { [\"lamps.shadows\"] = 4, [\"lamps.shadwos\"] = 4 },\n\
            scenes = { scn_town_1_tavern = { [\"evening.haze\"] = 0.7 } } }";
        let preset = Preset::parse("mine", text).unwrap();
        let mut all = Parameters::of(&PARAMETERS);
        all.renew(PREFIX, parameters(&evening(), 0));
        let wrong = choose(&preset, "scn_town_1_tavern", &mut all);
        assert!(wrong.len() == 1 && wrong[0].en.contains("`lamps.shadows`"), "{wrong:?}");
        assert_eq!(all.value("visuals.evening.haze"), 0.7);
        assert_eq!(lamp_shadows(&all).unwrap().count, 4);
        choose(&preset, "scn_village_1", &mut all);
        assert_eq!(all.value("visuals.evening.haze"), 0.2);
    }

    #[test]
    fn a_lamp_beside_a_torch_is_that_of_the_torch() {
        let fire = |x: f32| {
            let source = Vec3::new(x, 0.0, 2.0);
            Fire { prop: "torch".into(), source, place: source + Vec3::Z * 0.6, light: Vec3::ONE }
        };
        let lamp = |x: f32| Light {
            kind: LightKind::Point,
            place: [x, 0.0, 2.0],
            color: [4.0; 3],
            range: 10.0,
            casts_shadow: false,
        };
        let mut visuals = Visuals { shine: Some([1.0, 0.25]), ..Visuals::default() };
        // One torch with its lamp, a lamp that no fire stands for, and a torch without a lamp.
        visuals.light(&[lamp(0.75), lamp(5.0)], 2, &[fire(0.0), fire(9.0)]);
        let found: Vec<_> =
            visuals.lights.iter().map(|l| (l.place[0], l.color[0], l.casts_shadow)).collect();
        assert_eq!(found[..2], [(0.75, 4.0, true), (5.0, 1.0, false)]);
        assert!(found.len() == 3 && found[2].0 == 9.0 && found[2].2, "{found:?}");
    }

    #[test]
    fn one_time_of_the_day_passes_into_another() {
        let at = |hour| {
            let weights = weights(hour, 0.0, 0.0, false);
            (weights.dawn, weights.night)
        };
        assert_eq!(
            [at(12.0), at(7.0), at(5.0), at(6.0)],
            [(0.0, 0.0), (0.0, 0.0), (1.0, 0.0), (1.0, 0.0)]
        );
        assert_eq!(
            [at(18.0), at(19.0), at(20.0), at(2.0)],
            [(1.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 1.0)]
        );
        assert_eq!([at(4.5), at(19.25)], [(0.5, 0.5), (0.75, 0.25)]);
    }
}
