//! Changes a scene in the window, with the mouse and the keyboard. Whatever somebody does becomes the same
//! commands that agents and scripts use, and goes into the same draft.

use crate::{editing::Editing, font, window::What};
use glam::{Mat3, Vec2, Vec3};
use openwarband_edit::{
    Angles, Command, Height, ObjectId, Spot, Turn, What as Thing,
    check::{Found, Mark, Query},
};
use openwarband_render::{StrokeCorner, StrokeKind};
use openwarband_stage::{Sprites, scene::View};
use openwarband_words::{Words, say};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

/// Turning, lifting and growing are done once the hand has rested for so long.
const REST: Duration = Duration::from_millis(350);
/// Lines of the list of things that were found.
const LINES: usize = 12;

/// What somebody does to the object that is chosen, before it is a step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    along: Vec2,
    up: f32,
    turn: f64,
    scale: f32,
    since: Instant,
}

impl Pending {
    fn new(now: Instant) -> Self {
        Self { along: Vec2::ZERO, up: 0.0, turn: 0.0, scale: 1.0, since: now }
    }

    fn is_nothing(&self) -> bool {
        self.along.length() < 0.02 && self.up == 0.0 && self.turn == 0.0 && self.scale == 1.0
    }
}

#[derive(Default)]
struct Search {
    text: String,
    found: Vec<Found>,
    at: usize,
}

pub struct Bench {
    pub on: bool,
    eye: Vec3,
    /// Degrees to the left of north, and up.
    yaw: f32,
    pitch: f32,
    keys: BTreeSet<&'static str>,
    /// On the picture, in pixels.
    pointer: Vec2,
    chosen: Option<ObjectId>,
    /// Where on the ground the hand was when it took the object.
    taken: Option<Vec2>,
    pending: Option<Pending>,
    search: Option<Search>,
    /// What came of the last thing that was done.
    pub note: Option<Words>,
    /// Where pictures were taken from before.
    pub before: Option<View>,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            on: false,
            eye: Vec3::ZERO,
            yaw: 0.0,
            pitch: -20.0,
            keys: BTreeSet::new(),
            pointer: Vec2::ZERO,
            chosen: None,
            taken: None,
            pending: None,
            search: None,
            note: None,
            before: None,
        }
    }
}

impl Bench {
    /// Begins where the game looks from.
    pub fn begin(&mut self, eye: Vec3, forward: Vec3) {
        *self = Self { on: true, eye, ..Self::default() };
        self.yaw = (-forward.x).atan2(forward.y).to_degrees();
        self.pitch = forward.z.clamp(-1.0, 1.0).asin().to_degrees().clamp(-85.0, 85.0);
        self.note = Some(say!(
            "Tab goes back to the game. Right button and W A S D: fly. Left: take and move. Wheel: turn. Page up and down: lift. F: find. Ctrl Z, Ctrl Y, Ctrl S",
            "Tab 回到游戏。按住右键加 W A S D 飞行，左键点选和拖动，滚轮转动，Page Up、Page Down 升降，F 找东西，Ctrl Z 撤销，Ctrl Y 重做，Ctrl S 保存"
        ));
    }

    /// What the title of the window says meanwhile. The latest step may be one of an agent.
    pub fn said(&self, editing: Option<&Editing>) -> String {
        let (true, Some(editing)) = (self.on, editing) else { return String::new() };
        let step = editing.draft().done().last();
        let step = step.map(|step| format!(" · {}", step.title)).unwrap_or_default();
        let note = self.note.as_ref().map(|note| format!(" · {note}")).unwrap_or_default();
        format!("{step}{note}")
    }

    fn turned(&self) -> Mat3 {
        Mat3::from_rotation_z(self.yaw.to_radians())
            * Mat3::from_rotation_x(self.pitch.to_radians())
    }

    pub fn view(&self) -> View {
        let target = self.eye + self.turned() * Vec3::Y;
        View { eye: self.eye.into(), target: target.into(), fov: 60.0, near: 0.1, far: 3000.0 }
    }

