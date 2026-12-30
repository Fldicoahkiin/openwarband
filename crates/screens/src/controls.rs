//! What controls are put together from: meshes of the game, texts, and where they lie.
//!
//! No file of the game says so. The numbers were read from a picture of the running original that has one of each.

use crate::{Color, Flags, Kind, Part, Place, spots::Zone};

/// The meshes that controls need, by their names in the files.
pub const MESHES: &[&str] = &[
    "main_menu_nord",
    "load_window",
    "conversation_window",
    "dlg_button",
    "dlg_button_down",
    "medium_button",
    "medium_button_down",
    "mp_inventory_button",
    "slider_hor",
    "handle_hor",
    "progressbar",
    "progressbar_handle",
    "text_box_border_l",
    "text_box_border_m",
    "text_box_border_r",
    "text_box_cursor",
    "small_arrow_up",
    "small_arrow_up_hl",
    "small_arrow_up_clicked",
    "small_arrow_down",
    "small_arrow_down_hl",
    "small_arrow_down_clicked",
    "button_drop",
    "button_drop_hl",
    "button_drop_clicked",
    "button_drop_child",
    "button_drop_child_hl",
    "button_drop_child_clicked",
    "cb_ui_title_panel",
    "cb_ui_comp_arrow_l_d",
    "cb_ui_comp_arrow_l_hl",
    "cb_ui_comp_arrow_l_p",
    "cb_ui_comp_arrow_r_d",
    "cb_ui_comp_arrow_r_hl",
    "cb_ui_comp_arrow_r_p",
    "party_button",
    "scrollbar_new_dark",
    "scrollbar_new_mid",
    "scrollbar_new_light",
    "slidebar_new_dark",
    "slidebar_new_mid",
    "slidebar_new_light",
];

/// Letters on a button while the pointer is over it.
const GREEN: Color = [0.02, 0.47, 0.02, 1.0];
const BLACK: Color = [0.0, 0.0, 0.0, 1.0];
const WHITE: Color = [1.0; 4];
/// How far the handle of a slider goes to either side of its place.
const TRACK: f32 = 116.0;
/// The room of a text box, and its height.
const BOX: Place = [200.0, 26.0];
const NUMBER: f32 = 50.0;
/// From one line of a list to the next.
pub(crate) const LINE: f32 = 29.15;
const CENTERED: Flags = Flags::CENTER;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mesh<'n> {
    /// By its number in the module, and by its name in the files.
    Number(i64),
    Named(&'n str),
}

/// A mesh of a control. Its place counts from that of the control, and both are stretched with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bit {
    pub mesh: Mesh<'static>,
    pub at: Place,
    pub scale: Place,
    /// What touching it does.
    pub zone: Option<Zone>,
    /// False to have nothing drawn, and still be there.
    pub seen: bool,
    /// It was made upright, and lies on its left side.
    pub lies: bool,
}

/// The black trough of a bar, or the handle in it: two ends, and a middle that is as long as it takes. Meshes
/// have them upright.
pub(crate) fn bar(trough: bool, [x, y]: Place, [wide, long]: Place, lies: bool) -> [Bit; 3] {
    let (names, own, natural) = match trough {
        true => (["slidebar_new_dark", "slidebar_new_mid", "slidebar_new_light"], 121.5, 25.0),
        false => (["scrollbar_new_dark", "scrollbar_new_mid", "scrollbar_new_light"], 50.0, 15.0),
    };
    let scale = wide / own;
    let end = (0.12 * wide).min(long / 2.0);
    let middle = (long - 2.0 * end) / 1000.0;
    let mut from = 0.0;
    let ends = end / natural;
    [(names[0], ends, end), (names[1], middle, long - 2.0 * end), (names[2], ends, end)].map(
        |(name, along, length)| {
            let at = if lies { [x + from, y + wide] } else { [x, y + from] };
            from += length;
            let scale = if lies { [along, scale] } else { [scale, along] };
            Bit { mesh: Mesh::Named(name), at, scale, zone: None, seen: true, lies }
        },
    )
}

/// A text of a control.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub flags: Flags,
    pub at: Place,
    pub scale: f32,
    pub color: Color,
    /// It is made smaller until it is no wider than this, around the same middle.
    pub most: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub bits: Vec<Bit>,
    pub lines: Vec<Line>,
}

