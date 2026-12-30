//! Props and items of a mission that are not where the file of its scene has them.

use crate::{
    place::{Levels, levels_as},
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
    /// A prop at one of its frames, and with other materials for some parts, by their numbers, or for all with -1.
    Changed {
        prop: String,
        frame: Option<i32>,
        paints: Vec<(i64, String)>,
    },
}

impl Model {
    /// As its table has it.
    fn plain(&self) -> Self {
        match self {
            Self::Changed { prop, .. } => Self::Prop(prop.clone()),
            other => other.clone(),
        }
    }
}

/// Props that look otherwise than in their table, in all pictures of one scene.
const MOST_CHANGED: usize = 1024;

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
    changed: usize,
    pub levels: Vec<Levels>,
    /// Things that are not drawn where the file has them.
    pub hidden: HashSet<usize>,
    pub shown: Vec<(usize, Affine3A)>,
}

impl Things {
    /// Whether nothing has to be done for it. Beyond a number, whatever looks otherwise stays as in its table.
    pub fn knows(&self, model: &Model) -> bool {
        self.models.contains_key(model)
            || matches!(model, Model::Changed { .. }) && self.changed >= MOST_CHANGED
    }

    /// What comes nearest to something that is not ready: the prop at another frame, or as its table has it.
    fn like(&self, model: &Model) -> Option<usize> {
        let Model::Changed { prop, frame: Some(wanted), paints } = model else {
            return self.models.get(&model.plain()).copied();
        };
        let near = self.models.iter().filter_map(|(own, place)| match own {
            Model::Changed { prop: own, frame: Some(frame), paints: painted }
                if own == prop && painted == paints =>
            {
                Some((frame.abs_diff(*wanted), *place))
            }
            _ => None,
        });
        near.min().map(|(_, place)| place).or_else(|| self.models.get(&model.plain()).copied())
    }

    pub fn learn(&mut self, model: Model, levels: Levels) {
        self.changed += usize::from(matches!(model, Model::Changed { .. }));
        self.models.insert(model, self.levels.len());
        self.levels.push(levels);
    }
}

impl Content<'_> {
    /// What a thing is made of. Something without a look is not seen.
    pub(crate) fn look_of(&mut self, model: &Model) -> Result<Levels> {
        let library = self.catalog.library;
        let look = match model {
            Model::Changed { frame, paints, .. } => (*frame, &paints[..]),
            _ => (None, &[][..]),
        };
        let mesh = match model {
            Model::Prop(name) | Model::Changed { prop: name, .. } => {
                let prop = library.prop(name)?;
                prop.mesh.as_ref().filter(|_| !prop.invisible())
            }
            Model::Item(name) => Some(&library.item(name)?.mesh),
        };
        let found = mesh.map(|mesh| levels_as(&mut self.catalog, mesh, false, look)).transpose()?;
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
            let known =
                |model: &Model| things.models.get(model).copied().or_else(|| things.like(model));
            let model = seen.and_then(|(model, place)| Some((known(&model)?, place)));
            things.shown.extend(model);
        }
    }
}
