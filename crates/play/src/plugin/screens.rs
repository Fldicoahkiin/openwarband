//! Screens of the engine that a module or a plugin has in files of its own: `screens/<name>.lua` in place of the
//! one of the original, and `changes/<name>.lua` for some of its parts.

use super::{Host, Problem, files};
use openwarband_screens::{Controls, Look, Page};
use openwarband_table::{Problem as Mistake, Saved};
use openwarband_words::say;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// What controls look like, on every screen. A file only has those that it replaces.
const CONTROLS: &str = "screens/controls.lua";

/// Files that decide what screens look like, and how each was when it was read.
pub(super) type Looked = Vec<(PathBuf, Saved)>;

/// Whoever may have screens, in the order in which they count: the module, and then the plugins.
type Sources = Vec<(String, PathBuf)>;

impl Host {
    fn screen_sources(&self) -> Sources {
        let world = self.world();
        let module =
            world.module.as_ref().map(|module| (module.name.clone(), module.folder.clone()));
        let plugins = self.order.iter().filter_map(|id| {
            let slot = self.slots.get(id)?;
            slot.instance.is_some().then(|| (id.clone(), slot.folder.clone()))
        });
        module.into_iter().chain(plugins).collect()
    }

    /// Reads the files of screens again if one of them has come, gone or changed. One with a mistake counts as
    /// if it were not there, and the problem says on which line it is.
    pub(super) fn refresh_screens(&mut self) {
        let sources = self.screen_sources();
        let names: Vec<_> = match &self.world().module {
            Some(module) => module.machine.pages.names().collect(),
            None => return,
        };
        let path = |kind: &str, name: &str| format!("{kind}/{name}.lua");
        let places: Vec<_> = (sources.iter())
            .flat_map(|(_, folder)| {
                let of = |kind| names.iter().map(move |name| folder.join(path(kind, name)));
                of("screens").chain(of("changes")).chain([folder.join(CONTROLS)])
            })
            .collect();
        let same = places.iter().eq(self.screens.iter().map(|(place, _)| place));
        // Each of them is looked at, since more than one may have changed.
        let changed =
            self.screens.iter_mut().filter_map(|(at, saved)| saved.changed(at).then_some(()));
        if changed.count() == 0 && same {
            return;
        }
        if !same {
            let look = |at: PathBuf| (at.clone(), Saved::look(&at));
            self.screens = places.into_iter().map(look).collect();
        }
        let mut problems = vec![];
        let mut wrong = |id: &str, file: &str, mistake: Mistake| {
            let Mistake { line, what, hint, .. } = mistake;
            let what = if hint.is_empty() { what } else { format!("{what}. {hint}") };
            problems.push(Problem {
                file: Some(format!("{id}/{file}")),
                line: (line > 0).then_some(line),
                note: Some(
                    say!(
                        "Everything is as if this file were not there until it is put right.",
                        "改好以前，就当没有这个文件。"
                    )
                    .to_string(),
                ),
                ..Problem::of(id, what)
            });
        };
        let mut controls = Controls::original();
        for (id, folder) in &sources {
            let changed = read(folder, CONTROLS).and_then(|text| {
                let Some(text) = text else { return Ok(None) };
                let mut changed = controls.as_ref().clone();
                changed.change(&text).map(|()| Some(changed))
            });
            match changed {
                Ok(changed) => controls = changed.map(Arc::new).unwrap_or(controls),
                Err(mistake) => wrong(id, CONTROLS, mistake),
            }
        }
        for name in names {
            let mut page: Option<Page> = None;
            for (id, folder) in &sources {
                let file = path("screens", name);
                match read(folder, &file).and_then(|text| text.map(|t| Page::read(&t)).transpose())
                {
                    Ok(own) => page = own.or(page),
                    Err(mistake) => wrong(id, &file, mistake),
                }
                let file = path("changes", name);
                let changed = read(folder, &file).and_then(|text| {
                    let Some(text) = text else { return Ok(None) };
                    let world = self.world();
                    let pages = world.module.as_ref().map(|module| &module.machine.pages);
                    let original = || pages.and_then(|pages| pages.original(name)).cloned();
                    let Some(mut changed) = page.clone().or_else(original) else { return Ok(None) };
                    changed.change(&text).map(|()| Some(changed))
                });
                match changed {
                    Ok(changed) => page = changed.or(page),
                    Err(mistake) => wrong(id, &file, mistake),
                }
            }
            if let Some(module) = &mut self.world_mut().module {
                module.machine.pages.set(name, page);
            }
        }
        if let Some(module) = &mut self.world_mut().module {
            module.machine.screens.controls = Look(controls);
        }
        self.problems.extend(problems);
    }
}

/// The text of a file, if it is there.
fn read(folder: &Path, path: &str) -> Result<Option<String>, Mistake> {
    if !folder.join(path).exists() {
        return Ok(None);
    }
    let (_, bytes) = files::read(folder, path).map_err(|refusal| Mistake::new(0, refusal.why))?;
    let text = String::from_utf8(bytes);
    text.map(Some)
        .map_err(|_| Mistake::new(0, say!("it is no text in UTF-8", "它不是 UTF-8 的文本")))
}
