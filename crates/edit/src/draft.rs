//! A scene that is being changed, and what was done to it.

use crate::{
    Area, Arrange, Command, Ground, Height, Line, Names, ObjectId, Problem, Result, Spot, What,
    check::Plan,
    command::{Cells, Target, check_place, check_scale, check_turn},
    text,
};
use glam::Vec2;
use openwarband_assets::{
    Grid, GroundLayer, GroundPaint, LayerId, Object, Record, SceneDocument, SceneFile, Values,
};
use openwarband_stage::ground::Heights;
use openwarband_words::{Words, say};
use std::sync::Arc;

/// The largest scenes that were looked at have 5,000.
const MOST_OBJECTS: usize = 50_000;
/// Metres that the ground can be raised or lowered by hand.
const HIGHEST: f32 = 1000.0;

/// What is known about a scene besides its file.
#[derive(Clone, Debug, Default)]
pub struct Site {
    pub names: Names,
    /// The squares of its ground, by [`openwarband_assets::Scene::grid`].
    pub grid: Option<Grid>,
    /// How high its ground is, with what the file has added to it.
    pub heights: Option<Heights>,
}

/// Something that happened to a scene, with all that it takes to go back.
#[derive(Clone, Debug)]
enum Change {
    Put { at: usize, id: ObjectId, record: Record },
    Take { at: usize, id: ObjectId, record: Record },
    Swap { at: usize, id: ObjectId, before: Record, after: Record },
    Layer { before: Option<GroundLayer>, after: GroundLayer },
    Upgrade { before: Box<SceneDocument>, after: Box<SceneDocument> },
}

/// What came of a script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub steps: usize,
    pub left_out: Vec<LeftOut>,
}

/// Something that a line would have put there, and why it did not.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftOut {
    pub line: usize,
    pub at: [f32; 2],
    pub why: Words,
}

/// Commands that belong together. They are taken back as one.
#[derive(Clone, Debug)]
pub struct Step {
    pub title: String,
    /// Those that were given, with the numbers of new objects and with heights instead of `ground`.
    pub commands: Vec<Command>,
    changes: Vec<Change>,
}

impl Step {
    /// Objects that are new, have changed or are gone, each once.
    pub fn objects(&self) -> Vec<ObjectId> {
        let ids = self.changes.iter().filter_map(|change| match change {
            Change::Put { id, .. } | Change::Take { id, .. } | Change::Swap { id, .. } => Some(*id),
            Change::Layer { .. } | Change::Upgrade { .. } => None,
        });
        let mut ids: Vec<ObjectId> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub fn changes_ground(&self) -> bool {
        self.changes.iter().any(|change| matches!(change, Change::Layer { .. }))
    }
}

/// A scene that is being changed.
#[derive(Clone)]
pub struct Draft {
    site: Site,
    document: SceneDocument,
    /// The numbers of the objects, in the order of the file.
    ids: Vec<ObjectId>,
    /// The next number that nobody has had.
    next: u32,
    /// Metres that the file had added when it was opened.
    added: Option<Arc<[f32]>>,
    heights: Option<Heights>,
    done: Vec<Step>,
    undone: Vec<Step>,
}

fn file(error: openwarband_assets::Error) -> Problem {
    Problem::new(
        "bad_file",
        say!("the scene file cannot be used: {error}", "场景文件不能用：{error}"),
        say!("take the file from before", "改用之前的文件"),
    )
}

/// Metres that the file adds to the ground.
fn heights_of(ground: &GroundPaint) -> Option<Arc<[f32]>> {
    match ground.layer(LayerId::Heights)?.values() {
        Values::Heights(values) => Some(values.clone()),
        _ => None,
    }
}

impl Draft {
    /// `bytes` is the content of a scene file. One that could not be written as it is now is refused,
    /// because something in it would be lost.
    pub fn open(bytes: &[u8], site: Site) -> Result<Self> {
        let document = SceneDocument::parse(bytes).map_err(file)?;
        if document.write().map_err(file)? != bytes {
            return Err(Problem::new(
                "bad_file",
                say!(
                    "this scene file has something that would be lost",
                    "这个场景文件里有会丢失的内容"
                ),
                say!("report it, with the file", "请报告这个问题，并附上文件"),
            ));
        }
        let ids: Vec<ObjectId> = (0..document.objects.len() as u32).map(ObjectId).collect();
        Ok(Self {
            next: ids.len() as u32,
            ids,
            added: document.ground.as_ref().and_then(heights_of),
            heights: site.heights.clone(),
            document,
            site,
            done: vec![],
            undone: vec![],
        })
    }

