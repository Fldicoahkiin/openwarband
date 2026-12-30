//! The visual pack of a session: read on a thread, and again whenever one of its files is saved.

use crate::draw::Drawer;
use openwarband_play::{Parameters, Watched, World};
use openwarband_render::{Api, Pack};
use openwarband_stage::visuals::{self, Read};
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

pub(crate) struct Wearing {
    wanted: Wanted,
    api: Api,
    making: Option<Receiver<anyhow::Result<Read>>>,
    /// The files that it was read from.
    files: Watched,
    pictures: u32,
    pack: Option<Arc<Pack>>,
    /// The scene that the preset was chosen for.
    scene: Option<String>,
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
    pub fn new(wanted: Wanted, api: Api, off: bool) -> Self {
        let mut new = Self {
            wanted,
            api,
            making: None,
            files: Watched::default(),
            pictures: 0,
            pack: None,
            scene: None,
            off,
        };
        match off {
            true => new.files = files(&new.wanted.folder),
            false => new.make(),
        }
        new
    }

    pub fn is_off(&self) -> bool {
        self.off
    }

    fn make(&mut self) {
        self.files = files(&self.wanted.folder);
        let (sender, receiver) = sync_channel(1);
        let (folder, api) = (self.wanted.folder.clone(), self.api);
        std::thread::spawn(move || {
            // Nobody may be waiting any more.
            let _ = sender.send(visuals::read(&folder, api));
        });
        self.making = Some(receiver);
    }

    /// Puts a pack on that has been read since the last picture, and looks whether it has to be read again. What
    /// goes wrong is told, and the pack from before stays. With `patient`, one that is being read is waited for.
    pub fn renew(&mut self, drawer: &mut Drawer, world: &mut World, patient: bool) -> Vec<Words> {
        let mut told = vec![];
        self.pictures += 1;
        if self.pack.is_some()
            && let Some((time, step)) = too_long(drawer.pass_times())
        {
            let shown = self.wanted.folder.display();
            told.push(say!(
                "{shown}: its steps take {time:.0} ms for one picture, and `{step}` takes the longest. The pack is off until one of its files is saved.",
                "{shown}：它的步骤画一张要 {time:.0} 毫秒，其中 `{step}` 最慢。画面包已关掉，保存其中的文件后再试。"
            ));
            if let Err(why) = drawer.take_off() {
                told.push(say!("{why:#}", "{why:#}"));
            }
            (self.pack, self.off) = (None, true);
        }
        if self.making.is_none() && self.pictures.is_multiple_of(OFTEN) {
            let now = files(&self.wanted.folder);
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
            let shown = self.wanted.folder.display();
            let put = match read {
                Some(Ok(read)) => {
                    let pack = read.0.clone();
                    drawer.wear(&self.wanted.folder, read).map(|()| pack)
                }
                Some(Err(why)) => Err(why),
                None => Err(anyhow::anyhow!("{}", say!("it could not be read", "读不出来"))),
            };
            match put {
                Ok(pack) => {
                    world.parameters.renew(visuals::PREFIX, visuals::parameters(&pack));
                    (self.pack, self.scene, self.off) = (Some(pack), None, false);
                }
                Err(why) => told.push(say!(
                    "{shown}: {why:#}. The picture stays as it was until this is put right.",
                    "{shown}：{why:#}。改好以前，画面保持原样。"
                )),
            }
        }
        // A game that begins anew has none of its values.
        if let Some(pack) = &self.pack
            && let Some(effect) = pack.effects.first()
            && world.parameters.find(&format!("{}{}.on", visuals::PREFIX, effect.name)).is_none()
        {
            world.parameters.renew(visuals::PREFIX, visuals::parameters(pack));
            self.scene = None;
        }
        told.extend(self.choose(drawer.scene(), &mut world.parameters));
        told
    }

    /// Takes the values of the preset for the scene that is there now.
    fn choose(&mut self, scene: Option<&str>, parameters: &mut Parameters) -> Vec<Words> {
        let scene = scene.unwrap_or_default();
        let Some(pack) = self.pack.as_ref().filter(|_| self.scene.as_deref() != Some(scene)) else {
            return vec![];
        };
        self.scene = Some(scene.to_owned());
        let wanted = self.wanted.preset.as_deref();
        let preset = match wanted {
            None => pack.presets.first(),
            Some(id) => pack.presets.iter().find(|preset| preset.id == id),
        };
        match (preset, wanted) {
            (Some(preset), _) => visuals::choose(preset, scene, parameters),
            (None, None) => vec![],
            (None, Some(id)) => {
                let ids: Vec<_> = pack.presets.iter().map(|preset| &*preset.id).collect();
                let ids = ids.join(", ");
                vec![say!("there is no preset `{id}`, but {ids}", "没有叫 `{id}` 的预设，有 {ids}")]
            }
        }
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
