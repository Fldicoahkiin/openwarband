//! Operations that make screens and change them. The original calls a screen a presentation, and a part of one
//! an overlay.
//!
//! Scripts count positions on a screen in parts of its width, and `openwarband-screens` in thousandths.

use crate::{
    Position,
    machine::{Does, Given, Machine},
    menus::Tableau,
    triggers::Place as Trigger,
};
use openwarband_screens::{
    Act, Aim, Data, Datum, Flags, Happened, Kind, Part, Place, Press, Screen, Speech, Spot, What,
};
use openwarband_words::say;
use std::collections::BTreeMap;

/// Kinds of events of presentations, by the numbers of `header_triggers.py`.
const STATE_CHANGE: i64 = -62;
const ENTER_LEAVE: i64 = -63;
const PRESS: i64 = -64;

const UNITS: f32 = 1000.0;

/// Red, green and blue of a number such as 0xFF8000.
fn color(number: i64) -> [f32; 3] {
    [16, 8, 0].map(|shift| (number >> shift & 0xff) as f32 / 255.0)
}

/// The variables of a module for the files of screens: numbers, and texts where they are none.
pub(crate) fn variables(written: &BTreeMap<String, String>) -> Data {
    let datum = |text: &str| {
        // Some lines have a remark behind them.
        let text = text.split('#').next().unwrap_or_default().trim();
        let number = match text.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16).ok().map(f64::from),
            None => text.parse().ok().filter(|number: &f64| number.is_finite()),
        };
        number.map_or_else(|| Datum::Text(text.to_owned()), Datum::Number)
    };
    written.iter().map(|(name, text)| (name.clone(), datum(text))).collect()
}

fn alpha(number: i64) -> f32 {
    (number & 0xff) as f32 / 255.0
}

/// What a screen of the engine is given, by names.
fn data<const N: usize>(all: [(&str, Option<Datum>); N]) -> Data {
    let given = all.into_iter().filter_map(|(name, datum)| Some((name.to_owned(), datum?)));
    given.collect()
}

/// Lines of a box that have nothing but a text.
fn lines<'t>(texts: impl Iterator<Item = &'t String>) -> Datum {
    let line = |text: &String| data([("text", Some(Datum::Text(text.clone())))]);
    Datum::Lines(texts.map(line).collect())
}

/// Presses on screens of the engine that a machine takes by itself.
const OWN_PRESSES: [&str; 3] = ["choose", "answer", "go_on"];

impl Machine {
    fn plane(&self, given: Given, at: usize) -> Place {
        let [x, y, _] = self.position(given, at).place;
        [x, y]
    }

    fn units(&self, given: Given, at: usize) -> Place {
        self.plane(given, at).map(|length| length * UNITS)
    }

    /// What a presentation does to one of its parts. Without a screen, or a part of this number, nothing
    /// happens.
    fn part(&mut self, given: Given, change: impl FnOnce(&mut Part)) -> bool {
        let number = self.get(given, 0);
        if let Some(part) = self.screens.active().and_then(|screen| screen.part_mut(number)) {
            change(part);
        }
        true
    }

    /// The part of the present screen that a value names. If there is none, that is written down.
    fn known_part(&mut self, given: Given, at: usize) -> Option<&mut Part> {
        let number = self.get(given, at);
        if !self.screens.active().is_some_and(|screen| screen.has(number)) {
            self.wrong(say!(
                "there is no overlay {number} on this presentation",
                "这个 presentation 上没有编号是 {number} 的 overlay"
            ));
        }
        self.screens.active()?.part_mut(number)
    }

    /// Whether there is a presentation with the number that a value gives. Otherwise that is written down.
    fn knows_presentation(&mut self, given: Given) -> bool {
        let number = self.get(given, 0);
        let is_there = usize::try_from(number).is_ok_and(|at| at < self.data().presentations.len());
        if !is_there {
            self.wrong(say!(
                "there is no presentation {number}",
                "没有编号是 {number} 的 presentation"
            ));
        }
        is_there
    }

    /// Something of a screen that can grow too large.
    fn grows(
        &mut self,
        grow: impl FnOnce(&mut Screen) -> Result<(), openwarband_words::Words>,
    ) -> bool {
        match self.screens.active().map(grow) {
            Some(Err(why)) => self.stop_for(why),
            _ => true,
        }
    }