    pub fn names(&self) -> &Names {
        &self.site.names
    }

    /// The objects with their numbers, in the order of the file.
    pub fn objects(&self) -> impl Iterator<Item = (ObjectId, &Object)> {
        self.ids.iter().copied().zip(self.document.objects.iter().map(Record::object))
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        let at = self.ids.iter().position(|other| *other == id)?;
        Some(self.document.objects[at].object())
    }

    pub fn document(&self) -> &SceneDocument {
        &self.document
    }

    /// What there is to be seen.
    pub fn scene(&self) -> SceneFile {
        self.document.scene()
    }

    /// How high the ground is now.
    pub fn heights(&self) -> Option<&Heights> {
        self.heights.as_ref()
    }

    /// What goes into the file.
    pub fn bytes(&self) -> Result<Vec<u8>> {
        self.document.write().map_err(file)
    }

    /// Steps that were done and not taken back, the last one at the end.
    pub fn done(&self) -> &[Step] {
        &self.done
    }

    /// Steps that were taken back and can be done again, the next one at the end.
    pub fn undone(&self) -> &[Step] {
        &self.undone
    }

    /// All that was done, as a script that does it again with the file as it was opened.
    pub fn script(&self) -> Vec<Line> {
        let step = |step: &Step| {
            let commands = step.commands.iter().cloned().map(Line::Command);
            std::iter::once(Line::Step(step.title.clone())).chain(commands).collect::<Vec<_>>()
        };
        self.done.iter().flat_map(step).collect()
    }

    /// Does all of these commands or, if one of them cannot be done, none. The problem says which one,
    /// counted from 1.
    pub fn run(&mut self, title: &str, commands: &[Command]) -> Result<&Step> {
        let numbered = commands.iter().cloned().map(Line::Command).enumerate();
        let numbered = numbered.map(|(i, line)| (i + 1, line));
        let step = self.do_all(title, numbered, &mut |_, _| Ok(Plan::default()), &mut vec![])?;
        self.undone.clear();
        self.done.push(step);
        Ok(self.done.last().expect("it was just put there"))
    }

    /// Does everything that a script says, or nothing. The answer is how many steps it has. Lines that
    /// stand for many commands need [`Self::run_script_with`].
    pub fn run_script(&mut self, script: &str) -> Result<usize> {
        let nobody = |_: &Self, _: &Arrange| {
            Err(Problem::new(
                "needs_module",
                say!(
                    "ring, row, fill and against go by the sizes of things, which are not known here",
                    "ring、row、fill 和 against 要知道东西的大小，这里没有"
                ),
                say!("open the scene with its module", "请连同模组一起打开场景"),
            ))
        };
        self.run_script_with(script, nobody).map(|ran| ran.steps)
    }