    /// The direction that a point of the picture lies in.
    fn way(&self, at: Vec2, [width, height]: [u32; 2]) -> Vec3 {
        let half = (60f32.to_radians() / 2.0).tan();
        let size = Vec2::new(width as f32, height as f32);
        let x = (at.x * 2.0 - size.x) / size.y * half;
        let y = (1.0 - at.y * 2.0 / size.y) * half;
        (self.turned() * Vec3::new(x, 1.0, y)).normalize()
    }

    fn ground(&self, editing: &mut Editing, size: [u32; 2]) -> Option<Vec3> {
        let way = self.way(self.pointer, size);
        editing.surface(self.eye.into(), way.into()).map(Vec3::from)
    }

    fn holds(&self, key: &str) -> bool {
        ["left_", "right_"].iter().any(|side| self.keys.contains(&*format!("{side}{key}")))
    }

    fn pending(&mut self) -> &mut Pending {
        let now = Instant::now();
        let pending = self.pending.get_or_insert_with(|| Pending::new(now));
        pending.since = now;
        pending
    }

    /// Something that the window heard.
    pub fn hear(&mut self, what: What, editing: &mut Editing, size: [u32; 2]) {
        match what {
            What::Pointer([x, y]) => {
                self.pointer = Vec2::new(x as f32, y as f32);
                if let Some(taken) = self.taken
                    && let Some(at) = self.ground(editing, size)
                {
                    self.pending().along = at.truncate() - taken;
                }
            }
            What::Letter(letter) => self.write(letter, editing),
            What::Down(key) => {
                self.keys.insert(key.name());
                self.press(key.name(), editing, size);
            }
            What::Up(key) => {
                self.keys.remove(key.name());
                if key.name() == "mouse_left" && self.taken.take().is_some() {
                    self.done(editing);
                }
            }
            What::Move(key, [x, y]) => match key.name() {
                "mouse" => {
                    self.yaw -= x as f32 * 0.12;
                    self.pitch = (self.pitch - y as f32 * 0.12).clamp(-89.0, 89.0);
                }
                "wheel" if self.search.is_some() => self.choose(if y > 0.0 { -1 } else { 1 }),
                "wheel" if self.chosen.is_some() => {
                    let step = if self.holds("shift") { 1.0 } else { 5.0 };
                    self.pending().turn += y * step;
                }
                _ => {}
            },
            What::Lost => {
                self.keys.clear();
                self.taken = None;
            }
            _ => {}
        }
    }

    fn write(&mut self, letter: char, editing: &mut Editing) {
        let Some(search) = &mut self.search else { return };
        match letter {
            '\u{8}' | '\u{7f}' => _ = search.text.pop(),
            letter if !letter.is_control() && search.text.len() < 40 => search.text.push(letter),
            _ => return,
        }
        let query = Query { name: search.text.clone(), ..Query::default() };
        (search.found, search.at) = (editing.known(&query).unwrap_or_default(), 0);
    }

    fn choose(&mut self, by: isize) {
        if let Some(search) = &mut self.search {
            let last = search.found.len().saturating_sub(1);
            search.at = search.at.saturating_add_signed(by).min(last);
        }
    }

