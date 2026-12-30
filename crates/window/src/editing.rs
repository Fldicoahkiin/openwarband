//! A scene that is changed while it is up, by people and by agents alike.
//!
//! The draft is kept in a folder of its own, from which the scene is loaded again after each change. So
//! what is drawn, what stops people and what plugins are told come from the same file that is saved in
//! the end.

use crate::{font, place::Visit};
use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use openwarband_agent::{Edited, Failure};
use openwarband_assets::{Library, ObjectKind, SceneDocument};
use openwarband_edit::{
    Command, Draft, Line, Names, ObjectId, Site, Step,
    check::{Checker, Finding, Found, Mark, Module, Query, Report},
    check_own, diff, save, write,
};
use openwarband_stage::{ground::Heights, scene::View};
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// Where changes are kept.
#[derive(Clone, Debug)]
pub enum Keep {
    /// In the module that the scene is from.
    Module,
    /// In a folder of the program.
    Own(PathBuf),
}

/// What is there before the scene is loaded for the first time.
pub struct Work {
    folder: PathBuf,
    /// The scene in the module.
    original: PathBuf,
    /// Where changes are saved, and what was there when the program started.
    target: PathBuf,
    first: Vec<u8>,
    site: Site,
    /// Measured heights, and what the index says about this scene.
    grounds: Option<(PathBuf, Value)>,
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| path.display().to_string())
}

/// Where the file of a scene stays as it was before anybody changed it.
fn untouched(scene: &Path) -> PathBuf {
    scene.with_extension("sco.original")
}

impl Work {
    /// Makes the folder, and lets the library and the place take the scene from there.
    pub fn begin(library: &mut Library, visit: &mut Visit, keep: &Keep) -> Result<Self> {
        let Visit { game, module, place } = visit;
        let about = library.scene(&place.scene)?.clone();
        let original = library.scene_path(&about.name)?.to_owned();
        let target = match keep {
            Keep::Module => {
                check_own(game, module)?;
                original.clone()
            }
            Keep::Own(folder) => {
                folder.join("scenes").join(module).join(format!("{}.sco", about.name))
            }
        };
        let grounds = place.grounds.clone().filter(|_| about.generated());
        let measured = grounds.as_deref().map(|folder| Heights::read(folder, &about.name));
        let heights = measured.transpose()?.flatten();
        let mut site = Site { names: Names::new(library), grid: about.grid(), heights };
        let untouched = untouched(&original);
        let from_before = target == original && untouched.exists();
        let mut first = read(if from_before { &untouched } else { &original })?;
        let now = if target.exists() { read(&target)? } else { first.clone() };
        if now != first {
            // Somebody goes on with what they have saved. The heights were measured without that.
            let mut draft = Draft::open(&first, site.clone())?;
            let scene = SceneDocument::parse(&now)?;
            let commands = diff(draft.document(), &scene, &site.names).commands;
            draft.run("as it was kept", &commands)?;
            site.heights = draft.heights().cloned();
            first = now;
        }
        let index = grounds.as_deref().map(|folder| -> Result<Option<(PathBuf, Value)>> {
            let index: Vec<Value> = serde_json::from_slice(&read(&folder.join("index.json"))?)?;
            let is_it = |entry: &Value| {
                entry["scene"].as_str().is_some_and(|name| name.eq_ignore_ascii_case(&about.name))
            };
            Ok(index.into_iter().find(is_it).map(|entry| (folder.to_owned(), entry)))
        });
        /// Several scenes can be open in one process.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("openwarband-edit-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join("grounds"))
            .with_context(|| folder.display().to_string())?;
        let work =
            Self { folder, original, target, first, site, grounds: index.transpose()?.flatten() };
        work.put(&Draft::open(&work.first, work.site.clone())?)?;
        library.take_scene_from(&about.name, work.folder.join("scene.sco"));
        if work.grounds.is_some() {
            place.grounds = Some(work.folder.join("grounds"));
        }
        Ok(work)
    }