    /// The same. `plan` works out the lines that stand for many commands, each with the scene as the lines
    /// before it have left it.
    pub fn run_script_with(
        &mut self,
        script: &str,
        mut plan: impl FnMut(&Self, &Arrange) -> Result<Plan>,
    ) -> Result<Ran> {
        let mut parts: Vec<(String, Vec<(usize, Line)>)> = vec![];
        for (number, line) in text::parse(script)? {
            match line {
                Line::Step(title) => parts.push((title, vec![])),
                line => {
                    if parts.is_empty() {
                        parts.push((String::new(), vec![]));
                    }
                    parts.last_mut().expect("there is one").1.push((number, line));
                }
            }
        }
        let (mut steps, mut ran): (Vec<Step>, Ran) = Default::default();
        for (title, lines) in parts.into_iter().filter(|(_, lines)| !lines.is_empty()) {
            match self.do_all(&title, lines, &mut plan, &mut ran.left_out) {
                Ok(step) => steps.push(step),
                Err(problem) => {
                    steps.iter().rev().for_each(|step| self.revert(&step.changes));
                    return Err(problem);
                }
            }
        }
        ran.steps = steps.len();
        if ran.steps > 0 {
            self.undone.clear();
            self.done.extend(steps);
        }
        Ok(ran)
    }

    fn do_all(
        &mut self,
        title: &str,
        lines: impl IntoIterator<Item = (usize, Line)>,
        plan: &mut impl FnMut(&Self, &Arrange) -> Result<Plan>,
        left_out: &mut Vec<LeftOut>,
    ) -> Result<Step> {
        let mut step = Step { title: title.to_owned(), commands: vec![], changes: vec![] };
        let next = self.next;
        for (number, line) in lines {
            let commands = match line {
                Line::Step(_) => Ok(vec![]),
                Line::Command(command) => Ok(vec![command]),
                Line::Arrange(line) => plan(self, &line).map(|plan| {
                    let left = plan.left_out.into_iter();
                    left_out.extend(left.map(|(at, why)| LeftOut { line: number, at, why }));
                    plan.commands
                }),
            };
            let done = commands.and_then(|commands| {
                commands.into_iter().try_for_each(|command| self.do_one(command, &mut step))
            });
            if let Err(problem) = done {
                self.revert(&step.changes);
                self.next = next;
                return Err(problem.at(number));
            }
        }
        Ok(step)
    }

    /// A command is looked at as a whole before anything of it is done.
    fn do_one(&mut self, command: Command, step: &mut Step) -> Result<()> {
        let mut changes = vec![];
        step.commands.push(self.resolve(command, &mut changes)?);
        let heights = |change: &Change| matches!(change, Change::Layer { after, .. } if after.id() == LayerId::Heights);
        let raised = changes.iter().any(heights);
        changes.iter().cloned().for_each(|change| self.forward(change));
        step.changes.extend(changes);
        if raised {
            self.raise_heights();
        }
        Ok(())
    }

    /// Takes the last step back.
    pub fn undo(&mut self) -> Option<&Step> {
        let step = self.done.pop()?;
        self.revert(&step.changes);
        self.undone.push(step);
        self.undone.last()
    }

    /// Does the step again that was taken back last.
    pub fn redo(&mut self) -> Option<&Step> {
        let step = self.undone.pop()?;
        for change in step.changes.clone() {
            self.forward(change);
        }
        self.raise_heights();
        self.done.push(step);
        self.done.last()
    }

    fn forward(&mut self, change: Change) {
        match change {
            Change::Put { at, id, record } => {
                self.ids.insert(at, id);
                self.document.objects.insert(at, record);
                self.next = self.next.max(id.0.saturating_add(1));
            }
            Change::Take { at, .. } => {
                self.ids.remove(at);
                self.document.objects.remove(at);
            }
            Change::Swap { at, after, .. } => self.document.objects[at] = after,
            Change::Layer { after, .. } => {
                self.ground_mut().put(after);
            }
            Change::Upgrade { after, .. } => self.document = *after,
        }
    }

