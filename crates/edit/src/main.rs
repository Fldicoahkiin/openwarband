//! `openwarband-edit`: changes, compares and checks the scenes of a module from the command line.

use anyhow::{Context, Result, ensure};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use openwarband_assets::{Library, ObjectKind, SceneDocument};
use openwarband_edit::{
    Copy, Draft, LeftOut, Line, Names, Site, Step,
    check::{Checker, Finding, Found, Module, Query, Report},
    diff, save, write,
};
use openwarband_stage::ground::Heights;
use openwarband_version::VERSION;
use openwarband_words::{Language, Words, arguments, say};
use std::path::{Path, PathBuf};

/// Changes, compares and checks the scenes of a module.
#[derive(Parser)]
#[command(name = "openwarband-edit", version = VERSION)]
struct Arguments {
    #[command(subcommand)]
    command: Order,
    /// The language of all messages. That of the system if left out.
    #[arg(long, global = true)]
    language: Option<Speech>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Speech {
    En,
    Zh,
}

/// Where a scene comes from.
#[derive(Args)]
struct From {
    /// The name of the scene, such as `scn_village_1`.
    scene: String,
    /// The folder of the game, with `CommonRes`, `Textures` and `Modules`.
    #[arg(long, env = "OPENWARBAND_GAME")]
    game: PathBuf,
    /// The module that has the scene.
    #[arg(long, default_value = "Native")]
    module: String,
    /// A scene file to take instead of the one in the module.
    #[arg(long)]
    file: Option<PathBuf>,
    /// A folder with the heights of the grounds, see `docs/places.md`.
    #[arg(long, env = "OPENWARBAND_GROUNDS")]
    grounds: Option<PathBuf>,
}

/// What is looked for.
#[derive(Args)]
struct Wanted {
    /// Parts of the name, such as "fence small".
    #[arg(long, default_value = "")]
    name: String,
    /// Only props, items, plants, entry points or passages.
    #[arg(long)]
    kind: Option<Sort>,
    /// Metres of the longest side, as LEAST,MOST.
    #[arg(long, value_parser = pair)]
    size: Option<[f32; 2]>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Sort {
    Prop,
    Item,
    Plant,
    Entry,
    Passage,
}

impl Wanted {
    fn query(self) -> Query {
        let kind = self.kind.map(|kind| match kind {
            Sort::Prop => ObjectKind::Prop,
            Sort::Item => ObjectKind::Item,
            Sort::Plant => ObjectKind::Plant,
            Sort::Entry => ObjectKind::Entry,
            Sort::Passage => ObjectKind::Passage,
        });
        let size = self.size.unwrap_or(Query::default().size);
        Query { name: self.name, kind, size, ..Query::default() }
    }
}

#[derive(Subcommand)]
enum Order {
    /// Lists what is in a scene.
    List {
        #[command(flatten)]
        from: From,
        #[command(flatten)]
        what: Wanted,
        /// Only things near this place, as X,Y.
        #[arg(long, value_parser = pair, allow_hyphen_values = true)]
        near: Option<[f32; 2]>,
        /// Metres from that place.
        #[arg(long, default_value_t = 20.0)]
        within: f32,
    },
    /// Lists what the module has to put into a scene, with its size.
    Find {
        #[command(flatten)]
        from: From,
        #[command(flatten)]
        what: Wanted,
    },
    /// Does what a script says, and writes the scene into another file.
    Run {
        #[command(flatten)]
        from: From,
        /// The file with the commands, see `docs/editing.md`.
        script: PathBuf,
        /// Where the scene is written. It is `NAME.sco` in this folder if left out.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Writes nothing, and says what would be new.
        #[arg(long)]
        try_out: bool,
    },
    /// Says in commands what one scene file has and another has not.
    Diff {
        #[command(flatten)]
        from: From,
        /// The scene file to compare with.
        other: PathBuf,
    },
    /// Looks for mistakes: things that hang in the air, are buried or in each other, ways that are
    /// closed.
    Check {
        #[command(flatten)]
        from: From,
        /// A scene file from before. Only what is new since then is told.
        #[arg(long)]
        since: Option<PathBuf>,
    },
    /// Makes a module of your own out of another one, and says first how large it is.
    Copy {
        /// The module to copy, a folder in `Modules`.
        module: String,
        /// The name of the new one. If left out, nothing is copied and only the size is told.
        name: Option<String>,
        /// The folder of the game, with `CommonRes`, `Textures` and `Modules`.
        #[arg(long, env = "OPENWARBAND_GAME")]
        game: PathBuf,
        /// Copies only what the engine reads. The game does not start such a module.
        #[arg(long)]
        light: bool,
    },
}

const ABOUT: &str = "修改、比较、检查一个模组的场景";
const FROM: [(&str, &str); 5] = [
    ("scene", "场景的名称，例如 `scn_village_1`"),
    (
        "game",
        "游戏的文件夹，里面有 `CommonRes`、`Textures` 和 `Modules`。也可以写在环境变量 OPENWARBAND_GAME 里",
    ),
    ("module", "场景在哪个模组里"),
    ("file", "不用模组里的场景文件，改用这一份"),
    (
        "grounds",
        "放着地面高度的文件夹，见 `docs/zh-CN/places.md`。也可以写在环境变量 OPENWARBAND_GROUNDS 里",
    ),
];
/// Names of arguments, and what they are for.
type Texts = &'static [(&'static str, &'static str)];

/// What each command does, and what its arguments are.
const CHINESE: &[(&str, &str, Texts)] = &[
    (
        "list",
        "列出场景里有什么",
        &[
            ("name", "名称里的几段文字，例如 \"fence small\""),
            ("kind", "只列物件、物品、植物、入口点或通道"),
            ("size", "最长一边是多少米，写成 最小,最大"),
            ("near", "只列这个位置附近的，写成 X,Y"),
            ("within", "离那个位置多少米以内"),
        ],
    ),
    (
        "find",
        "列出模组里能放进场景的东西，带大小",
        &[
            ("name", "名称里的几段文字，例如 \"fence small\""),
            ("kind", "只列物件、物品、植物、入口点或通道"),
            ("size", "最长一边是多少米，写成 最小,最大"),
        ],
    ),
    (
        "run",
        "按脚本修改场景，写进另一个文件",
        &[
            ("script", "写着命令的文件，见 `docs/zh-CN/editing.md`"),
            ("out", "场景写到哪里，不写就是当前文件夹里的 `名称.sco`"),
            ("try_out", "什么也不写，只说会带来哪些问题"),
        ],
    ),
    ("diff", "用命令写出一份场景文件有、另一份没有的", &[("other", "拿来比较的场景文件")]),
    (
        "check",
        "检查场景：悬空的、埋住的、互相插着的，还有走不通的路",
        &[("since", "以前的一份场景文件。只说从那以后新出现的问题")],
    ),
    (
        "copy",
        "把一个模组复制成自己的模组，先说有多大",
        &[
            ("module", "要复制的模组，Modules 里的一个文件夹"),
            ("name", "新模组的名称。不写就只说大小，什么也不复制"),
            ("light", "只复制引擎要读的。这样的模组在原版游戏里启动不了"),
        ],
    ),
];
const SPEECH: (&str, &str) = ("language", "全部消息用的语言，不写就跟随系统");

fn pair(text: &str) -> Result<[f32; 2], String> {
    let numbers: Option<Vec<f32>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    let numbers = numbers.and_then(|numbers| numbers.try_into().ok());
    let wrong =
        || say!("two numbers with a comma between them", "两个数字，用逗号隔开").to_string();
    numbers.ok_or_else(wrong)
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| path.display().to_string())
}

/// A scene that has been opened, with what the module says about it.
struct Open {
    library: Library,
    scene: String,
    site: Site,
    bytes: Vec<u8>,
    draft: Draft,
}

impl Open {
    fn new(from: &From) -> Result<Self> {
        let library = Library::open(&from.game, &from.module)?;
        let about = library.scene(&from.scene)?;
        let heights = match &from.grounds {
            Some(folder) if about.generated() => Heights::read(folder, &about.name)?,
            _ => None,
        };
        let site = Site { names: Names::new(&library), grid: about.grid(), heights };
        let bytes = match &from.file {
            Some(file) => read(file)?,
            None => read(library.scene_path(&about.name)?)?,
        };
        let draft = Draft::open(&bytes, site.clone())?;
        Ok(Self { scene: about.name.clone(), library, site, bytes, draft })
    }

