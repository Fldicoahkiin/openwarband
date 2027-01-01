//! What the player sees while a place is loaded.

use openwarband_play::World;
use openwarband_screens::{Data, Datum, Pages, Screens, Speech};

const NAME: &str = "loading";

/// Hints that the game has, `hint_1` and so on.
const MOST_HINTS: usize = 100;

/// The screen for that, with everything it needs. The game stands still meanwhile, and does not have to be asked.
pub(crate) struct Waiting {
    pages: Pages,
    language: String,
    data: Data,
    screens: Screens,
}

impl Waiting {
    /// Nothing without a module.
    pub fn new(world: &World) -> Option<Self> {
        let module = world.module.as_ref()?;
        let machine = &module.machine;
        let word = |name: &str| machine.words.text(name).map(str::to_owned);
        let hints: Vec<_> = (1..=MOST_HINTS).map_while(|at| word(&format!("hint_{at}"))).collect();
        // Another one each time that something is loaded.
        let at = (machine.state.campaign.hours * 60.0).max(0.0) as usize % hints.len().max(1);
        let hint = hints.get(at).cloned();
        let data = [
            ("said", Datum::Text(word("ui_loading").unwrap_or_else(|| "Loading...".to_owned()))),
            ("has_hint", Datum::Number(f64::from(u8::from(hint.is_some())))),
            ("hint", Datum::Text(hint.unwrap_or_default())),
            ("hint_number", Datum::Number(at as f64 + 1.0)),
            ("background", module.backgrounds[1].clone()),
        ];
        Some(Self {
            pages: machine.pages.clone(),
            language: machine.words.language.clone(),
            data: data.map(|(name, datum)| (name.to_owned(), datum)).into(),
            screens: Screens::default(),
        })
    }

    /// The screen when so much is there.
    pub fn at(&mut self, share: f32) -> &Screens {
        self.data.insert("share".to_owned(), Datum::Number(share.clamp(0.0, 1.0).into()));
        let speech = Speech { words: &|_| None, language: &self.language, taken: &|_| false };
        self.screens.show(&self.pages, NAME, Some((&self.data, &speech)));
        &self.screens
    }
}