    fn revert(&mut self, changes: &[Change]) {
        for change in changes.iter().rev().cloned() {
            match change {
                Change::Put { at, .. } => {
                    self.ids.remove(at);
                    self.document.objects.remove(at);
                }
                Change::Take { at, id, record } => {
                    self.ids.insert(at, id);
                    self.document.objects.insert(at, record);
                }
                Change::Swap { at, before, .. } => self.document.objects[at] = before,
                Change::Layer { before: Some(before), .. } => {
                    self.ground_mut().put(before);
                }
                Change::Layer { before: None, after } => {
                    self.ground_mut().take(after.id());
                }
                Change::Upgrade { before, .. } => self.document = *before,
            }
        }
        self.raise_heights();
    }

    fn ground_mut(&mut self) -> &mut GroundPaint {
        self.document.ground.as_mut().expect("only scenes with a ground have changes of it")
    }

    /// Brings the heights up to what the file says now.
    fn raise_heights(&mut self) {
        let (Some(measured), Some(ground)) = (&self.site.heights, &self.document.ground) else {
            return;
        };
        let now = heights_of(ground);
        self.heights = Some(match (&self.added, now) {
            (before, now) if *before == now => measured.clone(),
            (Some(before), Some(now)) => {
                measured.raised(now.iter().zip(before.iter()).map(|(now, before)| now - before))
            }
            (None, Some(now)) => measured.raised(now.iter().copied()),
            (Some(before), None) => measured.raised(before.iter().map(|before| -before)),
            (None, None) => measured.clone(),
        });
    }

    /// Where the object with this number is in the file, if it is what the command takes it for.
    fn find(&self, target: &Target) -> Result<usize> {
        let id = target.id;
        let at = self.ids.iter().position(|other| *other == id).ok_or_else(|| {
            Problem::new(
                "unknown_object",
                say!("there is no object {id}", "没有编号是 {id} 的物件"),
                say!(
                    "numbers hold for one opening of the file; list the objects",
                    "编号只在这次打开期间有效，请重新列出物件"
                ),
            )
        })?;
        let found = self.site.names.what(self.document.objects[at].object()).to_string();
        let plain = |name: &str| match name.split_once(':') {
            Some(("entry" | "passage", _)) | None => name.to_owned(),
            Some((_, name)) => name.to_owned(),
        };
        match &target.name {
            Some(name) if !plain(name).eq_ignore_ascii_case(&plain(&found)) => Err(Problem::new(
                "other_object",
                say!("{id} is {found} and not {name}", "{id} 是 {found}，不是 {name}"),
                say!(
                    "the command was written for another file; list the objects",
                    "这条命令是给另一份文件写的，请重新列出物件"
                ),
            )),
            _ => Ok(at),
        }
    }

    /// A place with its height in numbers.
    fn place(&self, spot: Spot) -> Result<[f32; 3]> {
        let Spot { x, y, z } = spot;
        let z = match z {
            Height::At(z) => z,
            Height::Ground(above) => {
                let Some(heights) = &self.heights else {
                    return Err(Problem::new(
                        "no_heights",
                        say!("nobody knows how high the ground is here", "不知道这里的地面有多高"),
                        say!(
                            "give the height as a number, or open the scene with a folder of measured heights",
                            "用数字写高度，或者打开场景时给出量好的地面高度"
                        ),
                    ));
                };
                if !heights.has(Vec2::new(x, y)) {
                    return Err(Problem::new(
                        "no_ground_there",
                        say!("there is no ground at {x} {y}", "{x} {y} 这里没有地面"),
                        say!("stay within the ground", "请留在地面范围内"),
                    ));
                }
                heights.at(Vec2::new(x, y)) + above
            }
        };
        check_place([x, y, z])
    }

    fn needs(&self, version: u32) -> Result<()> {
        let found = self.document.version();
        if found >= version {
            return Ok(());
        }
        let help = match found {
            1 => say!(
                "make the scene anew: this file does not say what its objects are",
                "重新做这个场景：这个文件没有写明物件是什么"
            ),
            _ => say!("run the command upgrade first", "先运行命令 upgrade"),
        };
        Err(Problem::new(
            "old_file",
            say!(
                "a scene file of version {found} cannot hold this",
                "版本 {found} 的场景文件存不下这个"
            ),
            help,
        ))
    }

