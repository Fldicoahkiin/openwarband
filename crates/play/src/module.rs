//! The module that a game is played with: its scripts, and what belongs to a campaign.

use crate::{Error, Event, Result, World, input::Change};
use openwarband_screens::{Act, Shelf, draw};
use openwarband_script::{Event as Told, Machine, Making, Rules, State, Translation};
use openwarband_table::{By, Origin};
use std::{path::Path, rc::Rc};

/// The numbers that scripts have for keys, by our names for them. They are those of `header_triggers.py`.
#[rustfmt::skip]
const KEYS: &[(&str, i64)] = &[
    ("escape", 0x01), ("1", 0x02), ("2", 0x03), ("3", 0x04), ("4", 0x05), ("5", 0x06), ("6", 0x07),
    ("7", 0x08), ("8", 0x09), ("9", 0x0a), ("0", 0x0b), ("minus", 0x0c), ("equals", 0x0d),
    ("backspace", 0x0e), ("tab", 0x0f), ("q", 0x10), ("w", 0x11), ("e", 0x12), ("r", 0x13),
    ("t", 0x14), ("y", 0x15), ("u", 0x16), ("i", 0x17), ("o", 0x18), ("p", 0x19),
    ("left_bracket", 0x1a), ("right_bracket", 0x1b), ("enter", 0x1c), ("left_ctrl", 0x1d),
    ("a", 0x1e), ("s", 0x1f), ("d", 0x20), ("f", 0x21), ("g", 0x22), ("h", 0x23), ("j", 0x24),
    ("k", 0x25), ("l", 0x26), ("semicolon", 0x27), ("quote", 0x28), ("backquote", 0x29),
    ("left_shift", 0x2a), ("backslash", 0x2b), ("z", 0x2c), ("x", 0x2d), ("c", 0x2e), ("v", 0x2f),
    ("b", 0x30), ("n", 0x31), ("m", 0x32), ("comma", 0x33), ("period", 0x34), ("slash", 0x35),
    ("right_shift", 0x36), ("num_multiply", 0x37), ("left_alt", 0x38), ("space", 0x39),
    ("caps_lock", 0x3a), ("f1", 0x3b), ("f2", 0x3c), ("f3", 0x3d), ("f4", 0x3e), ("f5", 0x3f),
    ("f6", 0x40), ("f7", 0x41), ("f8", 0x42), ("f9", 0x43), ("f10", 0x44), ("num_7", 0x47),
    ("num_8", 0x48), ("num_9", 0x49), ("num_subtract", 0x4a), ("num_4", 0x4b), ("num_5", 0x4c),
    ("num_6", 0x4d), ("num_add", 0x4e), ("num_1", 0x4f), ("num_2", 0x50), ("num_3", 0x51),
    ("num_0", 0x52), ("num_decimal", 0x53), ("f11", 0x57), ("f12", 0x58), ("num_enter", 0x9c),
    ("right_ctrl", 0x9d), ("num_divide", 0xb5), ("right_alt", 0xb8), ("home", 0xc7), ("up", 0xc8),
    ("page_up", 0xc9), ("left", 0xcb), ("right", 0xcd), ("end", 0xcf), ("down", 0xd0),
    ("page_down", 0xd1), ("insert", 0xd2), ("delete", 0xd3), ("mouse_left", 0xe0),
    ("mouse_right", 0xe1), ("mouse_middle", 0xe2), ("mouse_4", 0xe3), ("mouse_5", 0xe4),
    ("pad_a", 0xf0), ("pad_b", 0xf1), ("pad_x", 0xf2), ("pad_y", 0xf3), ("pad_up", 0xf4),
    ("pad_down", 0xf5), ("pad_right", 0xf6), ("pad_left", 0xf7), ("pad_start", 0xf8),
    ("pad_back", 0xf9), ("pad_right_shoulder", 0xfa), ("pad_left_shoulder", 0xfb),
    ("pad_left_trigger", 0xfc), ("pad_right_trigger", 0xfd), ("pad_right_thumb", 0xfe),
    ("pad_left_thumb", 0xff),
];