    fn check(&self, bytes: &[u8]) -> Result<Report> {
        let draft = Draft::open(bytes, self.site.clone())?;
        Ok(self.checker()?.check(&draft)?)
    }

    fn checker(&self) -> Result<Checker<Module<'_>>> {
        checker(&self.library, &self.scene)
    }
}

fn checker<'a>(library: &'a Library, scene: &str) -> Result<Checker<Module<'a>>> {
    Ok(Checker::new(Module::new(library, scene)?))
}

fn told(findings: &[&Finding]) {
    for finding in findings {
        let Finding { fault, object, name, at: [x, y, z], mend, .. } = finding;
        println!("{}: {object} {name} ({x:.1} {y:.1} {z:.1})", fault.code());
        println!("    {}", finding.words());
        mend.iter().for_each(|mend| println!("    {mend}"));
    }
    let count = findings.len();
    println!("{}", say!("found: {count}", "一共 {count} 处"));
}

/// Prints things with their sides, one on each line.
fn list(found: &[Found]) {
    for Found { id, name, size: [x, y, z], at, far, .. } in found {
        let id = id.map(|id| format!("{id} ")).unwrap_or_default();
        let at = at.map(|[x, y, z]| format!("  {x:.2} {y:.2} {z:.2}")).unwrap_or_default();
        let far = far.map(|far| format!("  {far:.1} m")).unwrap_or_default();
        println!("{id}{name}{at}  {x:.1}x{y:.1}x{z:.1}{far}");
    }
}