    /// A change of one object.
    fn swap(
        &self,
        target: &Target,
        changes: &mut Vec<Change>,
        change: impl FnOnce(&mut Object) -> Result<()>,
    ) -> Result<Target> {
        let at = self.find(target)?;
        let before = self.document.objects[at].clone();
        let mut object = before.object().clone();
        change(&mut object)?;
        let name = Some(self.site.names.what(before.object()).to_string());
        let after = before.with(object);
        if after != before {
            changes.push(Change::Swap { at, id: target.id, before, after });
        }
        Ok(Target { id: target.id, name })
    }

    /// Finds out what a command changes, and what is to be remembered of it.
    fn resolve(&self, command: Command, changes: &mut Vec<Change>) -> Result<Command> {
        Ok(match command {
            Command::Place { what, at, turn, scale, vars, id, before } => {
                self.needs(2)?;
                if check_scale(scale)? != [1.0; 3] {
                    self.needs(3)?;
                }
                if self.ids.len() >= MOST_OBJECTS {
                    return Err(Problem::new(
                        "too_many",
                        say!(
                            "a scene has {MOST_OBJECTS} objects at most",
                            "一个场景最多 {MOST_OBJECTS} 个物件"
                        ),
                        say!("delete some first", "先删掉一些"),
                    ));
                }
                let (kind, name, number) = self.site.names.resolve(&what)?;
                let position = self.place(at)?;
                let [entry, variation] = match what {
                    What::Entry(number) => [number, vars[1]],
                    What::Passage(number) => [vars[0], number],
                    What::Named(..) => vars,
                };
                let axes = check_turn(&turn)?;
                let object = Object { kind, name, number, axes, position, scale, entry, variation };
                let id = id.unwrap_or(ObjectId(self.next));
                if self.ids.contains(&id) || id.0 == u32::MAX {
                    return Err(Problem::new(
                        "number_taken",
                        say!("there is an object {id} already", "已经有编号是 {id} 的物件"),
                        say!("leave the number out", "不写编号即可"),
                    ));
                }
                let at = before.map_or(Ok(self.ids.len()), |id| self.find(&id.into()))?;
                let what = self.site.names.what(&object);
                changes.push(Change::Put { at, id, record: Record::new(object) });
                let [x, y, z] = position;
                let at = Spot { x, y, z: Height::At(z) };
                Command::Place { what, at, turn, scale, vars, id: Some(id), before }
            }
            Command::Move { object, to } => {
                let position = self.place(to)?;
                let object = self.swap(&object, changes, |object| {
                    object.position = position;
                    Ok(())
                })?;
                let [x, y, z] = position;
                Command::Move { object, to: Spot { x, y, z: Height::At(z) } }
            }
            Command::MoveBy { object, by } => {
                let object = self.swap(&object, changes, |object| {
                    let sum = [0, 1, 2].map(|i| object.position[i] + by[i]);
                    object.position = check_place(sum)?;
                    Ok(())
                })?;
                Command::MoveBy { object, by }
            }
            Command::Turn { object, to } => {
                let axes = check_turn(&to)?;
                let object = self.swap(&object, changes, |object| {
                    object.axes = axes;
                    Ok(())
                })?;
                Command::Turn { object, to }
            }
            Command::TurnBy { object, by } => {
                let object = self.swap(&object, changes, |object| {
                    object.axes = check_turn(&crate::Turn::Axes(by.turn(&object.axes)))?;
                    Ok(())
                })?;
                Command::TurnBy { object, by }
            }
            Command::Scale { object, to } => {
                self.needs(3)?;
                let scale = check_scale(to)?;
                let object = self.swap(&object, changes, |object| {
                    object.scale = scale;
                    Ok(())
                })?;
                Command::Scale { object, to }
            }
            Command::ScaleBy { object, by } => {
                self.needs(3)?;
                let object = self.swap(&object, changes, |object| {
                    object.scale = check_scale([0, 1, 2].map(|i| object.scale[i] * by[i]))?;
                    Ok(())
                })?;
                Command::ScaleBy { object, by }
            }
            Command::Replace { object, with } => {
                self.needs(2)?;
                let (kind, name, number) = self.site.names.resolve(&with)?;
                let object = self.swap(&object, changes, |object| {
                    (object.kind, object.name, object.number) = (kind, name, number);
                    match with {
                        What::Entry(number) => object.entry = number,
                        What::Passage(number) => object.variation = number,
                        What::Named(..) => {}
                    }
                    Ok(())
                })?;
                Command::Replace { object, with }
            }
            Command::Set { object, vars } => {
                self.needs(2)?;
                let object = self.swap(&object, changes, |object| {
                    object.entry = vars[0].unwrap_or(object.entry);
                    object.variation = vars[1].unwrap_or(object.variation);
                    Ok(())
                })?;
                Command::Set { object, vars }
            }
            Command::Delete { object } => {
                let at = self.find(&object)?;
                let record = self.document.objects[at].clone();
                let name = Some(self.site.names.what(record.object()).to_string());
                changes.push(Change::Take { at, id: object.id, record });
                Command::Delete { object: Target { id: object.id, name } }
            }
            Command::Paint { kind, area, share } => {
                self.paint(&kind, &area, share, changes)?;
                Command::Paint { kind, area, share }
            }
            Command::Raise { area, by } => {
                self.raise(&area, by, changes)?;
                Command::Raise { area, by }
            }
            Command::Color { area, to } => {
                self.color(&area, to, changes)?;
                Command::Color { area, to }
            }
            Command::Cells { layer, column, row, values } => {
                self.cells(&layer, [column, row], &values, changes)?;
                Command::Cells { layer, column, row, values }
            }
            Command::Upgrade => {
                let mut after = self.document.clone();
                after.upgrade().map_err(file)?;
                if after != self.document {
                    let before = Box::new(self.document.clone());
                    changes.push(Change::Upgrade { before, after: Box::new(after) });
                }
                Command::Upgrade
            }
        })
    }

