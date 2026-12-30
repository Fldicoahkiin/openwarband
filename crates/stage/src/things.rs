//! Props and items of a mission that are not where the file of its scene has them.

use crate::{
    place::{Levels, levels},
    stage::{Content, Stage},
};
use anyhow::Result;
use glam::Affine3A;
use std::collections::{HashMap, HashSet};

/// What a thing looks like.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    /// By the names in `scene_props.txt`, and in `item_kinds1.txt`.
    Prop(String),
    Item(String),
}

/// A thing at one moment that is not as in the file any more.
pub struct Moved {
    /// Its place in the file, or behind that.
    pub thing: usize,
    /// Nothing if it is not seen.
    pub seen: Option<(Model, Affine3A)>,
}

/// What is ready to be shown, and what is.
#[derive(Default)]
pub(crate) struct Things {
    models: HashMap<Model, usize>,
    pub levels: Vec<Levels>,
    /// Things that are not drawn where the file has them.
    pub hidden: HashSet<usize>,
    pub shown: Vec<(usize, Affine3A)>,
}

impl Things {
    pub fn knows(&self, model: &Model) -> bool {
        self.models.contains_key(model)
    }

    pub fn learn(&mut self, model: Model, levels: Levels) {
        self.models.insert(model, self.levels.len());
        self.levels.push(levels);
    }
}

impl Content<'_> {
    /// What a thing is made of. Something without a look is not seen.
    pub(crate) fn look_of(&mut self, model: &Model) -> Result<Levels> {
        let library = self.catalog.library;
        let mesh = match model {
            Model::Prop(name) => {
                let prop = library.prop(name)?;
                prop.mesh.as_ref().filter(|_| !prop.invisible())
            }
            Model::Item(name) => Some(&library.item(name)?.mesh),
        };
        let found = mesh.map(|mesh| levels(&mut self.catalog, mesh, false)).transpose()?;
        Ok(found.flatten().unwrap_or_default())
    }
}

impl Stage<'_> {
    /// Shows things where they are now. Those that are not named are where the file of the scene has them.
    pub fn arrange(&mut self, moved: impl IntoIterator<Item = Moved>) {
        let things = &mut self.content_mut().things;
        things.hidden.clear();
        things.shown.clear();
        for Moved { thing, seen } in moved {
            things.hidden.insert(thing);
            let model = seen.and_then(|(model, place)| Some((*things.models.get(&model)?, place)));
            things.shown.extend(model);
        }
    }
}
