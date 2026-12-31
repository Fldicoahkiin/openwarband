//! The visual pack of a session: read on a thread, and again whenever one of its files is saved.

use crate::draw::Drawer;
use openwarband_play::{Parameters, Watched, World};
use openwarband_render::{Api, Pack};
use openwarband_stage::visuals::{self, Read, VIEWS};
use openwarband_words::{Words, say};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
};

/// Which pack, and which of its presets. Without one it is the first.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub folder: PathBuf,
    pub preset: Option<String>,
}

/// Pictures between two looks at the files.
const OFTEN: u32 = 20;
/// Files of a pack that are looked at. A pack has far fewer.
const MOST_FILES: usize = 200;
/// Milliseconds that all steps of a pack may take for one picture. After two seconds, Windows takes the card away.
const MOST_TIME: f32 = 250.0;
/// How much one picture counts for the times of the passes.
const SHARE: f32 = 0.1;

pub(crate) struct Wearing {
    /// Without one, there is only what shows a part of the picture alone.
    wanted: Option<Wanted>,
    api: Api,
    making: Option<Receiver<anyhow::Result<Read>>>,
    /// The files that it was read from.
    files: Watched,
    pictures: u32,
    pack: Option<Arc<Pack>>,
    /// The preset that has been chosen, by its place, and the scene that this was for.
    chosen: Option<(usize, String)>,
    /// Milliseconds that each pass takes, as the mean of some pictures.
    times: Vec<(&'static str, f32)>,
    /// It took too long, and waits until one of its files is saved.
    off: bool,
}

/// The files of a pack as they are now.
fn files(folder: &Path) -> Watched {
    let folders = [folder.to_owned(), folder.join("steps"), folder.join("presets")];
    let files = folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten();
    let files = files.filter_map(|entry| {
        let entry = entry.ok()?;
        entry.metadata().is_ok_and(|about| about.is_file()).then(|| entry.path())
    });
    files.take(MOST_FILES).collect()
}

/// The time of all steps of a pack, and the one that has taken the longest, if they take too long. A pass of the engine
/// has no dot in its name.
fn too_long<'t>(times: &[(&'t str, f32)]) -> Option<(f32, &'t str)> {
    let steps = || times.iter().filter(|(name, _)| name.contains('.'));
    let all = steps().map(|(_, time)| time).sum();
    let longest = steps().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
    (all > MOST_TIME).then_some((all, longest))
}

impl Wearing {
    /// With `off`, it waits as if it had just taken too long.
    pub fn new(wanted: Option<Wanted>, api: Api, off: bool) -> Self {
        let mut new = Self {
            wanted,
            api,
            making: None,
            files: Watched::default(),
            pictures: 0,
            pack: None,
            chosen: None,
            times: vec![],
            off,
        };
        if off {
            new.files = new.present();
        } else if new.wanted.is_some() {
            new.make();
        }
        new
    }

    pub fn is_off(&self) -> bool {
        self.off
    }

    fn present(&self) -> Watched {
        self.wanted.as_ref().map(|wanted| files(&wanted.folder)).unwrap_or_default()
    }

    fn make(&mut self) {
        self.files = self.present();
        let (sender, receiver) = sync_channel(1);
        let (folder, api) = (self.wanted.as_ref().map(|wanted| wanted.folder.clone()), self.api);
        std::thread::spawn(move || {
            // Nobody may be waiting any more.
            let _ = sender.send(match folder {
                Some(folder) => visuals::read(&folder, api),
                None => visuals::read_views(api),
            });
        });
        self.making = Some(receiver);
    }

    /// Puts a pack on that has been read since the last picture, and looks whether it has to be read again. What
    /// goes wrong is told, and the pack from before stays. With `patient`, one that is being read is waited for.
    pub fn renew(&mut self, drawer: &mut Drawer, world: &mut World, patient: bool) -> Vec<Words> {
        let mut told = vec![];
        self.pictures += 1;
        self.measure(drawer.pass_times());
        let folder = self.wanted.as_ref().map(|wanted| wanted.folder.clone()).unwrap_or_default();
        let shown = folder.display();
        if self.pack.is_some()
            && let Some((time, step)) = too_long(drawer.pass_times())
        {
            told.push(say!(
                "{shown}: its steps take {time:.0} ms for one picture, and `{step}` takes the longest. The pack is off until one of its files is saved.",
                "{shown}：它的步骤画一张要 {time:.0} 毫秒，其中 `{step}` 最慢。画面包已关掉，保存其中的文件后再试。"
            ));
            told.extend(self.take_off(drawer));
            self.off = true;
        }
        if self.wanted.is_none() {
            let shows = world.parameters.value(visuals::SHOWS) > 0.0;
            if shows && self.pack.is_none() && self.making.is_none() && !self.off {
                self.make();
            } else if !shows && self.pack.is_some() {
                told.extend(self.take_off(drawer));
            }
        } else if self.making.is_none() && self.pictures.is_multiple_of(OFTEN) {
            let now = files(&folder);
            if self.files.changed() || !now.places().eq(self.files.places()) {
                self.make();
            }
        }
        let read = match &self.making {
            None => None,
            Some(coming) if patient => Some(coming.recv().ok()),
            Some(coming) => match coming.try_recv() {
                Err(TryRecvError::Empty) => None,
                read => Some(read.ok()),
            },
        };
        if let Some(read) = read {
            self.making = None;
            let put = match read {
                Some(Ok(read)) => {
                    let pack = read.0.clone();
                    drawer.wear(&folder, read).map(|()| pack)
                }
                Some(Err(why)) => Err(why),
                None => Err(anyhow::anyhow!("{}", say!("it could not be read", "读不出来"))),
            };
            match put {
                Ok(pack) => {
                    told.extend(self.name_values(&pack, &mut world.parameters));
                    (self.pack, self.off) = (Some(pack), false);
                }
                Err(why) => told.push(say!(
                    "{shown}: {why:#}. The picture stays as it was until this is put right.",
                    "{shown}：{why:#}。改好以前，画面保持原样。"
                )),
            }
        }
        // A game that begins anew has none of its values.
        if let Some(pack) = self.pack.clone()
            && self.wanted.is_some()
            && let Some(effect) = pack.effects.first().filter(|effect| effect.name != VIEWS)
            && world.parameters.find(&format!("{}{}.on", visuals::PREFIX, effect.name)).is_none()
        {
            self.name_values(&pack, &mut world.parameters);
        }
        told.extend(self.choose(drawer.scene(), &mut world.parameters));
        if self.pictures.is_multiple_of(OFTEN) || !told.is_empty() {
            world.visuals = self.tell(&folder);
        }
        told
    }