    /// The ground of the file.
    fn ground(&self) -> Result<&GroundPaint> {
        self.document.ground.as_ref().ok_or_else(|| {
            Problem::new(
                "no_ground",
                say!("this scene has no ground that can be changed", "这个场景没有能改的地面"),
                say!("rooms have a floor of their own", "室内的地板是房间自带的"),
            )
        })
    }

    /// The side of a square, if the squares of the file are those of the ground.
    fn cell(&self, ground: &GroundPaint) -> Result<f32> {
        let here = [ground.columns, ground.rows];
        let heights = self.site.heights.as_ref();
        let known = heights.map(|heights| (heights.cell, [heights.columns, heights.rows]));
        let known = known.or(self.site.grid.map(|grid| (grid.cell, [grid.columns, grid.rows])));
        match known {
            Some((cell, there)) if there == here => Ok(cell),
            _ => Err(Problem::new(
                "other_ground",
                say!(
                    "what is painted in this file belongs to a ground of another size",
                    "这个文件里刷的内容属于另一种大小的地面"
                ),
                say!(
                    "the code of the ground in scenes.txt has changed since; save the scene once in the editor of the game",
                    "scenes.txt 里的地面代码后来改过，请先在游戏自带的编辑器里存一次"
                ),
            )),
        }
    }