    fn press(&mut self, key: &str, editing: &mut Editing, size: [u32; 2]) {
        if self.search.is_some() {
            match key {
                "escape" => self.search = None,
                "up" => self.choose(-1),
                "down" => self.choose(1),
                "enter" | "num_enter" | "mouse_left" => self.put(editing, size),
                _ => {}
            }
            return;
        }
        if self.holds("ctrl") {
            self.done(editing);
            match key {
                "z" => {
                    self.note = Some(match editing.undo() {
                        Some(title) => say!("taken back: {title}", "已撤销：{title}"),
                        None => say!("there is nothing to take back", "没有可以撤销的"),
                    });
                }
                "y" => {
                    self.note = Some(match editing.redo() {
                        Some(title) => say!("done again: {title}", "已重做：{title}"),
                        None => say!("there is nothing to do again", "没有可以重做的"),
                    });
                }
                "s" => {
                    self.note = Some(match editing.save() {
                        Ok((file, _)) => {
                            let file = file.display();
                            say!("saved: {file}", "已保存：{file}")
                        }
                        Err(error) => say!("not saved: {error:#}", "没有保存：{error:#}"),
                    });
                }
                "d" => self.copy(editing),
                _ => {}
            }
            return;
        }
        let fine = self.holds("shift");
        match key {
            "mouse_left" => {
                self.done(editing);
                let way = self.way(self.pointer, size);
                self.chosen = editing.pick(self.eye.into(), way.into());
                self.taken =
                    self.chosen.and_then(|_| self.ground(editing, size)).map(|at| at.truncate());
                self.note = None;
            }
            "f" | "slash" => {
                self.done(editing);
                self.search = Some(Search::default());
                self.write('\u{8}', editing);
            }
            "escape" => (self.chosen, self.pending) = (None, None),
            "page_up" if self.chosen.is_some() => {
                self.pending().up += if fine { 0.02 } else { 0.1 };
            }
            "page_down" if self.chosen.is_some() => {
                self.pending().up -= if fine { 0.02 } else { 0.1 };
            }
            "equals" | "num_add" if self.chosen.is_some() => self.pending().scale *= 1.05,
            "minus" | "num_subtract" if self.chosen.is_some() => self.pending().scale /= 1.05,
            "delete" => {
                self.pending = None;
                if let Some(id) = self.chosen.take() {
                    self.run(editing, "delete", &[Command::Delete { object: id.into() }]);
                }
            }
            _ => {}
        }
    }

    fn run(&mut self, editing: &mut Editing, title: &str, commands: &[Command]) -> bool {
        match editing.run(title, commands) {
            Ok(()) => true,
            Err(problem) => {
                self.note = Some(problem.words());
                false
            }
        }
    }

    /// Makes a step of what the hand has done.
    fn done(&mut self, editing: &mut Editing) {
        let (Some(id), Some(pending)) = (self.chosen, self.pending.take()) else { return };
        if pending.is_nothing() {
            return;
        }
        let mut commands = vec![];
        if pending.along.length() >= 0.02
            && let Some(object) = editing.draft().object(id)
        {
            let [x, y, z] = object.position;
            let to = Vec2::new(x, y) + pending.along;
            // As high above the ground as it was.
            let heights = editing.draft().heights();
            let above = heights.map(|heights| z - heights.at(Vec2::new(x, y)));
            let z = above.map_or(Height::At(z), |above| Height::Ground(short(above)));
            let to = Spot { x: short(to.x), y: short(to.y), z };
            commands.push(Command::Move { object: id.into(), to });
        }
        if pending.up != 0.0 {
            commands.push(Command::MoveBy { object: id.into(), by: [0.0, 0.0, short(pending.up)] });
        }
        if pending.turn != 0.0 {
            let by = Angles { yaw: pending.turn, ..Angles::default() };
            commands.push(Command::TurnBy { object: id.into(), by });
        }
        if pending.scale != 1.0 {
            commands.push(Command::ScaleBy { object: id.into(), by: [short(pending.scale); 3] });
        }
        self.run(editing, &format!("{id} by hand"), &commands);
    }

    fn copy(&mut self, editing: &mut Editing) {
        let Some(object) = self.chosen.and_then(|id| editing.draft().object(id)).cloned() else {
            return;
        };
        let [x, y, z] = object.position;
        let command = Command::Place {
            what: editing.draft().names().what(&object),
            at: Spot { x: x + 1.0, y: y + 1.0, z: Height::At(z) },
            turn: Turn::Axes(object.axes),
            scale: object.scale,
            vars: [object.entry, object.variation],
            id: None,
            before: None,
        };
        if self.run(editing, "copy", &[command]) {
            self.chosen = editing.draft().objects().last().map(|(id, _)| id);
        }
    }