    fn create(&mut self, given: Given, kind: Kind, text: &str) -> bool {
        match self.screens.active().map(|screen| screen.create(kind, text)) {
            Some(Ok(number)) => self.put(given, 0, number),
            Some(Err(why)) => return self.stop_for(why),
            None => self.put(given, 0, -1),
        }
        true
    }

    fn create_with_text(&mut self, given: Given, kind: fn(Flags) -> Kind) -> bool {
        let text = self.text(given, 1);
        // The compiler of modules leaves out what is not there.
        let flags = if given.count > 2 { self.get(given, 2) as u32 } else { 0 };
        self.create(given, kind(Flags(flags)), &text)
    }

    /// A part with a least and a most value.
    fn create_between(&mut self, given: Given, kind: Kind) -> bool {
        let made = self.create(given, kind, "");
        let ends = [1, 2].map(|at| if given.count > at { self.get(given, at) as f64 } else { 0.0 });
        let last = self.screens.active().and_then(|screen| {
            let last = screen.parts().len() as i64 - 1;
            screen.part_mut(last)
        });
        if let Some(part) = last.filter(|_| made) {
            part.set_limits(ends[0], ends[1]);
            part.value = part.least;
        }
        made
    }

    fn create_tableau(&mut self, given: Given, kind: fn([i64; 3]) -> Kind) -> bool {
        let kind = kind([1, 2, 3].map(|at| self.get(given, at)));
        self.create(given, kind, "")
    }

    /// Shows the present menu and talk as screens under those of the module. A mission hides the menu.
    pub fn show(&mut self) {
        let shown = &self.state.campaign.shown;
        let alone = self.mission.is_none() && shown.talk.is_none();
        let menu = shown.menu.as_ref().filter(|_| alone).map(|menu| {
            let background = menu.background.map(|mesh| Datum::Number(mesh as f64));
            let picture = menu.picture.clone().map(Datum::Text);
            let choices = menu.choices.iter().map(|choice| &choice.text);
            let tableau = |number: fn(&Tableau) -> f64| {
                menu.tableau.as_ref().map(|tableau| Datum::Number(number(tableau)))
            };
            data([
                ("tableau", tableau(|tableau| tableau.material as f64)),
                ("value", tableau(|tableau| tableau.value as f64)),
                // The width of the screen is 1 there.
                ("x", tableau(|tableau| f64::from(tableau.place.place[0]) * 1000.0)),
                ("y", tableau(|tableau| f64::from(tableau.place.place[1]) * 1000.0)),
                ("size", tableau(|tableau| f64::from(tableau.place.place[2]))),
                ("said", Some(Datum::Text(menu.text.clone()))),
                ("colour", menu.color.map(|color| Datum::Number(color.into()))),
                ("background", background.or(picture)),
                ("choices", Some(lines(choices))),
            ])
        });
        let talk = shown.talk.as_ref().map(|talk| {
            let troop = usize::try_from(talk.speaker.troop).ok();
            let troop = troop.and_then(|troop| self.state.campaign.troops.get(troop));
            data([
                ("face", troop.map(|_| Datum::Number(talk.speaker.troop as f64))),
                ("speaker", troop.map(|troop| Datum::Text(format!("{}:", troop.name)))),
                ("said", Some(Datum::Text(talk.text.clone()))),
                ("answers", Some(lines(talk.answers.iter().map(|answer| &answer.text)))),
                ("hint", (!talk.answers.is_empty()).then(|| Datum::Text(String::new()))),
            ])
        });
        self.show_screen("menu", menu.as_ref());
        self.show_screen("talk", talk.as_ref());
        self.paint_screens();
    }

    /// Shows a screen of the engine with this in it, or takes it away.
    pub fn show_screen(&mut self, name: &str, data: Option<&Data>) {
        let Self { screens, pages, words, takes, .. } = self;
        let speech = Speech {
            words: &|name| words.text(name).map(str::to_owned),
            language: &words.language,
            taken: &|press| OWN_PRESSES.contains(&press) || takes.contains(press),
        };
        screens.show(pages, name, data.map(|data| (data, &speech)));
    }

    /// Does what the player does on the open screens. What concerns a presentation is told to its triggers, and
    /// what is chosen in a menu or a talk is done. `spots` says where everything is, see
    /// [`openwarband_screens::draw`]. The answer is another press on a screen of the engine, for whoever has put
    /// its name into [`Self::takes`].
    pub fn touch(&mut self, act: &Act, spots: &[Spot]) -> Option<Press> {
        let happened = self.screens.act(act, spots);
        self.hear_of(happened)
    }