    /// The layer of a kind of ground. Older files have some kinds in other places, so the name counts
    /// first.
    fn layer_of(&self, ground: &GroundPaint, layer: &Ground) -> Result<GroundLayer> {
        let (id, name) = match layer {
            Ground::Heights => (LayerId::Heights, "ground_elevation"),
            Ground::Colors => (LayerId::Colors, "ground_leveling"),
            Ground::Kind(kind) => {
                let same = |layer: &&GroundLayer| layer.name().eq_ignore_ascii_case(kind);
                if let Some(layer) = ground.layers().iter().find(same) {
                    return Ok(layer.clone());
                }
                let (number, name) = self.site.names.ground(kind)?;
                (LayerId::Ground(number), name)
            }
        };
        match ground.layer(id) {
            Some(layer) if matches!(id, LayerId::Ground(_)) => {
                let (wanted, found) = (name, layer.name());
                Err(Problem::new(
                    "other_layers",
                    say!(
                        "this file has {found} where {wanted} would be",
                        "这个文件里，{wanted} 的位置上是 {found}"
                    ),
                    say!("take a kind of ground that the file has", "改用文件里已有的地面"),
                ))
            }
            Some(layer) => Ok(layer.clone()),
            None => Ok(ground.new_layer(id, name)),
        }
    }

    /// Changes the values of a layer within an area, by the share that each corner gets.
    fn brush<T: Copy + PartialEq>(
        ground: &GroundPaint,
        cell: f32,
        area: &Area,
        values: &[T],
        change: impl Fn(T, f32) -> T,
    ) -> Vec<T> {
        let mut values = values.to_vec();
        let [low, high] = area.corners(cell, [ground.columns, ground.rows]);
        for row in low[1]..high[1] {
            for column in low[0]..high[0] {
                let weight = area.weight(Vec2::new(column as f32, row as f32) * cell);
                if weight > 0.0 {
                    let value = &mut values[row * ground.columns + column];
                    *value = change(*value, weight);
                }
            }
        }
        values
    }

    /// Notes what a layer is going to be, if that is something else.
    fn put(ground: &GroundPaint, layer: &GroundLayer, values: Values, changes: &mut Vec<Change>) {
        let before = ground.layer(layer.id()).cloned();
        let after = layer.with(values);
        if after.values() != layer.values() {
            changes.push(Change::Layer { before, after });
        }
    }

    fn check_area(area: &Area) -> Result<()> {
        let fine = area.numbers().all(|v| v.abs() <= 100_000.0)
            && area.radius > 0.0
            && (0.0..=1.0).contains(&area.soft);
        if fine {
            return Ok(());
        }
        Err(Problem::new(
            "bad_area",
            say!("this is no part of a ground", "这不是地面上的一块地方"),
            say!(
                "the radius is above 0, and soft is from 0 to 1",
                "radius 要大于 0，soft 在 0 到 1 之间"
            ),
        ))
    }

    fn paint(&self, kind: &str, area: &Area, share: u8, changes: &mut Vec<Change>) -> Result<()> {
        Self::check_area(area)?;
        let ground = self.ground()?;
        let cell = self.cell(ground)?;
        let layer = self.layer_of(ground, &Ground::Kind(kind.to_owned()))?;
        let LayerId::Ground(number) = layer.id() else { return Ok(()) };
        if let Values::Shares(values) = layer.values() {
            let mix = |old: u8, weight: f32| {
                let old = f32::from(old);
                (old + (f32::from(share) - old) * weight).round() as u8
            };
            let values = Self::brush(ground, cell, area, values, mix);
            Self::put(ground, &layer, Values::Shares(values.into()), changes);
        }
        // What lies over it would hide it.
        for over in ground.layers() {
            let (LayerId::Ground(other), Values::Shares(values)) = (over.id(), over.values())
            else {
                continue;
            };
            if other > number {
                let less = |old: u8, weight: f32| {
                    (f32::from(old) * (1.0 - weight * f32::from(share) / 255.0)).round() as u8
                };
                let values = Self::brush(ground, cell, area, values, less);
                Self::put(ground, over, Values::Shares(values.into()), changes);
            }
        }
        Ok(())
    }