fn run(mut open: Open, script: &Path, out: Option<PathBuf>, only_try: bool) -> Result<()> {
    let text = String::from_utf8(read(script)?).ok();
    let not_text = || say!("the script is no text in UTF-8", "脚本不是 UTF-8 文字");
    let text = text.with_context(not_text)?;
    let ran = checker(&open.library, &open.scene)?.run(&mut open.draft, &text);
    let ran = ran.with_context(|| script.display().to_string())?;
    for step in open.draft.done() {
        let Step { title, commands, .. } = step;
        let (objects, commands) = (step.objects().len(), commands.len());
        println!(
            "{}",
            say!(
                "{title}: {commands} commands, {objects} objects",
                "{title}：{commands} 条命令，{objects} 个物件"
            )
        );
    }
    for LeftOut { line, at: [x, y], why } in &ran.left_out {
        let said = say!(
            "line {line}: nothing at {x:.1} {y:.1}, because {why}",
            "第 {line} 行：{x:.1} {y:.1} 没有放，因为{why}",
            why = *why
        );
        println!("{said}");
    }
    let bytes = open.draft.bytes()?;
    // With the numbers of the script, so that its next lines can go by what is told.
    let (before, after) = (open.check(&open.bytes)?, open.checker()?.check(&open.draft)?);
    after.unchecked.iter().for_each(|text| println!("{text}"));
    told(&after.since(&before));
    if only_try {
        return Ok(());
    }
    let out = out.unwrap_or_else(|| PathBuf::from(format!("{}.sco", open.scene)));
    let own = open.library.scene_path(&open.scene).ok().and_then(|path| path.canonicalize().ok());
    let file = out.display();
    ensure!(
        own.is_none() || out.canonicalize().ok() != own,
        say!(
            "{file} is the file of the module; write a copy, and put it there yourself",
            "{file} 是模组自己的文件，请先写成副本，再自己放过去"
        )
    );
    let saved = save(&out, &bytes)?;
    let file = saved.path.display();
    println!("{}", say!("written: {file}", "已写入：{file}"));
    if let Some(old) = &saved.previous {
        let old = old.display();
        println!("{}", say!("the one from before: {old}", "之前的一份：{old}"));
    }
    Ok(())
}