    /// Puts what was found where the pointer is, and takes it into the hand.
    fn put(&mut self, editing: &mut Editing, size: [u32; 2]) {
        let Some(at) = self.ground(editing, size) else { return };
        let Some(found) = self.search.as_ref().and_then(|search| search.found.get(search.at))
        else {
            return;
        };
        // It stands there, also if its origin is in its middle.
        let low = found.middle[2] - found.size[2] / 2.0;
        let z = match editing.draft().heights() {
            Some(_) => Height::Ground(short(-low)),
            None => Height::At(short(at.z - low)),
        };
        let command = Command::Place {
            what: Thing::Named(Some(found.kind), found.name.clone()),
            at: Spot { x: short(at.x), y: short(at.y), z },
            turn: Turn::default(),
            scale: [1.0; 3],
            vars: [0; 2],
            id: None,
            before: None,
        };
        let title = format!("put {}", found.name);
        if self.run(editing, &title, &[command]) {
            self.search = None;
            self.chosen = editing.draft().objects().last().map(|(id, _)| id);
        }
    }

    /// Lets time go by: flies, and does what has been waiting for the hand to rest.
    pub fn tick(&mut self, seconds: f32, editing: &mut Editing) {
        if self.search.is_none() && !self.holds("ctrl") {
            let held = |key: &str| f32::from(u8::from(self.keys.contains(key)));
            let way =
                Vec3::new(held("d") - held("a"), held("w") - held("s"), held("e") - held("q"));
            let speed = if self.holds("shift") { 60.0 } else { 15.0 };
            self.eye += self.turned() * way * speed * seconds.min(0.1);
        }
        if self.taken.is_none() && self.pending.is_some_and(|p| p.since.elapsed() > REST) {
            self.done(editing);
        }
    }

    /// What has gone is not chosen any more, for example because an agent has deleted it.
    pub fn look(&mut self, editing: &Editing) {
        if self.chosen.is_some_and(|id| editing.draft().object(id).is_none()) {
            (self.chosen, self.taken, self.pending) = (None, None, None);
        }
    }

    /// Lines and letters over the picture.
    pub fn overlay(&self, editing: &mut Editing, size: [u32; 2]) -> Vec<Sprites> {
        let mut corners = vec![];
        let mut lines: Vec<(String, bool)> = vec![];
        if let Some(id) = self.chosen
            && let Some(mark) = editing.mark(id)
        {
            let Mark { name, low, high, .. } = &mark;
            let mut around = Around::new((*low).into(), (*high).into());
            if let Some(pending) = &self.pending {
                around.moved(pending);
            }
            around.draw(self.eye, &mut corners);
            let [x, y, z] = around.foot().to_array();
            lines.push((format!("{id} {name}  {x:.2} {y:.2} {z:.2}"), true));
        }
        if let Some(search) = &self.search {
            lines.push((format!("> {}_", search.text), true));
            let first = search.at.saturating_sub(LINES - 1);
            for (i, found) in search.found.iter().enumerate().skip(first).take(LINES) {
                let [x, y, z] = found.size;
                lines.push((format!("{}  {x:.1}:{y:.1}:{z:.1}", found.name), i == search.at));
            }
            lines.push((format!("{} found", search.found.len()), false));
        }
        for (row, (text, bright)) in lines.iter().enumerate() {
            self.text(text, row, *bright, size, &mut corners);
        }
        vec![Sprites { kind: StrokeKind::Mix { soft: 0.0 }, picture: None, corners }]
    }

    /// Letters stand right in front of the eye.
    fn text(
        &self,
        text: &str,
        row: usize,
        bright: bool,
        size: [u32; 2],
        out: &mut Vec<StrokeCorner>,
    ) {
        const AWAY: f32 = 0.3;
        let dot = 1.0 + (size[1] / 540) as f32;
        let half = (60f32.to_radians() / 2.0).tan() * AWAY;
        let turned = self.turned();
        let point = |x: f32, y: f32| {
            let x = (x * 2.0 - size[0] as f32) / size[1] as f32 * half;
            let y = (1.0 - y * 2.0 / size[1] as f32) * half;
            self.eye + turned * Vec3::new(x, AWAY, y)
        };
        let mut field = |low: Vec2, high: Vec2, color: [f32; 4]| {
            let [a, b, c, d] = [(low.x, low.y), (high.x, low.y), (high.x, high.y), (low.x, high.y)]
                .map(|(x, y)| point(x, y));
            out.extend([a, b, c, a, c, d].map(|place| StrokeCorner {
                position: place.into(),
                color,
                uv: [0.0; 2],
            }));
        };
        let start = Vec2::new(12.0, 12.0 + row as f32 * (font::STEP[1] + 3) as f32 * dot);
        let wide = font::width(text) as f32 * dot;
        field(start - 2.0 * dot, start + Vec2::new(wide, 9.0 * dot), [0.02, 0.02, 0.02, 0.75]);
        let light = if bright { [1.0, 0.95, 0.7, 1.0] } else { [0.7, 0.7, 0.7, 1.0] };
        for [x, y] in font::dots(text) {
            let at = start + Vec2::new(x as f32, y as f32) * dot;
            field(at, at + dot, light);
        }
    }
}