    fn take_off(&mut self, drawer: &mut Drawer) -> Option<Words> {
        self.pack = None;
        drawer.take_off().err().map(|why| say!("{why:#}", "{why:#}"))
    }

    /// Follows how long the passes take. One picture says little, since the card does several things at once.
    fn measure(&mut self, passes: &[(&'static str, f32)]) {
        let mut now: Vec<(&'static str, f32)> = vec![];
        for (name, time) in passes {
            match now.iter_mut().find(|(known, _)| known == name) {
                Some((_, sum)) => *sum += time,
                None => now.push((name, *time)),
            }
        }
        for (name, time) in &mut now {
            if let Some((_, before)) = self.times.iter().find(|(known, _)| known == name) {
                *time = before + (*time - before) * SHARE;
            }
        }
        self.times = now;
    }

    /// Makes the values of a pack parameters of the engine.
    fn name_values(&mut self, pack: &Pack, parameters: &mut Parameters) -> Option<Words> {
        self.chosen = None;
        let id = self.wanted.as_ref().and_then(|wanted| wanted.preset.as_deref());
        let place = id.map(|id| pack.presets.iter().position(|preset| preset.id == id));
        parameters.renew(visuals::PREFIX, visuals::parameters(pack, place.flatten().unwrap_or(0)));
        let id = id.filter(|_| place == Some(None))?;
        let ids: Vec<_> = pack.presets.iter().map(|preset| &*preset.id).collect();
        let ids = ids.join(", ");
        Some(say!("there is no preset `{id}`, but {ids}", "没有叫 `{id}` 的预设，有 {ids}"))
    }

    /// Takes the values of the preset that somebody wants for the scene that is there now.
    fn choose(&mut self, scene: Option<&str>, parameters: &mut Parameters) -> Vec<Words> {
        let Some(pack) = self.pack.as_ref().filter(|pack| !pack.presets.is_empty()) else {
            return vec![];
        };
        let (wanted, scene) =
            (parameters.value(visuals::PRESET) as usize, scene.unwrap_or_default());
        if self.chosen.as_ref().is_some_and(|(known, place)| *known == wanted && place == scene) {
            return vec![];
        }
        self.chosen = Some((wanted, scene.to_owned()));
        let preset = pack.presets.get(wanted);
        preset.map_or(vec![], |preset| visuals::choose(preset, scene, parameters))
    }

    /// What a panel shows.
    fn tell(&self, folder: &Path) -> openwarband_play::Visuals {
        let mut told = openwarband_play::Visuals {
            passes: self.times.iter().map(|(name, time)| ((*name).to_owned(), *time)).collect(),
            ..Default::default()
        };
        let Some(pack) = self.pack.as_ref().filter(|_| self.wanted.is_some()) else {
            return told;
        };
        let time = |effect: &str| {
            let own = self
                .times
                .iter()
                .filter(|(name, _)| name.split_once('.').is_some_and(|(of, _)| of == effect));
            own.map(|(_, time)| time).sum()
        };
        (told.name, told.about) = (pack.name.clone(), pack.about.clone());
        told.folder = folder.to_owned();
        told.presets = pack.presets.iter().map(|preset| preset.name.clone()).collect();
        let effects = pack.effects.iter().filter(|effect| effect.name != VIEWS);
        told.effects = effects
            .map(|effect| openwarband_play::VisualEffect {
                name: effect.name.clone(),
                title: effect.title.clone(),
                milliseconds: time(&effect.name),
            })
            .collect();
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_that_take_too_long_are_found() {
        let times = [("scene", 900.0), ("fog.march", 200.0), ("fog.blur", 40.0)];
        assert_eq!(too_long(&times), None);
        let times = [("scene", 1.0), ("fog.march", 200.0), ("fog.blur", 60.0)];
        assert_eq!(too_long(&times), Some((260.0, "fog.march")));
    }
}