/// The module of a world.
#[derive(Debug)]
pub struct Module {
    /// The name of its folder.
    pub name: String,
    pub machine: Box<Machine>,
    begun: bool,
    /// Whether somebody loads the scenes that scripts send the player into, see [`World::mission_wanted`].
    pub shows_scenes: bool,
    /// Scripts have asked for the mission that they have named.
    pub(crate) wants_mission: bool,
    /// How far the mouse has moved in this step, to the right and down.
    pub(crate) mouse: [f64; 2],
    /// What the screens are made of. Without it nothing on them can be touched.
    pub shelf: Option<Rc<dyn Shelf>>,
    /// What the player has done to them in this step.
    acts: Vec<Act>,
    /// Width and height of the window. Some screens keep their proportions in it.
    window: [f32; 2],
    /// It begins with the main menu, which comes back whenever nothing else goes on. Otherwise a new campaign
    /// begins at once.
    pub first_menu: bool,
    /// The campaign as it was before a custom battle.
    before: Option<Box<State>>,
    /// The player wants to leave the game.
    pub quits: bool,
}

/// The lines of the main menu: their names in `ui.csv`, what they say without it, and what they do. Those that do
/// nothing yet are grey.
const FIRST_MENU: [(&str, &str, First); 8] = [
    ("ui_start_tutorial", "Play Tutorial", First::Nothing),
    ("ui_start_a_new_game", "Start a New Game", First::Campaign),
    ("ui_restore_a_saved_game", "Load Game", First::Nothing),
    ("ui_multiplayer", "Multiplayer", First::Nothing),
    ("ui_custom_battle", "Custom Battle", First::Battle),
    ("ui_options", "Options", First::Nothing),
    ("ui_credits", "Credits", First::Credits),
    ("ui_exit_to_windows", "Exit", First::Quit),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum First {
    Campaign,
    Battle,
    Credits,
    Quit,
    Nothing,
}

/// The numbers of two presentations that the original opens by itself: `game_credits` and
/// `game_custom_battle_designer`.
const CREDITS: i64 = 0;
const CUSTOM_BATTLE: i64 = 2;

impl World {
    /// Plays with a module from here on. What its `module.ini` says about the engine counts more than what
    /// the engine begins with.
    pub fn enter(&mut self, module: Module) {
        self.parameters.take_back(|by| matches!(by, By::Module(_)));
        let settings = &module.machine.data().settings;
        let values: Vec<_> = (self.parameters.iter())
            .filter_map(|present| match present.parameter.origin {
                Origin::File("module.ini", key) => {
                    let value = settings.get(key)?.trim().parse::<f64>().ok()?;
                    Some((present.parameter.name.clone(), value))
                }
                _ => None,
            })
            .collect();
        for (parameter, value) in values {
            let set = self.parameters.set(By::Module(module.name.clone()), &parameter, value);
            debug_assert!(set.is_ok(), "{parameter} is in the list: {set:?}");
        }
        self.module = Some(module);
        self.rule();
    }

    /// Whether a screen is open that the player can touch, so that the pointer has to be free.
    pub fn wants_pointer(&self) -> bool {
        self.module.as_ref().is_some_and(|module| module.machine.screens.wants_pointer())
    }

    /// Hands the present rules to the scripts.
    pub(crate) fn rule(&mut self) {
        if let Some(module) = &mut self.module {
            module.machine.rules = Rules::of(&self.parameters);
            if let Some(mission) = &mut module.machine.mission {
                mission.follow(&self.parameters);
            }
        }
    }
}

impl Module {
    /// Reads the tables of a module. Its campaign begins with the first step.
    pub fn open(folder: &Path) -> Result<Self> {
        Self::open_translated(folder, Translation::default())
    }

    /// The same with its texts in another language.
    pub fn open_translated(folder: &Path, translation: Translation) -> Result<Self> {
        let machine = Machine::open_translated(folder, translation)
            .map_err(|problem| Error::Input(problem.to_string()))?;
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Self {
            name,
            machine: Box::new(machine),
            begun: false,
            shows_scenes: false,
            wants_mission: false,
            mouse: [0.0; 2],
            shelf: None,
            acts: vec![],
            window: [1000.0, 750.0],
            first_menu: false,
            before: None,
            quits: false,
        })
    }

    /// Takes in what the player has done in this step.
    pub(crate) fn hear(&mut self, events: &[Event]) {
        let keys = &mut self.machine.keys;
        self.mouse = [0.0; 2];
        let touches = self.machine.screens.wants_pointer();
        for event in events {
            if let ("window", Change::Move(size)) = (event.key.name(), event.change)
                && size.iter().all(|edge| *edge >= 1.0)
            {
                self.window = size.map(|edge| edge as f32);
            }
            if touches {
                self.acts.extend(act(event));
            }
            if let ("mouse", Change::Move([right, down])) = (event.key.name(), event.change) {
                self.mouse = [self.mouse[0] + right, self.mouse[1] + down];
            }
            let Some((_, number)) = KEYS.iter().find(|(name, _)| *name == event.key.name()) else {
                continue;
            };
            match event.change {
                Change::Down => {
                    keys.down.insert(*number);
                    keys.clicked.insert(*number);
                }
                Change::Up | Change::Lost => {
                    keys.down.remove(number);
                    keys.released.insert(*number);
                }
                Change::Move(_) => {}
            }
        }
    }

    /// Lets a step pass. The answer is what the module has to say to the player, line by line.
    pub(crate) fn step(&mut self, milliseconds: f64) -> Vec<String> {
        if !self.first_menu && !self.begun {
            self.begin();
        }
        self.touch();
        self.machine.step(milliseconds);
        self.settle();
        if self.first_menu {
            self.show_first();
        }
        self.told()
    }

    fn begin(&mut self) {
        self.begun = true;
        if let Some(before) = self.before.take() {
            self.machine.state = *before;
        }
        self.machine.begin();
    }

    /// Does what the player has done on the screens. Each time they lie where the act before has left them.
    fn touch(&mut self) {
        let acts = std::mem::take(&mut self.acts);
        let Some(shelf) = self.shelf.clone() else { return };
        for act in acts {
            let spots = draw(&self.machine.screens, &*shelf, self.window).spots;
            let line = self.machine.touch(&act, &spots);
            match line.and_then(|line| FIRST_MENU.get(line)).map(|line| line.2) {
                Some(First::Campaign) => self.begin(),
                Some(First::Battle) => {
                    // What it does to the campaign does not last.
                    self.before.get_or_insert_with(|| Box::new(self.machine.state.clone()));
                    if let Some(script) = self.machine.program().named("game_quick_start") {
                        self.machine.run(script, &[]);
                    }
                    self.open_presentation(CUSTOM_BATTLE);
                }
                Some(First::Credits) => self.open_presentation(CREDITS),
                Some(First::Quit) => self.quits = true,
                Some(First::Nothing) | None => {}
            }
        }
    }

    fn open_presentation(&mut self, number: i64) {
        // It is the only one that is asked for, so there is room.
        let asked = self.machine.screens.ask(number);
        debug_assert!(asked.is_ok(), "{asked:?}");
    }

    /// Shows the main menu if there is nothing else.
    fn show_first(&mut self) {
        let machine = &mut self.machine;
        let busy = self.begun
            || self.wants_mission
            || machine.mission.is_some()
            || machine.screens.has_presentations();
        let lines = FIRST_MENU.map(|(name, text, does)| {
            let text = machine.words.text(name).unwrap_or(text);
            (text, does != First::Nothing)
        });
        machine.screens.show_first((!busy).then_some(&lines[..]));
    }

    /// Does what scripts have asked for. Nothing lets the player choose a face yet, so the campaign goes on
    /// without that, and without scenes if nobody shows them.
    pub fn settle(&mut self) {
        self.machine.settle();
        if self.machine.take_mission() {
            match self.shows_scenes {
                true => self.wants_mission = true,
                false => self.machine.back(),
            }
        }
        if self.machine.state.campaign.shown.making == Making::Character {
            self.machine.character_is_made();
        }
    }

    /// What scripts have said to the player, and what is wrong with them, since the last time.
    pub fn told(&mut self) -> Vec<String> {
        let events = self.machine.take_events().into_iter();
        let said = events.filter_map(|event| match event {
            Told::Message { text, .. } => Some(text),
            _ => None,
        });
        let mut lines: Vec<_> = said.collect();
        lines.extend(self.machine.new_mistakes().iter().map(|mistake| mistake.said().to_string()));
        lines
    }
}

/// What an event means on a screen.
fn act(event: &Event) -> Option<Act> {
    let button = ["mouse_left", "mouse_right", "mouse_middle"];
    let button = button.iter().position(|name| *name == event.key.name()).map(|n| n as u8);
    match (event.key.name(), event.change, button) {
        (_, Change::Down, Some(button)) => Some(Act::Down(button)),
        (_, Change::Up | Change::Lost, Some(button)) => Some(Act::Up(button)),
        ("pointer", Change::Move(place), _) => Some(Act::Move(place.map(|v| v as f32))),
        ("wheel", Change::Move([_, up]), _) => Some(Act::Wheel(up as f32)),
        ("letter", Change::Move([number, _]), _) => match char::from_u32(number as u32)? {
            '\u{8}' => Some(Act::Erase),
            letter if letter.is_control() => None,
            letter => Some(Act::Write(letter.to_string())),
        },
        _ => None,
    }
}
