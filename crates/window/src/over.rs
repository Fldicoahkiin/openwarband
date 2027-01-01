//! What lies over the module that is shown or played: the plugins that change it, and a saved game that goes on
//! with it.

use crate::session::Campaign;
use anyhow::Result;
use openwarband_layers::conflicts;
use openwarband_play::{Desk, Folder, Module, Places, Settings, Translation};
use openwarband_words::{Words, say};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// What a session leaves to the next one, whatever that was told at the start of the program.
#[derive(Clone, Debug, Default)]
pub struct Left {
    /// All that the player has set.
    pub values: Settings,
    /// Agents still get in. The player may have taken the game back.
    pub agent: bool,
    /// The visual pack was taken off, since it took too long.
    pub pack_off: bool,
}

#[derive(Clone)]
pub struct Over {
    pub desk: Desk,
    /// The module with all of it.
    pub folder: Folder,
    /// The file of the game that goes on, in place of a new campaign.
    pub saved: Option<Arc<Vec<u8>>>,
    /// Whoever runs the session can begin another one with [`Self::goes_on`].
    pub reopens: bool,
    /// What the session before this one has left, if there was one.
    pub left: Option<Left>,
    /// What the player should know before he plays.
    pub notice: Vec<Words>,
}

impl Over {
    /// Lays the plugins over the module, and says what the player should know about it.
    pub fn open(places: Places, load: Option<&str>) -> Result<Self> {
        let desk = Desk::open(places).map_err(anyhow::Error::msg)?;
        Self::with(desk, load)
    }

    /// The same for a game that the player starts himself, which is compared with the last one that got going.
    pub fn play(places: Places, load: Option<&str>) -> Result<Self> {
        let mut desk = Desk::open(places).map_err(anyhow::Error::msg)?;
        let notice = desk.starts().map_err(anyhow::Error::msg)?;
        notice.iter().for_each(|words| println!("{words}"));
        Ok(Self { notice, ..Self::with(desk, load)? })
    }

    /// The game is there and the player can play. The next start compares itself with this one.
    pub fn got_going(&mut self) -> Result<()> {
        self.desk.got_going().map_err(anyhow::Error::msg)
    }

    /// The same module laid as a saved game of the setup needs it, if that game goes on with it.
    pub fn goes_on(&self, name: &str) -> Result<Self> {
        let over = Self { reopens: self.reopens, ..Self::with(self.desk.clone(), Some(name))? };
        if let Some(file) = &over.saved {
            // It is tried here, while the player can still be told what is wrong.
            Module::open_translated(&over.folder, Translation::default())?.go_on(file)?;
        }
        Ok(over)
    }

    /// Lets a campaign of the player keep its games in the setup, and gives the file for his settings. Saved games
    /// in the folder `old`, from before there were setups, come along.
    pub fn keep(&self, campaign: &mut Campaign, old: Option<&Path>) -> Result<Option<PathBuf>> {
        let Some(setup) = self.desk.setup() else { return Ok(None) };
        std::fs::create_dir_all(setup.folder())?;
        campaign.saves = Some(setup.saves_folder());
        let usual = setup.usual();
        let count = old.map_or(Ok(0), |old| usual.take_saves(old)).map_err(anyhow::Error::msg)?;
        if count > 0 {
            let folder = usual.saves_folder();
            let folder = folder.display();
            println!(
                "{}",
                say!("{count} saved games lie in {folder} now", "{count} 个存档移到了 {folder}")
            );
        }
        Ok(Some(setup.settings_file()))
    }

    fn with(mut desk: Desk, load: Option<&str>) -> Result<Self> {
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
        Ok(Self {
            folder: laid.folder.clone(),
            desk,
            saved,
            reopens: false,
            left: None,
            notice: vec![],
        })
    }
}
