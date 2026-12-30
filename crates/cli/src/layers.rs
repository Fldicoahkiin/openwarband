//! Small modules over a large one: which ones there are, in which order, and who has changed what.

use anyhow::Result;
use clap::Args;
use openwarband_layers::{Desk, Places, Who};
use openwarband_words::Language;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Args)]
pub struct Layers {
    /// Folder of the game, with Modules in it
    #[arg(long, env = "OPENWARBAND_GAME")]
    game: PathBuf,
    /// The module that the plugins lie over
    #[arg(long, default_value = "Native")]
    module: String,
    /// Folder that holds plugins, each in a folder of its own. That of the player if left out
    #[arg(long)]
    plugins: Vec<PathBuf>,
    /// One of the setups of the module, in place of the last one
    #[arg(long)]
    setup: Option<String>,
    /// Folder of all setups. That of the player if left out
    #[arg(long)]
    setups: Option<PathBuf>,
    /// The language of the answer, `en` or `zh`. That of the system if left out
    #[arg(long)]
    language: Option<String>,
    /// What to do, such as `who itm_sword.value`. `list` if left out; `docs/plugins.md` has all of them
    #[arg(trailing_var_arg = true)]
    command: Vec<String>,
}

impl Layers {
    pub fn run(self) -> Result<Value> {
        self.language.as_deref().map_or_else(Language::of_the_system, Language::named).speak();
        let own = |name| openwarband_mcp::key::usual_place().map(|path| path.with_file_name(name));
        let plugins = match self.plugins.is_empty() {
            true => vec![own("plugins")?],
            false => self.plugins,
        };
        let places = Places {
            game: self.game,
            module: self.module,
            plugins,
            only: vec![],
            setups: Some(self.setups.map_or_else(|| own("setups"), Ok)?),
            setup: self.setup,
        };
        let command = match self.command.is_empty() {
            true => "list".to_owned(),
            false => self.command.join(" "),
        };
        let answer = Desk::open(places).and_then(|mut desk| desk.ask(&command, &Who::Player));
        answer.map(Value::Object).map_err(anyhow::Error::msg)
    }
}
