//! A graph in a file that somebody edits while the game runs.

use crate::{Error, Figure, Graph, Result};
use openwarband_table::MOST_BYTES;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

/// How old a file has to be before it is read. Whoever saves it may still be writing.
const SETTLED: Duration = Duration::from_millis(100);

pub struct GraphFile {
    path: PathBuf,
    /// As it stands in what is wrong with it.
    name: String,
    figure: Arc<Figure>,
    graph: Arc<Graph>,
    /// When it was saved, and how long it was, when it was read last.
    seen: Option<(SystemTime, u64)>,
    text: Vec<u8>,
}

impl GraphFile {
    /// Reads the graph of a file for a figure. `name` is what people call the file.
    pub fn open(path: &Path, name: &str, figure: Arc<Figure>) -> Result<Self> {
        let seen = stamp(path);
        let text = read(path)?;
        let graph = Arc::new(graph(&text, name, &figure)?);
        Ok(Self { path: path.to_owned(), name: name.to_owned(), figure, graph, seen, text })
    }

    /// The model that the graph in a file names. `name` is what people call the file.
    pub fn model(path: &Path, name: &str) -> Result<Option<String>> {
        let text = read(path)?;
        let model = Graph::model(&String::from_utf8_lossy(&text));
        model.map_err(|problem| Error::Graph(vec![problem.in_file(name.to_owned())]))
    }

    /// The last version without a mistake.
    pub fn graph(&self) -> &Arc<Graph> {
        &self.graph
    }

    /// Looks whether the file has been saved, and reads it if so. Gives the new version, or what is wrong
    /// with it, once for each time that it is saved. A game asks a few times a second: it costs a look at
    /// the file's date. Hand a new version to [`World::change_graph`](crate::World::change_graph).
    pub fn refresh(&mut self) -> Option<Result<Arc<Graph>>> {
        // A file that is missing for a moment is being replaced.
        let now = stamp(&self.path)?;
        let age = now.0.elapsed().unwrap_or(SETTLED);
        if self.seen == Some(now) || age < SETTLED {
            return None;
        }
        self.seen = Some(now);
        let text = match read(&self.path) {
            Ok(text) if text == self.text => return None,
            Ok(text) => text,
            Err(error) => return Some(Err(error)),
        };
        let found = graph(&text, &self.name, &self.figure).map(Arc::new);
        self.text = text;
        if let Ok(graph) = &found {
            self.graph = graph.clone();
        }
        Some(found)
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// The bytes of a file, and one more than may be there of one that is too long.
fn read(path: &Path) -> Result<Vec<u8>> {
    let mut text = vec![];
    let file = File::open(path).map_err(|source| Error::file(path, source))?;
    let read = file.take(MOST_BYTES as u64 + 1).read_to_end(&mut text);
    read.map_err(|source| Error::file(path, source))?;
    Ok(text)
}

fn graph(text: &[u8], name: &str, figure: &Figure) -> Result<Graph> {
    // What is no text has signs in it that no graph has, and the message names their line.
    Graph::read(&String::from_utf8_lossy(text), name, figure).map_err(Error::Graph)
}