fn short(value: f32) -> f32 {
    (value * 1000.0).round() / 1000.0
}

/// The box around the object that is chosen.
struct Around {
    middle: Vec3,
    half: Vec3,
    turn: f32,
}

impl Around {
    fn new(low: Vec3, high: Vec3) -> Self {
        // Something that cannot be seen still has a size.
        let half = ((high - low) / 2.0).max(Vec3::splat(0.15));
        Self { middle: (low + high) / 2.0, half, turn: 0.0 }
    }

    fn moved(&mut self, pending: &Pending) {
        self.middle += pending.along.extend(pending.up);
        self.turn = pending.turn.to_radians() as f32;
        self.half *= pending.scale;
    }

    fn foot(&self) -> Vec3 {
        self.middle - Vec3::Z * self.half.z
    }

    /// Its edges, each as a strip that faces the eye.
    fn draw(&self, eye: Vec3, out: &mut Vec<StrokeCorner>) {
        let turn = Mat3::from_rotation_z(self.turn);
        let corner = |i: usize| {
            let side = |bit: usize| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
            self.middle + turn * (self.half * Vec3::new(side(0), side(1), side(2)))
        };
        for i in 0..8 {
            for bit in 0..3 {
                let j = i | 1 << bit;
                if j == i {
                    continue;
                }
                let (a, b) = (corner(i), corner(j));
                let wide = |at: Vec3| {
                    let across = (b - a).cross(eye - at).normalize_or(Vec3::Z);
                    across * (0.0016 * eye.distance(at)).clamp(0.004, 0.4)
                };
                let (da, db) = (wide(a), wide(b));
                let strip = [a - da, a + da, b + db, a - da, b + db, b - db];
                out.extend(strip.map(|place| StrokeCorner {
                    position: place.into(),
                    color: [1.0, 0.75, 0.15, 0.9],
                    uv: [0.0; 2],
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_the_picture_lies_where_the_eye_looks() {
        let mut bench = Bench::default();
        // North and down a little.
        bench.begin(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.9, -0.3).normalize());
        let size = [1600, 900];
        let middle = bench.way(Vec2::new(800.0, 450.0), size);
        assert!(middle.distance(Vec3::new(0.0, 0.9, -0.3).normalize()) < 1e-5, "{middle}");
        let right = bench.way(Vec2::new(1500.0, 450.0), size);
        assert!(right.x > 0.5 && bench.way(Vec2::new(800.0, 10.0), size).z > middle.z);
        let view = bench.view();
        assert!((Vec3::from(view.target) - Vec3::from(view.eye)).distance(middle) < 1e-5);
    }

    #[test]
    fn a_box_has_twelve_edges_and_moves_with_the_hand() {
        let mut around = Around::new(Vec3::ZERO, Vec3::splat(2.0));
        let mut pending = Pending::new(Instant::now());
        (pending.along, pending.up) = (Vec2::new(3.0, 0.0), 1.0);
        around.moved(&pending);
        let mut corners = vec![];
        around.draw(Vec3::new(0.0, -20.0, 5.0), &mut corners);
        assert_eq!(corners.len(), 12 * 6);
        assert_eq!(around.foot(), Vec3::new(4.0, 1.0, 1.0));
        assert!(!pending.is_nothing() && Pending::new(Instant::now()).is_nothing());
    }
}
