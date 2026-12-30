//! Operations that make screens and change them. The original calls a screen a presentation, and a part of one
//! an overlay.
//!
//! Scripts count positions on a screen in parts of its width, and `openwarband-screens` in thousandths.

use crate::{
    Position,
    machine::{Does, Given, Machine},
};
use openwarband_screens::{Aim, Flags, Kind, Part, Place, Screen};

const UNITS: f32 = 1000.0;

/// Red, green and blue of a number such as 0xFF8000.
fn color(number: i64) -> [f32; 3] {
    [16, 8, 0].map(|shift| (number >> shift & 0xff) as f32 / 255.0)
}

fn alpha(number: i64) -> f32 {
    (number & 0xff) as f32 / 255.0
}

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
            [part.least, part.most] = ends;
            part.value = part.least;
        }
        made
    }

    fn create_tableau(&mut self, given: Given, kind: fn([i64; 3]) -> Kind) -> bool {
        let kind = kind([1, 2, 3].map(|at| self.get(given, at)));
        self.create(given, kind, "")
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
    ("start_presentation", |m, v| ask(m, v)),
    ("start_background_presentation", |m, v| ask(m, v)),
    // WSE2 has added it. The screen lies over the window of a conversation.
    ("start_conversation_presentation", |m, v| ask(m, v)),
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
        m.screens.activate(presentation)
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
        let (number, item, text) = (m.get(v, 0), m.get(v, 1), m.text(v, 2));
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
        let number = m.get(v, 1);
        let part = m.screens.active().and_then(|screen| screen.part(number));
        let value = part.map_or(0, |part| part.value as i64);
        m.put(v, 0, value);
        true
    }),
    ("overlay_set_boundaries", |m, v| {
        let ends = [1, 2].map(|at| m.get(v, at) as f64);
        m.part(v, |part| [part.least, part.most] = ends)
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
        m.part(v, |part| part.enabled = enabled)
    }),
    ("overlay_button_set_type", |m, v| {
        let [stays, up] = [1, 2].map(|at| m.get(v, at) != 0);
        m.part(v, |part| (part.stays_down, part.comes_up) = (stays, up))
    }),
    ("overlay_get_scroll_pos", |m, v| {
        let (number, across) = (m.get(v, 1), v.count > 2 && m.get(v, 2) != 0);
        let part = m.screens.active().and_then(|screen| screen.part(number));
        let [x, y] = part.map_or([0.0; 2], |part| part.scrolled);
        m.put_real(v, 0, f64::from(if across { x } else { y } / UNITS))
    }),
    ("overlay_set_scroll_pos", |m, v| {
        let far = m.real(v, 1) as f32 * UNITS;
        let across = v.count > 2 && m.get(v, 2) != 0;
        m.part(v, |part| part.scrolled[usize::from(!across)] = far)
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
        if let Some(screen) = m.screens.active() {
            screen.put_into(number, container);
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
        let number = m.get(v, 1);
        let part = m.screens.active().and_then(|screen| screen.part(number));
        let text = part.map_or(String::new(), |part| part.text.clone());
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