/// What the player is doing with a control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Touch {
    /// What the pointer is over.
    pub over: Option<Zone>,
    /// What was pressed and is still held.
    pub held: Option<Zone>,
    /// Its list is open.
    pub open: bool,
    /// Keys write into it.
    pub typing: bool,
}

/// How far a value is from the least to the most.
fn share(part: &Part) -> f32 {
    let room = part.most - part.least;
    if room > 0.0 { ((part.value - part.least) / room).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

/// The value at a place that is so far right of a slider, in units of its size.
pub(crate) fn slid(part: &Part, right: f32) -> f64 {
    let share = f64::from((right + TRACK) / (2.0 * TRACK)).clamp(0.0, 1.0);
    (part.least + (part.most - part.least) * share).round()
}

/// What a list shows as chosen.
fn chosen(part: &Part) -> &str {
    let number = if part.value >= 0.0 { part.value as usize } else { usize::MAX };
    part.items.get(number).map_or("", String::as_str)
}

impl Look {
    fn bit(&mut self, name: &'static str, at: Place, scale: Place, zone: Option<Zone>) {
        let mesh = Mesh::Named(name);
        self.bits.push(Bit { mesh, at, scale, zone, seen: true, lies: false });
    }

    fn line(&mut self, text: &str, flags: Flags, at: Place, scale: f32, color: Color) {
        let most = f32::INFINITY;
        self.lines.push(Line { text: text.to_owned(), flags, at, scale, color, most });
    }

    /// A black box for something to be typed into.
    fn typed(&mut self, part: &Part, wide: f32) {
        let zone = Some(Zone::Typing);
        let (end, high) = (0.25, BOX[1] / 100.0);
        let edge = 25.0 * end;
        self.bit("text_box_border_l", [0.0; 2], [end, high], zone);
        let middle = (wide - 2.0 * edge) / 200.0;
        self.bit("text_box_border_m", [edge, 0.0], [middle, high], zone);
        self.bit("text_box_border_r", [wide - edge, 0.0], [end, high], zone);
        let text = match part.kind {
            Kind::NumberBox => format!("{}", part.value),
            _ => part.text.clone(),
        };
        self.line(&text, Flags::LEFT, [-2.0, 2.6], 1.0, WHITE);
    }
}

/// What a control looks like. Texts and meshes that are parts by themselves are none.
pub(crate) fn look(part: &Part, touch: Touch) -> Look {
    let mut look = Look::default();
    // One of three meshes, by what the player does with this zone.
    let of = |zone: Zone, [calm, over, held]: [&'static str; 3]| match touch {
        _ if touch.held == Some(zone) && touch.over == Some(zone) => held,
        _ if touch.over == Some(zone) => over,
        _ => calm,
    };
    let whole = Some(Zone::Whole);
    match part.kind {
        Kind::GameButton => {
            let mesh = of(Zone::Whole, ["medium_button", "medium_button", "medium_button_down"]);
            look.bit(mesh, [-74.0, -1.0], [0.56; 2], whole);
            let color = letters(part, touch);
            look.line(&part.text, CENTERED, [0.0, 4.1], 1.3, color);
            look.lines[0].most = 101.0;
        }
        Kind::Answer => {
            let mesh = of(Zone::Whole, ["dlg_button", "dlg_button", "dlg_button_down"]);
            look.bit(mesh, [0.0; 2], [1.0; 2], whole);
            look.line(&part.text, CENTERED, [467.6, 4.0], 1.3, letters(part, touch));
        }
        Kind::InGameButton => {
            look.bit("mp_inventory_button", [-106.15, 0.0], [1.0; 2], whole);
            let color = letters(part, touch);
            look.line(&part.text, CENTERED, [0.0, 4.2], 1.3, color);
        }
        Kind::ImageButton { up, down } => {
            let stays = part.stays_down && part.value != 0.0;
            let held = touch.held == whole && touch.over == whole;
            let mesh = Mesh::Number(if stays || held { down } else { up });
            look.bits.push(Bit {
                mesh,
                at: [0.0; 2],
                scale: [1.0; 2],
                zone: whole,
                seen: true,
                lies: false,
            });
        }
        Kind::CheckBox { off, on } => {
            let mesh = Mesh::Number(if part.value != 0.0 { on } else { off });
            look.bits.push(Bit {
                mesh,
                at: [0.0; 2],
                scale: [1.0; 2],
                zone: whole,
                seen: true,
                lies: false,
            });
        }
        Kind::Slider | Kind::Progress => {
            let handle = TRACK * (2.0 * share(part) - 1.0);
            let zone = (part.kind == Kind::Slider).then_some(Zone::Track);
            if part.kind == Kind::Slider {
                look.bit("slider_hor", [-122.2, 0.5], [0.985; 2], zone);
            } else {
                look.bits.extend(bar(true, [-128.0, 1.5], [24.5, 256.0], true));
                let filled = handle - 11.0 + 124.6;
                if filled > 0.0 {
                    let scale = filled / 650.0;
                    let at = [-124.6 + 6.3 * scale, 5.6];
                    look.bit("progressbar_handle", at, [scale, 0.67], zone);
                }
            }
            look.bit("handle_hor", [handle - 1.1, 1.2], [1.0; 2], zone);
        }
        Kind::NumberBox => {
            look.typed(part, NUMBER);
            for (zone, up, names) in [
                (
                    Zone::More,
                    13.8,
                    ["small_arrow_up", "small_arrow_up_hl", "small_arrow_up_clicked"],
                ),
                (
                    Zone::Less,
                    0.0,
                    ["small_arrow_down", "small_arrow_down_hl", "small_arrow_down_clicked"],
                ),
            ] {
                look.bit(of(zone, names), [NUMBER + 2.0, up], [0.133; 2], Some(zone));
            }
        }
        Kind::SimpleTextBox => look.typed(part, BOX[0]),
        Kind::TextBox => {
            look.bit("party_button", [-143.5, 0.0], [0.5; 2], Some(Zone::Typing));
            look.line(&part.text, CENTERED, [0.0, 2.6], 1.0, BLACK);
        }
        Kind::Combo => {
            let names = ["button_drop", "button_drop_hl", "button_drop_clicked"];
            look.bit(of(Zone::Whole, names), [-108.5, 0.0], [1.0, 0.5], whole);
            look.line(chosen(part), CENTERED, [0.0, 6.6], 1.0, BLACK);
            if touch.open {
                look.items(part, touch, |n| [-108.5, -LINE * (n + 1) as f32], true);
            }
        }
        Kind::ListBox => look.items(part, touch, |n| [0.0, LINE * n as f32], false),
        Kind::ComboLabel => {
            look.bit("cb_ui_title_panel", [-120.0, 0.0], [0.4; 2], None);
            for (zone, at, names) in [
                (
                    Zone::Less,
                    -164.0,
                    ["cb_ui_comp_arrow_l_d", "cb_ui_comp_arrow_l_hl", "cb_ui_comp_arrow_l_p"],
                ),
                (
                    Zone::More,
                    120.0,
                    ["cb_ui_comp_arrow_r_d", "cb_ui_comp_arrow_r_hl", "cb_ui_comp_arrow_r_p"],
                ),
            ] {
                look.bit(of(zone, names), [at, 0.0], [0.4; 2], Some(zone));
            }
            look.line(chosen(part), CENTERED, [0.0, 7.5], 1.0, BLACK);
        }
        _ => {}
    }
    look
}

/// The colour of the letters of a text or of a button.
pub(crate) fn letters(part: &Part, touch: Touch) -> Color {
    if touch.over.is_some() && part.enabled {
        part.hover.unwrap_or(GREEN)
    } else {
        part.color.unwrap_or(BLACK)
    }
}

impl Look {
    /// The lines of a list. `seen` says whether those that the pointer is not over have a mesh.
    fn items(&mut self, part: &Part, touch: Touch, at: impl Fn(usize) -> Place, seen: bool) {
        for (n, item) in part.items.iter().enumerate() {
            let zone = Zone::Item(n as u32);
            let over = touch.over == Some(zone);
            let name = if over { "button_drop_child_hl" } else { "button_drop_child" };
            let [x, y] = at(n);
            let mesh = Mesh::Named(name);
            let seen = seen || over;
            let (at, scale) = ([x, y], [1.0, 0.5]);
            self.bits.push(Bit { mesh, at, scale, zone: Some(zone), seen, lies: false });
            self.line(item, CENTERED, [x + 107.5, y + 3.7], 0.9, BLACK);
        }
    }
}