    /// Does what comes of something that has happened on the screens. The answer is a press that is for others.
    pub fn hear_of(&mut self, all: Vec<Happened>) -> Option<Press> {
        let mut other = None;
        for happened in all {
            if happened.presentation >= 0 {
                self.trigger(happened);
                continue;
            }
            let Some(press) = self.screens.pressed(&happened) else { continue };
            match (press.name.as_str(), press.line) {
                ("choose", Some(line)) => _ = self.choose(line),
                ("answer", Some(line)) => _ = self.answer(line),
                ("go_on", _) => _ = self.proceed(),
                _ => other = Some(press),
            }
            // What comes after belongs to a screen that is gone.
            break;
        }
        self.show();
        other
    }

    /// Runs the triggers of a presentation for something that has happened to one of its parts.
    fn trigger(&mut self, Happened { presentation, part, what }: Happened) {
        // A trigger may have closed the screen meanwhile.
        if !self.screens.activate(presentation) {
            return;
        }
        let (kind, value) = match what {
            What::Change(value) => (STATE_CHANGE, value as i64),
            What::Enter => (ENTER_LEAVE, 0),
            What::Leave => (ENTER_LEAVE, 1),
            What::Press(button) => (PRESS, i64::from(button)),
        };
        if kind == STATE_CHANGE {
            // What was typed is in the first string.
            let typed = self.screens.active().and_then(|screen| screen.part(part));
            let typed = typed.filter(|part| part.kind.is_typed()).map(|part| part.text.clone());
            if let (Some(typed), Some(place)) = (typed, self.state.strings.first_mut()) {
                *place = typed;
            }
        }
        self.event(Trigger::Presentation(presentation as u32), kind, &[part, value]);
    }