    /// Writes a draft to where the scene is loaded from.
    fn put(&self, draft: &Draft) -> Result<()> {
        let path = self.folder.join("scene.sco");
        std::fs::write(&path, draft.bytes()?).with_context(|| path.display().to_string())?;
        let (Some((from, entry)), Some(heights)) = (&self.grounds, draft.heights()) else {
            return Ok(());
        };
        let name = entry["scene"].as_str().unwrap_or_default();
        let to = self.folder.join("grounds");
        let mut entry = entry.clone();
        let (columns, rows, cell) = (heights.columns, heights.rows, heights.cell);
        if entry["flat"].is_number() {
            // One that was flat may not be so any more.
            entry = json!({ "scene": name, "cell": cell, "columns": columns, "rows": rows });
            std::fs::write(to.join(format!("{name}.u8")), vec![0; (columns - 1) * (rows - 1)])?;
        }
        for end in ["u8", "kinds"] {
            let file = format!("{name}.{end}");
            if from.join(&file).exists() && !to.join(&file).exists() {
                std::fs::copy(from.join(&file), to.join(&file)).context(file)?;
            }
        }
        let corners = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
        let corners = corners.map(|(x, y)| heights.at(Vec2::new(x as f32, y as f32) * cell));
        let bytes: Vec<u8> = corners.flat_map(f32::to_le_bytes).collect();
        std::fs::write(to.join(format!("{name}.f32")), bytes)?;
        std::fs::write(to.join("index.json"), json!([entry]).to_string())?;
        Ok(())
    }
}

/// Things on one page of a list, and findings and lines in one answer.
const PAGE: usize = 24;
const MOST: usize = 30;
const LINES: usize = 200;

pub struct Editing<'a> {
    work: Work,
    library: &'a Library,
    draft: Draft,
    checker: Checker<Module<'a>>,
    /// What is wrong with the scene as it is now.
    now: Option<Report>,
    /// The scene has to be loaded again.
    pub changed: bool,
    /// The box of the object that was asked for last. It is asked for with every picture.
    asked: Option<(ObjectId, Option<Mark>)>,
    pub language: Language,
}

/// What somebody wants to see of the scene.
pub struct Sight {
    pub view: View,
    pub size: [u32; 2],
    /// From above, with this many metres from the upper to the lower edge.
    pub plan: Option<f32>,
    pub numbers: bool,
    /// Beside each other: what was there before the last step, and what is there now.
    pub before: bool,
}

fn failure(problem: &openwarband_edit::Problem) -> Failure {
    let code = problem.code;
    let line = problem.line.map(|line| say!("line {line}: ", "第 {line} 行："));
    let (line, what) = (line.unwrap_or_default(), problem.what().clone());
    let why = say!("{line}{what}", "{line}{what}", line = line, what = what);
    Failure::new(code, why, problem.help().clone())
}

fn number(arguments: &Map<String, Value>, name: &str) -> Option<f64> {
    arguments.get(name)?.as_f64()
}

fn numbers<const N: usize>(arguments: &Map<String, Value>, name: &str) -> Option<[f32; N]> {
    let list = arguments.get(name)?.as_array()?;
    let list: Vec<f32> = list.iter().filter_map(Value::as_f64).map(|v| v as f32).collect();
    list.try_into().ok()
}

fn wrong(why: Words, help: Words) -> Failure {
    Failure::new("bad_argument", why, help)
}

/// The number of an object as a line of a script has it.
fn told(id: ObjectId) -> Value {
    id.to_string().into()
}