    fn raise(&self, area: &Area, by: f32, changes: &mut Vec<Change>) -> Result<()> {
        Self::check_area(area)?;
        let ground = self.ground()?;
        let cell = self.cell(ground)?;
        let layer = self.layer_of(ground, &Ground::Heights)?;
        if let Values::Heights(values) = layer.values() {
            let values = Self::brush(ground, cell, area, values, |old, weight| old + by * weight);
            Self::check_heights(&values)?;
            Self::put(ground, &layer, Values::Heights(values.into()), changes);
        }
        Ok(())
    }

    fn check_heights(values: &[f32]) -> Result<()> {
        if values.iter().all(|v| v.abs() <= HIGHEST) {
            return Ok(());
        }
        Err(Problem::new(
            "too_high",
            say!(
                "the ground can be raised or lowered by {HIGHEST} m at most",
                "地面最多抬高或压低 {HIGHEST} 米"
            ),
            say!("take a smaller number", "换小一点的数字"),
        ))
    }

    fn color(&self, area: &Area, to: u32, changes: &mut Vec<Change>) -> Result<()> {
        Self::check_area(area)?;
        let ground = self.ground()?;
        let cell = self.cell(ground)?;
        let layer = self.layer_of(ground, &Ground::Colors)?;
        if let Values::Colors(values) = layer.values() {
            let mix = |old: u32, weight: f32| {
                // Corners that were left alone are white.
                let old = if old == 0 { u32::MAX } else { old }.to_le_bytes();
                let to = to.to_le_bytes();
                let mixed = [0, 1, 2, 3].map(|i| {
                    let (old, to) = (f32::from(old[i]), f32::from(to[i]));
                    (old + (to - old) * weight).round() as u8
                });
                u32::from_le_bytes(mixed)
            };
            let values = Self::brush(ground, cell, area, values, mix);
            Self::put(ground, &layer, Values::Colors(values.into()), changes);
        }
        Ok(())
    }

    fn cells(
        &self,
        layer: &Ground,
        [column, row]: [u32; 2],
        cells: &Cells,
        changes: &mut Vec<Change>,
    ) -> Result<()> {
        let ground = self.ground()?;
        let layer = self.layer_of(ground, layer)?;
        let (column, row) = (column as usize, row as usize);
        let count = match cells {
            Cells::Shares(values) => values.len(),
            Cells::Heights(values) => values.len(),
            Cells::Colors(values) => values.len(),
        };
        if row >= ground.rows || column.saturating_add(count) > ground.columns {
            let (columns, rows) = (ground.columns, ground.rows);
            return Err(Problem::new(
                "outside",
                say!(
                    "these values go beyond the ground of {columns} by {rows} corners",
                    "这些值超出了 {columns} 乘 {rows} 的地面"
                ),
                say!("columns and rows are counted from 0", "列和行都从 0 数起"),
            ));
        }
        fn over<T: Copy>(old: &[T], at: usize, new: &[T]) -> Arc<[T]> {
            let mut values = old.to_vec();
            values[at..at + new.len()].copy_from_slice(new);
            values.into()
        }
        let at = row * ground.columns + column;
        let values = match (layer.values(), cells) {
            (Values::Shares(old), Cells::Shares(new)) => Values::Shares(over(old, at, new)),
            (Values::Heights(old), Cells::Heights(new)) => {
                Self::check_heights(new)?;
                Values::Heights(over(old, at, new))
            }
            (Values::Colors(old), Cells::Colors(new)) => Values::Colors(over(old, at, new)),
            _ => {
                return Err(Problem::new(
                    "bad_command",
                    say!("this layer has values of another kind", "这一层的值是另一种"),
                    say!(
                        "heights are metres, colors have eight digits, and kinds of ground go from 0 to 255",
                        "heights 是米，colors 是八位数字，各种地面是 0 到 255"
                    ),
                ));
            }
        };
        Self::put(ground, &layer, values, changes);
        Ok(())
    }
}
