//! Runs plugins: in a window, or without one for tests and pictures.

use anyhow::{Context, Result, bail, ensure};
use clap::{CommandFactory, FromArgMatches, Parser, ValueEnum};
use openwarband_agent::{Access, Agent, Next, Opening};
use openwarband_play::{Language, Places, Recording, Ticks};
use openwarband_render::{Api, DeviceOptions};
use openwarband_site::Visit;
use openwarband_stage::scene::{Place, View};
use openwarband_version::VERSION;
use openwarband_window::{
    editing::Keep,
    over::Over,
    session::{Campaign, Join, Session, Setup},
    sound::Listening,
    visuals::Wanted,
    window,
};
use openwarband_words::{arguments, say};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy, ValueEnum)]
enum Graphics {
    Vulkan,
    D3d11,
}

#[derive(Clone, Copy, ValueEnum)]
enum Speech {
    En,
    Zh,
}

impl From<Speech> for Language {
    fn from(speech: Speech) -> Self {
        match speech {
            Speech::En => Self::English,
            Speech::Zh => Self::Chinese,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Allowed {
    /// What a player can see and do.
    Player,
    /// Everything but changing the scene, for tests.
    Test,
    /// All of that, and changing the scene.
    Editor,
}

/// Plays a module of the game, from the main menu on, or runs the plugins in a folder.
///
/// Click into the window to give it the mouse. Escape gives the mouse back, and closes the window
/// when pressed again.
#[derive(Parser)]
#[command(name = "openwarband-window", version = VERSION)]
struct Arguments {
    /// A folder that holds plugins, each in a folder of its own, or the folder of one plugin.
    #[arg(required_unless_present_any = ["scene", "campaign", "game"])]
    plugins: Vec<PathBuf>,
    /// What draws.
    #[arg(long, default_value = "vulkan")]
    api: Graphics,
    /// A folder with a visual pack, which changes the picture. It is read again when one of its files is
    /// saved. See `docs/visuals.md`.
    #[arg(long, value_name = "FOLDER")]
    visuals: Option<PathBuf>,
    /// A folder with models and textures in place of those of the game, besides those of the plugins. Several can be
    /// given, and the last one that has something counts. See `docs/remaster.md`.
    #[arg(long, value_name = "FOLDER")]
    remaster: Vec<PathBuf>,
    /// One of the presets of that pack. The first if left out.
    #[arg(long, requires = "visuals")]
    preset: Option<String>,
    /// The language of plugins and of all messages. That of the system if left out.
    #[arg(long)]
    language: Option<Speech>,
    /// The size of the picture in pixels, as WIDTHxHEIGHT.
    #[arg(long, default_value = "1280x720", value_parser = size)]
    size: [u32; 2],
    /// Pictures a second. As many as the screen shows if left out, or 60 without a window.
    #[arg(long)]
    rate: Option<f64>,
    /// A file that keeps the settings of the plugins.
    #[arg(long)]
    settings: Option<PathBuf>,
    /// Puts up a scene of the game, such as `scn_village_1`.
    #[arg(long, requires = "game")]
    scene: Option<String>,
    /// The folder of the game, with `CommonRes`, `Textures` and `Modules`. Without a scene, a campaign or
    /// plugins, the main menu opens.
    #[arg(long, env = "OPENWARBAND_GAME")]
    game: Option<PathBuf>,
    /// The module that the scene and the campaign are from.
    #[arg(long, default_value = "Native")]
    module: String,
    /// The language of the texts of the module, by the name of a folder in its `languages`, such as `de`.
    /// Without it `cns` if --language is Chinese, and otherwise `en`.
    #[arg(long, value_name = "FOLDER")]
    texts: Option<String>,
    /// The setup of the module: which plugins lie over it, with settings and saved games of their own. The last
    /// one if left out. See `docs/plugins.md`.
    #[arg(long, value_name = "NAME", requires = "game")]
    setup: Option<String>,
    /// Goes on with a saved game of the setup.
    #[arg(long, value_name = "NAME", requires = "game")]
    load: Option<String>,
    /// Runs the scripts of the module, and begins a new campaign.
    #[arg(long, requires = "game")]
    campaign: bool,
    /// Goes to a server at once, by its address, with a port behind a colon if it is not 7340.
    #[arg(long, value_name = "ADDRESS", requires = "game", conflicts_with = "campaign")]
    connect: Option<String>,
    /// What others call the player there. The name from the last time if left out.
    #[arg(long, requires = "connect")]
    name: Option<String>,
    /// The password of that server.
    #[arg(long, requires = "connect", default_value = "")]
    password: String,
    /// Where the player keeps his key and the servers that he knows.
    #[arg(long, value_name = "FOLDER")]
    player: Option<PathBuf>,
    /// Lets you change the scene in the window, with Tab. With the name of a module of yours, the scene is
    /// that of this module, and what is changed is written into it. Otherwise it is kept beside the key
    /// for agents. See `docs/editing.md`.
    #[arg(long, value_name = "MODULE", requires = "scene", num_args = 0..=1, value_parser = module_name)]
    edit: Option<Option<String>>,
    /// The hour of the day in the scene.
    #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u32).range(0..24))]
    hour: u32,
    /// How much grass grows in the scene, compared with the game.
    #[arg(long, default_value_t = 1.0)]
    grass: f32,
    /// Shows what stops people in the scene instead of the scene itself, in plain colours.
    #[arg(long, requires = "scene")]
    solid: bool,
    /// Takes the pictures from this place, X,Y,Z, instead of from where the plugins want to.
    #[arg(long, value_parser = triple, requires = "toward", allow_hyphen_values = true)]
    eye: Option<[f32; 3]>,
    /// Direction from the eye, X,Y,Z.
    #[arg(long, value_parser = triple, requires = "eye", allow_hyphen_values = true)]
    toward: Option<[f32; 3]>,
    /// Vertical field of view from the eye, in degrees.
    #[arg(long, default_value_t = 60.0)]
    fov: f32,
    /// Draws 16 pictures of the start without a window and keeps the last one as this file.
    #[arg(long, value_name = "FILE", conflicts_with = "headless")]
    picture: Option<PathBuf>,
    /// Plays a recording instead of listening to the keyboard.
    #[arg(long)]
    replay: Option<PathBuf>,
    /// Writes all input to a file at the end.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Closes the window after this many seconds.
    #[arg(long, value_name = "SECONDS")]
    close_after: Option<f64>,
    /// Plays no sounds. Without a window there are none anyway.
    #[arg(long)]
    mute: bool,
    /// Without a window: writes what would be heard into a WAV file.
    #[arg(long, value_name = "FILE", requires = "headless")]
    tape: Option<PathBuf>,
    /// Lets the graphics driver check every call and prints what it finds. Needs the validation
    /// layer or the debug layer.
    #[arg(long)]
    validate: bool,
    /// Runs this many seconds as fast as it can, without a window. With --agent, until no agent has
    /// called for this long.
    #[arg(long, value_name = "SECONDS")]
    headless: Option<f64>,
    /// Lets an AI agent on this machine play, over MCP. See `docs/ai.md`.
    #[arg(long, value_name = "ACCESS", conflicts_with_all = ["replay", "picture", "at"])]
    agent: Option<Allowed>,
    /// The file that tells the agent the address and the token. Only you can read it.
    #[arg(long, value_name = "FILE", requires = "agent")]
    agent_key: Option<PathBuf>,
    /// The folder into which the agent can write recordings and values. Beside the key if left out.
    #[arg(long, value_name = "FOLDER", requires = "agent")]
    agent_files: Option<PathBuf>,
    /// The language of the tools for the agent, and of their answers.
    #[arg(long, value_name = "LANGUAGE", requires = "agent", default_value = "en")]
    agent_language: Speech,
    /// Without a window: a picture at each of these moments, in seconds.
    #[arg(long, value_delimiter = ',', requires = "headless")]
    at: Vec<f64>,
    /// Where the pictures go.
    #[arg(long, default_value = ".")]
    out: PathBuf,
}

const ABOUT: &str = "从主菜单开始玩一个模组，或者运行一个文件夹里的插件。点一下窗口，鼠标就归游戏。按 Esc 收回鼠标，再按一次关闭窗口。";

/// What the arguments do, in Chinese.
const CHINESE: &[(&str, &str)] = &[
    ("plugins", "放着插件的文件夹，每个插件各占一个文件夹；也可以直接写某个插件的文件夹"),
    ("api", "用什么画图"),
    (
        "visuals",
        "改变画面的画面包，写它的文件夹。保存其中的文件后会重新读。见 `docs/zh-CN/visuals.md`",
    ),
    (
        "remaster",
        "放着重制模型和贴图的文件夹，用来代替游戏的，插件里的另外算。可以写几个，同一样东西以最后一个为准。见 `docs/zh-CN/remaster.md`",
    ),
    ("preset", "用这个画面包的哪套预设，不写就用第一套"),
    ("language", "插件和全部消息用的语言，不写就跟随系统"),
    ("size", "画面的宽和高，单位是像素，写成 宽x高"),
    ("rate", "每秒多少张画面。不写时和屏幕一致，没有窗口时是 60"),
    ("settings", "保存插件设置的文件"),
    ("scene", "搭起游戏里的一个场景，例如 `scn_village_1`"),
    (
        "game",
        "游戏的文件夹，里面有 `CommonRes`、`Textures` 和 `Modules`。没有写场景、战役和插件时，打开主菜单。也可以写在环境变量 OPENWARBAND_GAME 里",
    ),
    ("module", "场景和战役属于哪个模组"),
    (
        "texts",
        "模组的文字用哪种语言，写模组 `languages` 里的文件夹名，例如 `de`。不写时，--language 是中文就用 `cns`，否则用 `en`",
    ),
    (
        "setup",
        "模组的哪套配置：叠哪些插件，以及它自己的设置和存档。不写就用上次那套。见 `docs/zh-CN/plugins.md`",
    ),
    ("load", "接着玩这套配置里的一个存档"),
    ("campaign", "运行模组的脚本，开始一场新战役"),
    ("connect", "直接去一台服务器，写它的地址；端口不是 7340 时，用冒号写在后面"),
    ("name", "在那里别人看到的名字，不写时用上次的"),
    ("password", "那台服务器的密码"),
    ("player", "玩家保存密钥和去过的服务器的文件夹"),
    (
        "edit",
        "可以在窗口里改场景，按 Tab 开始。写上你自己模组的名称，就用那个模组的场景，改动也写进它里面；不写名称，改动存在 AI 口令文件旁边。见 `docs/zh-CN/editing.md`",
    ),
    ("hour", "场景里是几点"),
    ("grass", "场景里长多少草，和游戏里相比"),
    ("solid", "不显示场景本身，只用纯色显示会挡住人的东西"),
    ("eye", "从这个位置 X,Y,Z 取画面，不管插件想从哪里看"),
    ("toward", "从 --eye 往哪个方向看，写成 X,Y,Z"),
    ("fov", "从 --eye 看时的垂直视角，单位是度"),
    ("picture", "不开窗口，把开头画 16 遍，最后一张存成这个文件"),
    ("replay", "重放一份录制，不听键盘的"),
    ("record", "结束时把全部输入写进这个文件"),
    ("close_after", "这么多秒以后关闭窗口"),
    ("mute", "不出声。没有窗口时本来就没有声音"),
    ("tape", "没有窗口时，把会听到的声音写成 WAV 文件"),
    ("validate", "让显卡驱动检查每一次调用，并写出它发现的问题。需要验证层或调试层"),
    ("headless", "不开窗口，尽快跑完这么多秒。和 --agent 一起用时，跑到这么久没有 AI 调用为止"),
    (
        "agent",
        "让这台机器上的 AI 通过 MCP 来玩：player 只有玩家看得到、做得到的，test 是除了改场景以外的全部，editor 还能改场景。见 `docs/zh-CN/ai.md`",
    ),
    ("agent_key", "告诉 AI 地址和口令的文件，只有你能读"),
    ("agent_files", "AI 可以把录制和数值写进这个文件夹。不写就放在口令旁边"),
    ("agent_language", "给 AI 的工具说明和回答用哪种语言"),
    ("at", "没有窗口时，在这些时刻各取一张画面，单位是秒，用逗号隔开"),
    ("out", "画面存到哪里"),
];

fn triple(text: &str) -> Result<[f32; 3], String> {
    let numbers: Option<Vec<f32>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    let numbers = numbers.and_then(|numbers| numbers.try_into().ok());
    numbers.ok_or_else(|| "three numbers with commas between them".to_owned())
}

fn size(text: &str) -> Result<[u32; 2], String> {
    let parts = text.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
    parts.filter(|s: &[u32; 2]| !s.contains(&0)).ok_or_else(|| "such as 1280x720".to_owned())
}

/// The folders in which plugins are looked for. The path may be that of a single plugin.
fn folders(paths: &[PathBuf]) -> Result<(Vec<PathBuf>, Vec<String>)> {
    let (mut folders, mut only) = (vec![], vec![]);
    for path in paths {
        let path = path.canonicalize().with_context(|| path.display().to_string())?;
        ensure!(path.is_dir(), "{} is not a folder", path.display());
        if openwarband_layers::is_plugin(&path) {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                bail!("{} has no name", path.display());
            };
            folders.push(parent.to_owned());
            only.push(name.to_string_lossy().into_owned());
        } else {
            folders.push(path);
        }
    }
    Ok((folders, only))
}

/// A folder of plugins that comes right behind `--edit` is not meant to be a module.
fn module_name(text: &str) -> Result<String, String> {
    let wrong = say!(
        "this is a folder and not the name of a module; write the plugins before --edit",
        "这是文件夹，不是模组的名称；把插件写在 --edit 前面"
    );
    if text.contains(['/', '\\']) { Err(wrong.to_string()) } else { Ok(text.to_owned()) }
}

/// Where the agent gets in, if it does.
fn opening(arguments: &Arguments) -> Result<Option<Opening>> {
    let Some(allowed) = arguments.agent else { return Ok(None) };
    let key_file =
        arguments.agent_key.clone().map_or_else(openwarband_mcp::key::usual_place, Ok)?;
    let beside = || key_file.with_file_name("agent-files");
    let files = arguments.agent_files.clone().unwrap_or_else(beside);
    let access = match allowed {
        Allowed::Player => Access::Player,
        Allowed::Test => Access::Test,
        Allowed::Editor => Access::Editor,
    };
    let language = arguments.agent_language.into();
    Ok(Some(Opening { access, key_file, files, language }))
}

fn main() -> Result<()> {
    let language = arguments::language(std::env::args_os());
    language.speak();
    let command = match language {
        Language::English => Arguments::command(),
        Language::Chinese => arguments::in_chinese(Arguments::command(), ABOUT, CHINESE),
    };
    let arguments = Arguments::from_arg_matches(&command.get_matches())?;
    let agent = opening(&arguments)?;
    let (mut plugins, only) = folders(&arguments.plugins)?;
    println!("OpenWarband {VERSION}");
    let replay = arguments.replay.as_deref().map(Recording::read).transpose()?;
    if let Some(Recording { engine, .. }) = replay.as_ref().filter(|r| !r.engine.is_empty()) {
        println!("recorded with OpenWarband {engine}");
    }
    let device = DeviceOptions {
        api: match arguments.api {
            Graphics::Vulkan => Api::Vulkan,
            Graphics::D3d11 => Api::Direct3d11,
        },
        validation: arguments.validate,
        // Pictures that are kept are there to be compared.
        steady: arguments.picture.is_some(),
        ..DeviceOptions::default()
    };
    let keep = match (arguments.agent, &arguments.edit) {
        (_, Some(Some(_))) => Some(Keep::Module),
        (Some(Allowed::Editor), None) | (_, Some(None)) => {
            let key =
                arguments.agent_key.clone().map_or_else(openwarband_mcp::key::usual_place, Ok)?;
            Some(Keep::Own(key.with_file_name("edits")))
        }
        _ => None,
    };
    let has_menu = plugins.is_empty() || arguments.connect.is_some();
    let first_menu = has_menu && arguments.scene.is_none() && !arguments.campaign;
    let game = arguments.game.as_ref().filter(|_| arguments.campaign || first_menu);
    let speech = arguments.language.map_or(language, Language::from);
    let usual = match speech {
        Language::English => "en",
        Language::Chinese => "cns",
    };
    let texts = arguments.texts.unwrap_or_else(|| usual.to_owned());
    let campaign = game.map(|game| -> Result<Campaign> {
        let files = openwarband_mcp::key::usual_place()?.with_file_name("files");
        let module = game.join("Modules").join(&arguments.module);
        let files = files.join(&arguments.module);
        let online = match &arguments.player {
            Some(folder) => folder.clone(),
            None => openwarband_mcp::key::usual_place()?.with_file_name("online"),
        };
        let join = arguments.connect.clone().map(|address| Join {
            address,
            name: arguments.name.clone(),
            password: arguments.password.clone(),
        });
        let online = Some(online);
        Ok(Campaign { module, files, saves: None, language: texts, first_menu, online, join })
    });
    let mut campaign = campaign.transpose()?;
    let plays = campaign.is_some();
    // Pictures and replays leave what the player has chosen and saved alone.
    let player = arguments.headless.is_none() && arguments.picture.is_none() && replay.is_none();
    let looks = player || agent.is_some() || arguments.setup.is_some() || arguments.load.is_some();
    // A module of one's own that is being changed is shown as it is.
    let as_it_is = matches!(keep, Some(Keep::Module));
    let game =
        arguments.game.as_ref().filter(|_| (arguments.scene.is_some() || plays) && !as_it_is);
    let over = game.map(|game| -> Result<Over> {
        let own = openwarband_mcp::key::usual_place()?;
        // Those of the player, unless he names others.
        if player && plugins.is_empty() && own.with_file_name("plugins").is_dir() {
            plugins.push(own.with_file_name("plugins"));
        }
        let places = Places {
            game: game.clone(),
            module: arguments.module.clone(),
            plugins: plugins.clone(),
            only: only.clone(),
            setups: looks.then(|| own.with_file_name("setups")),
            setup: arguments.setup.clone(),
        };
        Over::open(places, arguments.load.as_deref())
    });
    let over = over.transpose()?;
    // An agent without a window looks at the setup, and leaves the games of the player alone.
    let own = over.as_ref().filter(|_| player).zip(campaign.as_mut());
    let old = openwarband_mcp::key::usual_place()?.with_file_name("saves");
    let settings = own.map(|(over, campaign)| over.keep(campaign, &old.join(&arguments.module)));
    let settings = settings.transpose()?.flatten();
    let by_hand = arguments.edit.is_some();
    let setup = Setup {
        plugins,
        only,
        language: speech,
        settings: arguments.settings.or(settings),
        over,
        campaign,
        // Plugins alone need no files of the game.
        visit: arguments.game.filter(|_| arguments.scene.is_some() || plays).map(|game| Visit {
            game,
            module: arguments.edit.flatten().unwrap_or(arguments.module),
            place: Place {
                scene: arguments.scene.clone().unwrap_or_default(),
                hour: arguments.hour,
                grass: arguments.grass,
                ..Place::default()
            },
        }),
        keep,
        by_hand,
        solid: arguments.solid,
        still: arguments.eye.zip(arguments.toward).map(|(eye, toward)| {
            let mut view = View { fov: arguments.fov, near: 0.1, far: 3000.0, ..View::default() };
            view.look(eye, toward);
            view
        }),
        replay,
        record: arguments.record,
        device,
        remaster: arguments.remaster,
        visuals: arguments.visuals.map(|folder| Wanted { folder, preset: arguments.preset }),
        size: arguments.size,
        listening: match (arguments.tape, arguments.mute || arguments.picture.is_some()) {
            (Some(path), _) => Listening::File(path),
            (None, true) => Listening::Nobody,
            (None, false) if arguments.headless.is_some() => Listening::Nobody,
            (None, false) => Listening::Speakers,
        },
        agent,
    };
    let thread = std::thread::Builder::new().stack_size(openwarband_play::STACK);
    if let Some(path) = arguments.picture {
        let run = thread.spawn(move || picture(setup, &path))?;
        return run.join().unwrap_or_else(|_| bail!("ended by a panic"));
    }
    let Some(seconds) = arguments.headless else {
        return window::run(setup, arguments.rate, arguments.close_after, None);
    };
    let (rate, mut at, out) = (arguments.rate.unwrap_or(60.0), arguments.at, arguments.out);
    ensure!(rate >= 1.0 && rate.is_finite(), "--rate is {rate}");
    if setup.agent.is_some() {
        let patience = Duration::try_from_secs_f64(seconds).context("--headless")?;
        let run = thread.spawn(move || serve(setup, patience))?;
        return run.join().unwrap_or_else(|_| bail!("ended by a panic"));
    }
    at.sort_by(f64::total_cmp);
    let run = thread.spawn(move || headless(setup, seconds, rate, &at, &out))?;
    run.join().unwrap_or_else(|_| bail!("ended by a panic"))
}

/// As many pictures as the command line program draws, so that both come to the same one.
fn picture(mut setup: Setup, path: &std::path::Path) -> Result<()> {
    let (game, work) = setup.game()?;
    let mut session = Session::new(setup, game.as_ref(), work)?;
    session.report(None);
    for _ in 0..16 {
        session.draw(0.0)?;
    }
    session.save_picture(path)
}

/// Lets agents play without a window, until none has called for a while.
fn serve(mut setup: Setup, patience: Duration) -> Result<()> {
    let opening = setup.agent.clone().context("nobody is let in")?;
    let (game, work) = setup.game()?;
    let mut session = Session::new(setup, game.as_ref(), work)?;
    let mut agent = session.open(&opening)?;
    // The step in which plugins make their bodies.
    session.step(&mut agent)?;
    while agent.quiet() < patience {
        if agent.next(&mut session, Duration::from_millis(100)) == Next::Step {
            session.step(&mut agent)?;
        }
    }
    drop::<Agent>(agent);
    session.drawer.report();
    session.finish()
}

fn headless(
    mut setup: Setup,
    seconds: f64,
    rate: f64,
    at: &[f64],
    out: &std::path::Path,
) -> Result<()> {
    let recorded = setup.replay.as_ref().map(|r| r.frames.clone()).unwrap_or_default();
    let mut frames = recorded.into_iter();
    if !at.is_empty() {
        std::fs::create_dir_all(out).with_context(|| out.display().to_string())?;
    }
    let (game, work) = setup.game()?;
    let mut session = Session::new(setup, game.as_ref(), work)?;
    let mut at = at.iter().copied().peekable();
    let mut hours = 0;
    while session.play.clock().now() < Ticks::from_seconds(seconds) {
        let length = frames.next().unwrap_or_else(|| Ticks::from_seconds(1.0 / rate));
        let due = session.play.frame(length);
        session.follow_mission();
        session.hear(due.played(length).seconds())?;
        session.report(None);
        let now = session.play.clock().now().seconds();
        if now >= (hours + 1) as f64 * 3600.0 {
            hours += 1;
            session.tell_hour(hours)?;
        }
        // The picture before a wanted one is drawn too: some effects look back at it.
        let near = at.peek().is_some_and(|wanted| now + 8.0 / rate >= *wanted);
        if near {
            session.draw(due.part)?;
        }
        while at.next_if(|wanted| now >= *wanted).is_some() {
            session.save_picture(&out.join(format!("{now:07.3}.png")))?;
        }
    }
    session.drawer.report();
    session.finish()
}

#[test]
fn every_argument_is_explained_in_both_languages() {
    let command = Arguments::command();
    assert_eq!(arguments::untranslated(&command, CHINESE), [""; 0]);
    let silent = command.get_arguments().find(|argument| argument.get_help().is_none());
    assert_eq!(silent.map(|argument| argument.get_id().as_str()), None);
    arguments::in_chinese(command, ABOUT, CHINESE).debug_assert();
}