fn copy(game: &Path, module: &str, name: Option<String>, light: bool) -> Result<()> {
    let copy = Copy::of(game, module, light)?;
    let (count, size) = (copy.files(), copy.bytes().div_ceil(1 << 20));
    println!(
        "{}",
        say!("{module}: {count} files, {size} MB", "{module}：{count} 个文件，{size} MB")
    );
    let Some(name) = name else { return Ok(()) };
    let mut told = 0;
    let made = copy.make(&name, |bytes| {
        // Ten lines, however large it is.
        let part = bytes * 10 / copy.bytes().max(1);
        if part > told {
            told = part;
            println!("{} %", part * 10);
        }
    })?;
    let folder = made.display();
    println!("{}", say!("made {folder}", "已建好 {folder}"));
    Ok(())
}

fn main() -> Result<()> {
    let language = arguments::language(std::env::args_os());
    language.speak();
    let mut command = Arguments::command();
    if language == Language::Chinese {
        command = arguments::in_chinese(command, ABOUT, &[SPEECH]);
        for (name, about, texts) in CHINESE {
            let all: Vec<(&str, &str)> =
                texts.iter().chain(&FROM).chain([&SPEECH]).copied().collect();
            let texts: &'static [(&str, &str)] = Box::leak(all.into_boxed_slice());
            command = command.mut_subcommand(name, |c| {
                arguments::in_chinese(c.bin_name(format!("openwarband-edit {name}")), about, texts)
            });
        }
    }
    let arguments = Arguments::from_arg_matches(&command.get_matches())?;
    match arguments.command {
        Order::List { from, what, near, within } => {
            let open = Open::new(&from)?;
            let near = near.map(|near| (near, within));
            list(&open.checker()?.objects(&open.draft, &Query { near, ..what.query() })?);
        }
        Order::Find { from, what } => {
            let open = Open::new(&from)?;
            list(&open.checker()?.known(open.draft.names(), &what.query())?);
        }
        Order::Run { from, script, out, try_out } => {
            run(Open::new(&from)?, &script, out, try_out)?;
        }
        Order::Diff { from, other } => {
            let open = Open::new(&from)?;
            let other = SceneDocument::parse(&read(&other)?)?;
            let diff = diff(open.draft.document(), &other, open.draft.names());
            let lines: Vec<Line> = diff.commands.into_iter().map(Line::Command).collect();
            print!("{}", write(&lines));
            diff.left.iter().for_each(|text: &Words| println!("// {text}"));
        }
        Order::Check { from, since } => {
            let open = Open::new(&from)?;
            let report = open.check(&open.bytes)?;
            report.unchecked.iter().for_each(|text| println!("{text}"));
            match since {
                Some(before) => told(&report.since(&open.check(&read(&before)?)?)),
                None => told(&report.findings.iter().collect::<Vec<_>>()),
            }
        }
        Order::Copy { module, name, game, light } => copy(&game, &module, name, light)?,
    }
    Ok(())
}

#[test]
fn every_argument_is_explained_in_both_languages() {
    let command = Arguments::command();
    for (name, _, texts) in CHINESE {
        let order = command.find_subcommand(name).expect("it is there");
        let all: Vec<(&str, &str)> = texts.iter().chain(&FROM).chain([&SPEECH]).copied().collect();
        assert_eq!(arguments::untranslated(order, &all), [""; 0], "{name}");
        assert!(order.get_arguments().all(|a| a.get_help().is_some()), "{name}");
    }
    assert_eq!(command.get_subcommands().count(), CHINESE.len());
}
