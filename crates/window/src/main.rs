//! Runs plugins: in a window, or without one for tests and pictures.

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use std::path::PathBuf;
use wse3_play::{Language, Recording, Ticks};
use wse3_render::{Api, DeviceOptions};
use wse3_window::{
    place::Wanted,
    session::{Session, Setup},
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

/// Runs the plugins in a folder.
///
/// Click into the window to give it the mouse. Escape gives the mouse back, and closes the window
/// when pressed again.
#[derive(Parser)]
#[command(name = "wse3-window", version)]
struct Arguments {
    /// A folder that holds plugins, each in a folder of its own, or the folder of one plugin.
    #[arg(required = true)]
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
    /// Puts up the shapes of a scene of the game, such as `scn_village_1`, in plain colours.
    #[arg(long, requires = "game")]
    scene: Option<String>,
    /// The folder of the game, with `CommonRes` and `Modules`.
    #[arg(long)]
    game: Option<PathBuf>,
    #[arg(long, default_value = "Native")]
    module: String,
    /// A folder with the heights of the grounds, see `docs/places.md`. They are flat without it.
    #[arg(long)]
    grounds: Option<PathBuf>,
    /// Plays a recording instead of listening to the keyboard.
    #[arg(long)]
    replay: Option<PathBuf>,
    /// Writes all input to a file at the end.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Closes the window after this many seconds.
    #[arg(long, value_name = "SECONDS")]
    close_after: Option<f64>,
    /// Lets the graphics driver check every call and prints what it finds. Needs the validation
    /// layer or the debug layer.
    #[arg(long)]
    validate: bool,
    /// Runs this many seconds as fast as it can, without a window.
    #[arg(long, value_name = "SECONDS")]
    headless: Option<f64>,
    /// Without a window: a picture at each of these moments, in seconds.
    #[arg(long, value_delimiter = ',', requires = "headless")]
    at: Vec<f64>,
    /// Where the pictures go.
    #[arg(long, default_value = ".")]
    out: PathBuf,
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

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let (plugins, only) = folders(&arguments.plugins)?;
    let replay = arguments.replay.as_deref().map(Recording::read).transpose()?;
    let device = DeviceOptions {
        api: match arguments.api {
            Graphics::Vulkan => Api::Vulkan,
            Graphics::D3d11 => Api::Direct3d11,
        },
        validation: arguments.validate,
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
        place: arguments.scene.zip(arguments.game).map(|(scene, game)| Wanted {
            game,
            module: arguments.module,
            scene,
            grounds: arguments.grounds,
        }),
        replay,
        record: arguments.record,
        device,
        size: arguments.size,
    };
    let Some(seconds) = arguments.headless else {
        return window::run(setup, arguments.rate, arguments.close_after, None);
    };
    let (rate, mut at, out) = (arguments.rate.unwrap_or(60.0), arguments.at, arguments.out);
    ensure!(rate >= 1.0 && rate.is_finite(), "--rate is {rate}");
    at.sort_by(f64::total_cmp);
    let thread = std::thread::Builder::new().stack_size(wse3_play::STACK);
    let run = thread.spawn(move || headless(setup, seconds, rate, &at, &out))?;
    run.join().unwrap_or_else(|_| bail!("ended by a panic"))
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
    let mut session = Session::new(setup)?;
    let mut at = at.iter().copied().peekable();
    let mut steps = vec![];
    while session.play.clock().now() < Ticks::from_seconds(seconds) {
        let length = frames.next().unwrap_or_else(|| Ticks::from_seconds(1.0 / rate));
        let due = session.play.frame(length);
        session.report();
        steps.extend(session.play.plugins.plugins().next().map(|p| p.step_time));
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
    steps.sort();
    if let Some(middle) = steps.get(steps.len() / 2) {
        println!("a step of the first plugin takes {:.3} ms", middle.as_secs_f64() * 1e3);
    }
    session.drawer.report();
    session.finish()
}
