//! What lies over the module that is shown or played: the plugins that change it, and a saved game that goes on
//! with it.

use anyhow::Result;
use openwarband_layers::conflicts;
use openwarband_play::{Desk, Folder, Places};
use openwarband_words::say;
use std::sync::Arc;

#[derive(Clone)]
pub struct Over {
    pub desk: Desk,
    /// The module with all of it.
    pub folder: Folder,
    /// The file of the game that goes on, in place of a new campaign.
    pub saved: Option<Arc<Vec<u8>>>,
}

impl Over {
    /// Lays the plugins over the module, and says what the player should know about it.
    pub fn open(places: Places, load: Option<&str>) -> Result<Self> {
        let mut desk = Desk::open(places).map_err(anyhow::Error::msg)?;
        let mut saved = None;
        if let Some(name) = load {
            let (file, told) = desk.go_on(name).map_err(anyhow::Error::msg)?;
            told.iter().for_each(|words| println!("{name}: {words}"));
            saved = Some(Arc::new(file));
        }
        let laid = desk.laid().map_err(anyhow::Error::msg)?;
        let count = conflicts(&laid.changes).len();
        if count > 0 {
            let module = desk.module();
            let line = say!(
                "plugins want different things in {count} places: openwarband layers --module \"{module}\" conflicts",
                "插件有 {count} 处互相冲突：openwarband layers --module \"{module}\" conflicts"
            );
            println!("{line}");
        }
        Ok(Self { folder: laid.folder.clone(), desk, saved })
    }
}
