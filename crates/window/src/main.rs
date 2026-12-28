//! Runs plugins: in a window, or without one for tests and pictures.

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use std::{path::PathBuf, time::Duration};
use wse3_agent::{Access, Agent, Next, Opening};
use wse3_play::{Language, Recording, Ticks};
use wse3_render::{Api, DeviceOptions};
use wse3_stage::scene::{Place, View};
use wse3_version::VERSION;
use wse3_window::{
    place::Visit,
    session::{Session, Setup},
    sound::Listening,
    window,
};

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

#[derive(Clone, Copy, ValueEnum)]
enum Allowed {
    /// What a player can see and do.
    Player,
    /// Everything, for tests.
    Test,
}

/// Runs the plugins in a folder.
///
/// Click into the window to give it the mouse. Escape gives the mouse back, and closes the window
/// when pressed again.
#[derive(Parser)]
#[command(name = "wse3-window", version = VERSION)]
struct Arguments {
    /// A folder that holds plugins, each in a folder of its own, or the folder of one plugin.
    #[arg(required_unless_present = "scene")]
    plugins: Vec<PathBuf>,
    #[arg(long, default_value = "vulkan")]
    api: Graphics,
    #[arg(long, default_value = "en")]
    language: Speech,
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
    /// The folder of the game, with `CommonRes`, `Textures` and `Modules`.
    #[arg(long, env = "WSE3_GAME")]
    game: Option<PathBuf>,
    #[arg(long, default_value = "Native")]
    module: String,
    /// A folder with the heights of the grounds, see `docs/places.md`. They are flat without it.
    #[arg(long, env = "WSE3_GROUNDS")]
    grounds: Option<PathBuf>,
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
    /// Without a window: a picture at each of these moments, in seconds.
    #[arg(long, value_delimiter = ',', requires = "headless")]
    at: Vec<f64>,
    /// Where the pictures go.
    #[arg(long, default_value = ".")]
    out: PathBuf,
}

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
        if path.join("plugin.lua").is_file() || path.join("main.lua").is_file() {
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

/// Where the agent gets in, if it does.
fn opening(arguments: &Arguments) -> Result<Option<Opening>> {
    let Some(allowed) = arguments.agent else { return Ok(None) };
    let key_file = arguments.agent_key.clone().map_or_else(wse3_mcp::key::usual_place, Ok)?;
    let beside = || key_file.with_file_name("agent-files");
    let files = arguments.agent_files.clone().unwrap_or_else(beside);
    let access = match allowed {
        Allowed::Player => Access::Player,
        Allowed::Test => Access::Test,
    };
    Ok(Some(Opening { access, key_file, files }))
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let agent = opening(&arguments)?;
    let (plugins, only) = folders(&arguments.plugins)?;
    println!("WSE3 {VERSION}");
    let replay = arguments.replay.as_deref().map(Recording::read).transpose()?;
    if let Some(Recording { engine, .. }) = replay.as_ref().filter(|r| !r.engine.is_empty()) {
        println!("recorded with WSE3 {engine}");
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
    let setup = Setup {
        plugins,
        only,
        language: match arguments.language {
            Speech::En => Language::English,
            Speech::Zh => Language::Chinese,
        },
        settings: arguments.settings,
        visit: arguments.scene.zip(arguments.game).map(|(scene, game)| Visit {
            game,
            module: arguments.module,
            place: Place {
                scene,
                grounds: arguments.grounds,
                hour: arguments.hour,
                grass: arguments.grass,
                ..Place::default()
            },
        }),
        solid: arguments.solid,
        still: arguments.eye.zip(arguments.toward).map(|(eye, toward)| {
            let mut view = View { fov: arguments.fov, near: 0.1, far: 3000.0, ..View::default() };
            view.look(eye, toward);
            view
        }),
        replay,
        record: arguments.record,
        device,
        size: arguments.size,
        listening: match (arguments.tape, arguments.mute || arguments.picture.is_some()) {
            (Some(path), _) => Listening::File(path),
            (None, true) => Listening::Nobody,
            (None, false) if arguments.headless.is_some() => Listening::Nobody,
            (None, false) => Listening::Speakers,
        },
        agent,
    };
    let thread = std::thread::Builder::new().stack_size(wse3_play::STACK);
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
fn picture(setup: Setup, path: &std::path::Path) -> Result<()> {
    let game = setup.visit.as_ref().map(Visit::library).transpose()?;
    let mut session = Session::new(setup, game.as_ref())?;
    session.report(None);
    for _ in 0..16 {
        session.draw(0.0)?;
    }
    session.save_picture(path)
}

/// Lets agents play without a window, until none has called for a while.
fn serve(setup: Setup, patience: Duration) -> Result<()> {
    let opening = setup.agent.clone().context("nobody is let in")?;
    let game = setup.visit.as_ref().map(Visit::library).transpose()?;
    let mut session = Session::new(setup, game.as_ref())?;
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
    setup: Setup,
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
    let game = setup.visit.as_ref().map(Visit::library).transpose()?;
    let mut session = Session::new(setup, game.as_ref())?;
    let mut at = at.iter().copied().peekable();
    while session.play.clock().now() < Ticks::from_seconds(seconds) {
        let length = frames.next().unwrap_or_else(|| Ticks::from_seconds(1.0 / rate));
        let due = session.play.frame(length);
        session.hear(due.played(length).seconds())?;
        session.report(None);
        let now = session.play.clock().now().seconds();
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