fn short(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

fn place(at: [f32; 3]) -> Value {
    json!(at.map(short))
}

impl<'a> Editing<'a> {
    pub fn new(work: Work, library: &'a Library, scene: &str, language: Language) -> Result<Self> {
        let draft = Draft::open(&work.first, work.site.clone())?;
        let checker = Checker::new(Module::new(library, scene)?);
        Ok(Self { work, library, draft, checker, now: None, changed: false, asked: None, language })
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    /// Writes the draft to where the scene is loaded from.
    pub fn put(&mut self) -> Result<()> {
        self.changed = false;
        self.work.put(&self.draft)
    }

    /// The draft before the last step. It is not kept.
    pub fn put_before(&mut self) -> Result<bool> {
        let mut before = self.draft.clone();
        let is = before.undo().is_some();
        self.work.put(&before)?;
        self.changed = true;
        Ok(is)
    }

    /// Does what a person did in the window.
    pub fn run(&mut self, title: &str, commands: &[Command]) -> openwarband_edit::Result<()> {
        self.draft.run(title, commands)?;
        self.touch();
        Ok(())
    }

    /// Whatever was known of the draft before has to be found out again.
    fn touch(&mut self) {
        (self.now, self.changed, self.asked) = (None, true, None);
    }

    /// The object that a ray meets first.
    pub fn pick(&mut self, eye: [f32; 3], way: [f32; 3]) -> Option<ObjectId> {
        self.checker.pick(&self.draft, eye, way).ok().flatten().map(|(id, _)| id)
    }

    /// Where a ray meets the ground or the floor.
    pub fn surface(&mut self, eye: [f32; 3], way: [f32; 3]) -> Option<[f32; 3]> {
        self.checker.surface(&self.draft, eye, way).ok().flatten()
    }

    /// The box around an object.
    pub fn mark(&mut self, id: ObjectId) -> Option<Mark> {
        if self.asked.as_ref().is_none_or(|(asked, _)| *asked != id) {
            let marks = self.checker.marks(&self.draft, None).unwrap_or_default();
            self.asked = Some((id, marks.into_iter().find(|mark| mark.id == id)));
        }
        self.asked.as_ref()?.1.clone()
    }

    pub fn undo(&mut self) -> Option<String> {
        let title = self.draft.undo().map(|step| step.title.clone())?;
        self.touch();
        Some(title)
    }

    pub fn redo(&mut self) -> Option<String> {
        let title = self.draft.redo().map(|step| step.title.clone())?;
        self.touch();
        Some(title)
    }

    /// Writes the scene into its file. The answer is where it is, and where that is which was there at
    /// first, if this was the first time.
    pub fn save(&self) -> Result<(PathBuf, Option<PathBuf>)> {
        let target = &self.work.target;
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
        }
        let mut first = None;
        if *target == self.work.original {
            let kept = untouched(target);
            if !kept.exists() {
                save(&kept, &self.work.first)?;
                first = Some(kept);
            }
        }
        save(target, &self.draft.bytes()?)?;
        Ok((target.clone(), first))
    }

    pub fn marks(&mut self, eye: Option<[f32; 3]>) -> openwarband_edit::Result<Vec<Mark>> {
        self.checker.marks(&self.draft, eye)
    }

    pub fn known(&mut self, query: &Query) -> openwarband_edit::Result<Vec<Found>> {
        self.checker.known(self.draft.names(), query)
    }

    fn report(&mut self) -> openwarband_edit::Result<Report> {
        if self.now.is_none() {
            self.now = Some(self.checker.check(&self.draft)?);
        }
        Ok(self.now.clone().unwrap_or_default())
    }

    fn finding(&self, finding: &Finding) -> Value {
        let Finding { fault, object, name, at, mend, .. } = finding;
        json!({
            "fault": fault.code(),
            "object": told(*object),
            "name": name,
            "place": place(*at),
            "text": finding.words().pick(self.language),
            "mend": mend.as_ref().map(ToString::to_string),
        })
    }

    /// The tool `edit`.
    pub fn edit(&mut self, arguments: &Map<String, Value>) -> Result<Edited, Failure> {
        let what = arguments.get("do").and_then(Value::as_str).unwrap_or("run");
        let mut told = Map::new();
        match what {
            "run" | "try" => {
                let script = arguments.get("script").and_then(Value::as_str).unwrap_or_default();
                if script.trim().is_empty() {
                    return Err(wrong(
                        say!("there is no script", "没有写 script"),
                        say!(
                            "give the commands, one on each line, such as place spr_barrel at 10 20 ground",
                            "写上命令，一行一条，例如 place spr_barrel at 10 20 ground"
                        ),
                    ));
                }
                let before = self.report().map_err(|problem| failure(&problem))?;
                let mut draft = self.draft.clone();
                let ran = self.checker.run(&mut draft, script).map_err(|p| failure(&p))?;
                let after = self.checker.check(&draft).map_err(|problem| failure(&problem))?;
                let steps = &draft.done()[draft.done().len() - ran.steps..];
                told.insert("steps".into(), steps.iter().map(|step| self.step(step)).collect());
                let left = ran.left_out.iter().take(MOST).map(|left| {
                    let why = left.why.pick(self.language);
                    json!({ "line": left.line, "place": left.at.map(short), "why": why })
                });
                told.insert("left_out".into(), left.collect());
                told.insert("left_out_in_all".into(), ran.left_out.len().into());
                let new = after.since(&before);
                let found = new.iter().take(MOST).map(|finding| self.finding(finding));
                told.insert("new_faults".into(), found.collect());
                told.insert("new_faults_in_all".into(), new.len().into());
                if what == "run" {
                    self.draft = draft;
                    self.touch();
                    self.now = Some(after);
                }
            }
            "undo" | "redo" => {
                let title = if what == "undo" { self.undo() } else { self.redo() };
                let title = title.ok_or_else(|| {
                    wrong(
                        match what {
                            "undo" => say!("nothing has been done yet", "还什么都没有做"),
                            _ => say!("nothing has been taken back", "没有撤销过的步骤"),
                        },
                        say!("look at the list with changes", "用 changes 看看做过什么"),
                    )
                })?;
                told.insert("title".into(), title.into());
            }
            "check" => {
                let report = self.report().map_err(|problem| failure(&problem))?;
                let unchecked = report.unchecked.iter().map(|text| text.pick(self.language));
                told.insert("unchecked".into(), unchecked.collect());
                let page = number(arguments, "page").unwrap_or(1.0).max(1.0) as usize - 1;
                let shown = report.findings.iter().skip(page * MOST).take(MOST);
                told.insert("faults".into(), shown.map(|f| self.finding(f)).collect());
                told.insert("faults_in_all".into(), report.findings.len().into());
            }
            "changes" => {
                let first = SceneDocument::parse(&self.work.first);
                let first = first.map_err(|error| {
                    wrong(say!("{error}", "{error}"), say!("save again", "再保存一次"))
                })?;
                let diff = diff(&first, self.draft.document(), self.draft.names());
                let count = diff.commands.len();
                let lines: Vec<Line> =
                    diff.commands.into_iter().take(LINES).map(Line::Command).collect();
                told.insert("script".into(), write(&lines).into());
                told.insert("commands_in_all".into(), count.into());
            }
            "save" => {
                let (file, original) = self.save().map_err(|error| {
                    Failure::new(
                        "not_saved",
                        say!("{error:#}", "{error:#}"),
                        say!("the file is as it was; try again", "文件还是原来的样子，请再试一次"),
                    )
                })?;
                told.insert("file".into(), file.display().to_string().into());
                told.insert("original".into(), original.map(|p| p.display().to_string()).into());
            }
            _ => unreachable!("the list of tools has no {what}"),
        }
        let titles = |steps: &[Step]| -> Value {
            steps.iter().rev().take(10).map(|step| Value::from(step.title.clone())).collect()
        };
        told.insert("done".into(), titles(self.draft.done()));
        told.insert("taken_back".into(), titles(self.draft.undone()));
        Ok(Edited { told, picture: None })
    }

    fn step(&self, step: &Step) -> Value {
        let ids: Vec<ObjectId> = step.objects();
        let commands: Vec<Line> =
            step.commands.iter().take(LINES / 4).cloned().map(Line::Command).collect();
        json!({
            "title": step.title,
            "commands": step.commands.len(),
            "objects": ids.iter().take(LINES).map(|id| told(*id)).collect::<Value>(),
            "script": write(&commands),
        })
    }

    /// The tool `find`, and the meshes of what it shows, for a sheet of small pictures.
    pub fn find(
        &mut self,
        arguments: &Map<String, Value>,
    ) -> Result<(Edited, Vec<Portrait>), Failure> {
        let text = |name: &str| arguments.get(name).and_then(Value::as_str);
        let kind = text("kind").map(|kind| match kind {
            "prop" => ObjectKind::Prop,
            "item" => ObjectKind::Item,
            "plant" => ObjectKind::Plant,
            "entry" => ObjectKind::Entry,
            _ => ObjectKind::Passage,
        });
        let least = number(arguments, "least").unwrap_or(0.0) as f32;
        let most = number(arguments, "most").map_or(f32::INFINITY, |most| most as f32);
        let far = number(arguments, "within").unwrap_or(20.0) as f32;
        let query = Query {
            name: text("name").unwrap_or_default().to_owned(),
            kind,
            size: [least, most],
            near: numbers(arguments, "near").map(|[x, y, _]: [f32; 3]| ([x, y], far)),
            within: None,
        };
        let of_the_module = text("of") == Some("module");
        let found = match of_the_module {
            true => self.checker.known(self.draft.names(), &query),
            false => self.checker.objects(&self.draft, &query),
        };
        let found = found.map_err(|problem| failure(&problem))?;
        let page = number(arguments, "page").unwrap_or(1.0).max(1.0) as usize - 1;
        let shown: Vec<&Found> = found.iter().skip(page * PAGE).take(PAGE).collect();
        let things = shown.iter().enumerate().map(|(i, thing)| {
            let mut told = Map::new();
            told.insert("number".into(), (page * PAGE + i + 1).into());
            if let Some(id) = thing.id {
                told.insert("object".into(), id.to_string().into());
            }
            told.insert("name".into(), thing.name.clone().into());
            told.insert("size".into(), place(thing.size));
            if let Some(at) = thing.at {
                told.insert("place".into(), place(at));
            }
            if let Some(far) = thing.far {
                told.insert("metres".into(), short(far).into());
            }
            Value::Object(told)
        });
        let mut told = Map::new();
        told.insert("things".into(), things.collect());
        told.insert("in_all".into(), found.len().into());
        told.insert("pages".into(), found.len().div_ceil(PAGE).into());
        let wanted = arguments.get("picture") == Some(&Value::Bool(true));
        let portraits = shown.iter().enumerate().filter(|_| wanted).map(|(i, thing)| Portrait {
            number: page * PAGE + i + 1,
            mesh: self.mesh(&thing.name, thing.kind),
            size: thing.size,
            middle: thing.middle,
        });
        let portraits = portraits.collect();
        Ok((Edited { told, picture: None }, portraits))
    }

    /// The mesh that something is seen as.
    fn mesh(&self, name: &str, kind: ObjectKind) -> Option<String> {
        let name = name.split_once(':').map_or(name, |(_, name)| name);
        match kind {
            ObjectKind::Prop => {
                let prop = self.library.prop(name).ok()?;
                prop.mesh.clone().filter(|_| !prop.invisible())
            }
            ObjectKind::Item => Some(self.library.item(name).ok()?.mesh.clone()),
            ObjectKind::Plant => self.library.plant(name).ok()?.meshes.first().cloned(),
            _ => None,
        }
    }

    /// The tool `view`: from where it looks. `size` is that of the pictures of the game.
    pub fn sight(&self, arguments: &Map<String, Value>, size: [u32; 2]) -> Result<Sight, Failure> {
        let flag = |name: &str| arguments.get(name) == Some(&Value::Bool(true));
        let Some(at) = numbers::<3>(arguments, "at").map(Vec3::from) else {
            return Err(wrong(
                say!("it is not said where to look", "没有写看哪里"),
                say!("give at as x, y, z", "写 at：x, y, z"),
            ));
        };
        let above = number(arguments, "above").map(|metres| metres.clamp(2.0, 2000.0) as f32);
        let view = match above {
            // So far away that walls are not seen from the side.
            Some(across) => {
                let far = (across * 12.0).max(300.0);
                let fov = 2.0 * (across / 2.0 / far).atan().to_degrees();
                let eye = (at + Vec3::Z * far).into();
                View { eye, target: at.into(), fov, near: far * 0.3, far: far * 2.0 }
            }
            None => {
                let from = numbers::<3>(arguments, "from").map(Vec3::from);
                let eye = from.unwrap_or(at + Vec3::new(-12.0, -12.0, 8.0));
                if eye.distance(at) < 0.01 {
                    return Err(wrong(
                        say!("from and at are the same place", "from 和 at 是同一个位置"),
                        say!("take from a few metres away", "from 离开几米"),
                    ));
                }
                View { eye: eye.into(), target: at.into(), fov: 60.0, near: 0.1, far: 3000.0 }
            }
        };
        let width = number(arguments, "width").map_or(size[0], |v| (v as u32).clamp(64, size[0]));
        let size = [width, (size[1] * width).div_ceil(size[0])];
        let (plan, numbers, before) = (above, flag("numbers"), flag("before"));
        Ok(Sight { view, size, plan, numbers, before })
    }

    /// Numbers of objects and where they are on a picture. What the last step has changed always gets one,
    /// and of the others what is large enough on the picture to carry it, if it is seen. None stands on
    /// another one. The second value is how many are left out.
    pub fn labels(&mut self, sight: &Sight) -> Result<(Vec<Label>, usize), Failure> {
        let eye = sight.plan.is_none().then_some(sight.view.eye);
        let marks = self.checker.marks(&self.draft, eye).map_err(|problem| failure(&problem))?;
        let last = self.draft.done().last().map(Step::objects).unwrap_or_default();
        let eye = Vec3::from(sight.view.eye);
        let (mut count, scale) = (0, sight.scale());
        let per_radian = sight.size[1] as f32 / (sight.view.fov.to_radians() / 2.0).tan() / 2.0;
        let mut wanted: Vec<(bool, f32, [i32; 2], String)> = vec![];
        for mark in marks.iter().filter(|mark| mark.kind != ObjectKind::Plant) {
            let (low, high) = (Vec3::from(mark.low), Vec3::from(mark.high));
            let middle = (low + high) / 2.0;
            let Some(at) = on_picture(&sight.view, sight.size, middle) else { continue };
            count += 1;
            // Nobody sees from above how high something is. What cannot be seen at all, such as an entry
            // point, counts as a metre.
            let size = if sight.plan.is_some() { (high - low).with_z(0.0) } else { high - low };
            let pixels = size.length().max(1.0) * per_radian / eye.distance(middle).max(0.1);
            let (changed, text) = (last.contains(&mark.id), mark.id.to_string());
            if changed || pixels >= (font::width(&text) * scale) as f32 {
                wanted.push((changed, pixels, at, text));
            }
        }
        wanted.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        let mut labels: Vec<Label> = vec![];
        for (_, _, at, text) in wanted {
            let apart = |Label { at: other, text: name }: &Label| {
                let wide = font::width(&text) + font::width(name);
                (at[0] - other[0]).abs() * 2 >= wide * scale
                    || (at[1] - other[1]).abs() >= font::STEP[1] * scale
            };
            if labels.iter().all(apart) {
                labels.push(Label { at, text });
            }
        }
        let without = count - labels.len();
        Ok((labels, without))
    }
}

impl Sight {
    /// Pixels to a dot of a letter.
    pub fn scale(&self) -> i32 {
        1 + self.size[0] as i32 / 1200
    }
}

/// A number on a picture, and the pixel that its middle is on.
pub struct Label {
    pub at: [i32; 2],
    pub text: String,
}

/// Something of which a small picture is wanted.
pub struct Portrait {
    pub number: usize,
    pub mesh: Option<String>,
    pub size: [f32; 3],
    /// Where its middle is, from its own origin.
    pub middle: [f32; 3],
}

/// Where a place is on a picture, in pixels from its upper left corner, if it is on it.
fn on_picture(view: &View, [width, height]: [u32; 2], place: Vec3) -> Option<[i32; 2]> {
    let eye = Vec3::from(view.eye);
    let forward = (Vec3::from(view.target) - eye).normalize_or(Vec3::Y);
    let right = forward.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
    let up = right.cross(forward);
    let to = place - eye;
    let depth = to.dot(forward);
    if depth <= view.near {
        return None;
    }
    let half = (view.fov.to_radians() / 2.0).tan() * depth;
    let (width, height) = (width as f32, height as f32);
    let (x, y) = (to.dot(right) / half, to.dot(up) / half);
    let at = [(x * height + width) / 2.0, (1.0 - y) * height / 2.0];
    (at[0] >= 0.0 && at[0] < width && at[1] >= 0.0 && at[1] < height).then(|| at.map(|v| v as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_where_the_picture_shows_it() {
        let view =
            View { eye: [0.0; 3], target: [0.0, 10.0, 0.0], fov: 90.0, near: 0.1, far: 99.0 };
        let size = [200, 100];
        let at = |x: f32, y: f32, z: f32| on_picture(&view, size, Vec3::new(x, y, z));
        assert_eq!(at(0.0, 5.0, 0.0), Some([100, 50]));
        // To the right and up. The picture is twice as wide as it is high.
        assert_eq!((at(5.0, 5.0, 0.0), at(0.0, 5.0, 2.5)), (Some([150, 50]), Some([100, 25])));
        assert_eq!((at(0.0, -5.0, 0.0), at(11.0, 5.0, 0.0)), (None, None));
        // Straight down, the north is up.
        let down = View { eye: [10.0, 20.0, 100.0], target: [10.0, 20.0, 0.0], ..view };
        let at = |x: f32, y: f32| on_picture(&down, size, Vec3::new(x, y, 0.0));
        assert_eq!((at(10.0, 70.0), at(60.0, 20.0)), (Some([100, 25]), Some([125, 50])));
    }
}