    fn change(&mut self, given: Given, to: Aim) -> bool {
        let (number, lasts) = (self.get(given, 0), self.get(given, 1) as f64);
        if let Some(screen) = self.screens.active() {
            screen.change(number, to, lasts);
        }
        true
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // It runs beside the menu in whose options a script asks for it.
    ("start_background_presentation", |m, v| {
        if m.state.campaign.shown.menu.is_some() && m.mission.is_none() {
            m.state.campaign.shown.beside_menu = Some(m.get(v, 0));
        }
        ask(m, v)
    }),
    // WSE2 has added it. The screen lies over the window of a conversation.
    ("start_conversation_presentation", |m, v| {
        let is_known = m.knows_presentation(v);
        !is_known || m.state.campaign.shown.talk.is_none() || ask(m, v)
    }),
    ("presentation_set_duration", |m, v| {
        let hundredths = m.get(v, 0) as f64;
        let other = (v.count > 1).then(|| m.get(v, 1));
        let screen = match other {
            Some(presentation) => m.screens.of(presentation),
            None => m.screens.active(),
        };
        if let Some(screen) = screen {
            screen.close_in(hundredths * 10.0);
        }
        true
    }),
    ("is_presentation_active", |m, v| m.screens.is_open(m.get(v, 0))),
    ("presentation_activate", |m, v| {
        let presentation = m.get(v, 0);
        !m.knows_presentation(v) || m.screens.activate(presentation)
    }),
    ("create_text_overlay", |m, v| m.create_with_text(v, Kind::Text)),
    ("create_button_overlay", |m, v| m.create_with_text(v, Kind::Button)),
    ("create_game_button_overlay", |m, v| m.create_with_text(v, |_| Kind::GameButton)),
    ("create_in_game_button_overlay", |m, v| m.create_with_text(v, |_| Kind::InGameButton)),
    ("create_mesh_overlay", |m, v| m.create(v, Kind::Mesh(m.get(v, 1)), "")),
    ("create_mesh_overlay_with_item_id", |m, v| m.create(v, Kind::Item(m.get(v, 1)), "")),
    ("create_mesh_overlay_with_tableau_material", |m, v| {
        m.create_tableau(v, |[mesh, tableau, value]| Kind::Tableau { mesh, tableau, value })
    }),
    ("create_image_button_overlay", |m, v| {
        m.create(v, Kind::ImageButton { up: m.get(v, 1), down: m.get(v, 2) }, "")
    }),
    ("create_image_button_overlay_with_tableau_material", |m, v| {
        m.create_tableau(v, |[mesh, tableau, value]| Kind::TableauButton { mesh, tableau, value })
    }),
    ("create_check_box_overlay", |m, v| {
        m.create(v, Kind::CheckBox { off: m.get(v, 1), on: m.get(v, 2) }, "")
    }),
    ("create_slider_overlay", |m, v| m.create_between(v, Kind::Slider)),
    ("create_progress_overlay", |m, v| m.create_between(v, Kind::Progress)),
    ("create_number_box_overlay", |m, v| m.create_between(v, Kind::NumberBox)),
    ("create_combo_button_overlay", |m, v| m.create(v, Kind::Combo, "")),
    ("create_combo_label_overlay", |m, v| m.create(v, Kind::ComboLabel, "")),
    ("create_listbox_overlay", |m, v| m.create(v, Kind::ListBox, "")),
    ("create_text_box_overlay", |m, v| m.create(v, Kind::TextBox, "")),
    ("create_simple_text_box_overlay", |m, v| m.create(v, Kind::SimpleTextBox, "")),
    ("overlay_set_text", |m, v| {
        let (number, text) = (m.get(v, 0), m.text(v, 1));
        m.grows(|screen| screen.set_text(number, &text))
    }),
    ("overlay_add_item", |m, v| {
        let (number, text) = (m.get(v, 0), m.text(v, 1));
        m.grows(|screen| screen.add_item(number, &text))
    }),
    ("overlay_item_set_text", |m, v| {
        let (number, item, text) = (m.get(v, 0), m.get(v, 1), m.known_text(v, 2));
        let is_there = m.known_part(v, 0).is_some();
        let Some(text) = text.filter(|_| is_there) else { return true };
        m.grows(|screen| screen.set_item(number, item, &text))
    }),
    ("overlay_set_tooltip", |m, v| {
        let (number, text) = (m.get(v, 0), m.text(v, 1));
        m.grows(|screen| screen.set_tooltip(number, &text))
    }),
    ("overlay_set_color", |m, v| {
        let color = color(m.get(v, 1));
        m.part(v, |part| part.set(Aim::Color(color)))
    }),
    ("overlay_set_alpha", |m, v| {
        let alpha = alpha(m.get(v, 1));
        m.part(v, |part| part.set(Aim::Alpha(alpha)))
    }),
    ("overlay_set_hilight_color", |m, v| {
        let color = color(m.get(v, 1));
        m.part(v, |part| part.set(Aim::HoverColor(color)))
    }),
    ("overlay_set_hilight_alpha", |m, v| {
        let alpha = alpha(m.get(v, 1));
        m.part(v, |part| part.set(Aim::HoverAlpha(alpha)))
    }),
    ("overlay_set_size", |m, v| {
        let scale = m.plane(v, 1);
        m.part(v, |part| part.set(Aim::Scale(scale)))
    }),
    ("overlay_set_position", |m, v| {
        let at = m.units(v, 1);
        m.part(v, |part| part.set(Aim::At(at)))
    }),
    ("overlay_get_position", |m, v| {
        let number = m.get(v, 1);
        let part = m.screens.active().and_then(|screen| screen.part(number));
        let [x, y] = part.map_or([0.0; 2], |part| part.at.map(|length| length / UNITS));
        m.put_position(v, 0, Position { place: [x, y, 0.0], ..Position::default() })
    }),
    ("overlay_set_val", |m, v| {
        let value = m.get(v, 1) as f64;
        m.part(v, |part| part.value = value)
    }),
    ("overlay_get_val", |m, v| {
        let value = m.known_part(v, 1).map(|part| part.number().unwrap_or(-1));
        value.into_iter().for_each(|value| m.put(v, 0, value));
        true
    }),
    ("overlay_set_boundaries", |m, v| {
        // Unlike the values themselves, they are fixed-point numbers.
        let ends = [1, 2].map(|at| m.real(v, at));
        m.part(v, |part| part.set_limits(ends[0], ends[1]))
    }),
    ("overlay_set_area_size", |m, v| {
        let size = m.units(v, 1);
        m.part(v, |part| part.size = Some(size))
    }),
    ("overlay_set_mesh_rotation", |m, v| {
        let axes = m.position(v, 1).axes;
        m.part(v, |part| part.turn = Some(axes))
    }),
    ("overlay_set_additional_render_height", |m, v| {
        let lift = m.get(v, 1) as f32;
        m.part(v, |part| part.lift = lift)
    }),
    ("overlay_set_material", |m, v| {
        let (number, name) = (m.get(v, 0), m.text(v, 1));
        m.grows(|screen| screen.set_material(number, &name))
    }),
    ("overlay_set_display", |m, v| {
        let shown = m.get(v, 1) != 0;
        m.part(v, |part| part.shown = shown)
    }),
    ("overlay_enable", |m, v| {
        let enabled = m.get(v, 1) != 0;
        m.known_part(v, 0).into_iter().for_each(|part| part.enabled = enabled);
        true
    }),
    ("overlay_button_set_type", |m, v| {
        let [stays, up] = [1, 2].map(|at| m.get(v, at) != 0);
        if let Some(part) = m.known_part(v, 0).filter(|part| part.is_button()) {
            (part.stays_down, part.comes_up) = (stays, up);
        }
        true
    }),
    ("overlay_get_scroll_pos", |m, v| {
        let (across, units) = (m.get(v, 2) != 0, m.state.multiplier as f64);
        let Some(part) = m.known_part(v, 1) else { return true };
        // Nothing has a bar for going across.
        let far = part.size.filter(|_| !across).map(|_| f64::from(part.scrolled[1] / UNITS));
        m.put(v, 0, far.map_or(-1, |far| (far * units + 1e-4) as i64));
        true
    }),
    ("overlay_set_scroll_pos", |m, v| {
        let (far, across) = (m.real(v, 1) as f32 * UNITS, m.get(v, 2) != 0);
        // How far it goes at most is known when it is drawn.
        if let Some(part) = m.known_part(v, 0).filter(|part| part.size.is_some() && !across) {
            part.scrolled[1] = far.max(0.0);
        }
        true
    }),
    ("overlay_animate_to_color", |m, v| m.change(v, Aim::Color(color(m.get(v, 2))))),
    ("overlay_animate_to_alpha", |m, v| m.change(v, Aim::Alpha(alpha(m.get(v, 2))))),
    ("overlay_animate_to_highlight_color", |m, v| m.change(v, Aim::HoverColor(color(m.get(v, 2))))),
    ("overlay_animate_to_highlight_alpha", |m, v| m.change(v, Aim::HoverAlpha(alpha(m.get(v, 2))))),
    ("overlay_animate_to_size", |m, v| m.change(v, Aim::Scale(m.plane(v, 2)))),
    ("overlay_animate_to_position", |m, v| m.change(v, Aim::At(m.units(v, 2)))),
    ("set_container_overlay", |m, v| {
        let container = m.get(v, 0);
        if let Some(screen) = m.screens.active() {
            screen.fill(container);
        }
        true
    }),
    ("overlay_set_container_overlay", |m, v| {
        let (number, container) = (m.get(v, 0), m.get(v, 1));
        let Some(screen) = m.screens.active() else { return true };
        let scrolls = |part: &Part| matches!(part.kind, Kind::Text(flags) if flags.scrolls());
        if container == -1 || screen.part(container).is_some_and(scrolls) {
            screen.put_into(number, container);
        } else {
            m.wrong(say!(
                "overlay {container} is no text that scrolls, so nothing can lie in it",
                "overlay {container} 不是可滚动的文字，不能放进别的部件"
            ));
        }
        true
    }),
    ("overlay_obtain_focus", |m, v| {
        let number = m.get(v, 0);
        let presentation = m.screens.active().map(|screen| screen.presentation);
        m.screens.focus = presentation.map(|presentation| [presentation, number]);
        true
    }),
    ("str_store_overlay_text", |m, v| {
        let Some(text) = m.known_part(v, 1).map(|part| part.text.clone()) else { return true };
        m.spend(text.len());
        m.put_text(v, 0, text);
        true
    }),
    ("set_tooltip_text", |m, v| {
        m.screens.tooltip = m.short_text(v, 0);
        true
    }),
    ("show_object_details_overlay", |m, v| {
        m.screens.names_things = m.get(v, 0) != 0;
        true
    }),
    ("mouse_get_position", |m, v| {
        let [x, y] = m.screens.pointer.map(|length| length / UNITS);
        m.put_position(v, 0, Position { place: [x, y, 0.0], ..Position::default() })
    }),
];

fn ask(machine: &mut Machine, given: Given) -> bool {
    let presentation = machine.get(given, 0);
    match machine.screens.ask(presentation) {
        Ok(()) => true,
        Err(why) => machine.stop_for(why),
    }
}
