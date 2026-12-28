//! `wse3`: draws scenes without a window. Every command answers with JSON on standard output.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Read, path::PathBuf, process::ExitCode, time::Instant};
use wse3::{
    picture::Picture,
    scene::Scene,
    stage::{Figure, Stage},
};
use wse3_assets::Library;
use wse3_render::{
    AdapterChoice, Api, DeviceOptions, Renderer, TargetDesc, TargetFormat, adapters,
};

#[derive(Parser)]
#[command(about = "Draws Warband scenes without a window and answers in JSON", version)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum ApiName {
    Vulkan,
    D3d11,
}

impl From<ApiName> for Api {
    fn from(name: ApiName) -> Self {
        match name {
            ApiName::Vulkan => Self::Vulkan,
            ApiName::D3d11 => Self::Direct3d11,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// List the graphics cards each API can use
    Adapters,
    /// Print a scene with every field at its default
    Scene,
    /// Draw a scene into a PNG
    Render {
        /// JSON file, or - for standard input
        scene: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum, default_value = "vulkan")]
        api: ApiName,
        /// Part of the graphics card's name, or "software" for Direct3D 11 without one
        #[arg(long)]
        adapter: Option<String>,
        /// Folder with CommonRes, Textures and Modules
        #[arg(long, env = "WSE3_GAME")]
        game: PathBuf,
        /// Frames to draw, of which the last is kept. Temporal antialiasing settles over 16
        #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..))]
        frames: u32,
        /// Seconds from one frame to the next
        #[arg(long, default_value_t = 0.0)]
        step: f32,
        /// Turn on the API's validation layer, if it is installed
        #[arg(long)]
        validation: bool,
        /// Anisotropic filtering of textures, from 1 for none to 16
        #[arg(long, default_value_t = 16)]
        anisotropy: u8,
    },
    /// Print the joint matrices of a scene's people, as sent to the graphics card
    Pose {
        /// JSON file, or - for standard input
        scene: PathBuf,
        #[arg(long, env = "WSE3_GAME")]
        game: PathBuf,
    },
    /// Compare two PNGs of the same size
    Compare {
        first: PathBuf,
        second: PathBuf,
        /// Write the differences, 16 times as strong, to this PNG
        #[arg(long)]
        diff: Option<PathBuf>,
    },
}

fn read_scene(path: &PathBuf) -> Result<Scene> {
    let text = if path.as_os_str() == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        text
    } else {
        std::fs::read_to_string(path).with_context(|| path.display().to_string())?
    };
    serde_json::from_str(&text).with_context(|| format!("scene {}", path.display()))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn run(command: Command) -> Result<Value> {
    match command {
        Command::Adapters => {
            let list = |api| match adapters(api) {
                Ok(names) => json!(names),
                Err(e) => json!({ "error": e.to_string() }),
            };
            Ok(json!({ "vulkan": list(Api::Vulkan), "d3d11": list(Api::Direct3d11) }))
        }
        Command::Scene => Ok(serde_json::to_value(Scene::default())?),
        Command::Render {
            scene,
            out,
            api,
            adapter,
            game,
            frames,
            step,
            validation,
            anisotropy,
        } => {
            let scene = read_scene(&scene)?;
            let start = Instant::now();
            let library = Library::open(&game, &scene.module)?;
            let loading = milliseconds(start);

            let start = Instant::now();
            let mut renderer = Renderer::new(&DeviceOptions {
                api: api.into(),
                adapter: match adapter {
                    None => AdapterChoice::Default,
                    Some(name) if name == "software" => AdapterChoice::Software,
                    Some(name) => AdapterChoice::Named(name),
                },
                validation,
                anisotropy,
            })?;
            let device = milliseconds(start);

            let start = Instant::now();
            let stage = Stage::new(&mut renderer, &library, &scene)?;
            let target = renderer.create_target(&TargetDesc {
                size: scene.size,
                format: TargetFormat::Rgba8,
                shared: false,
            })?;
            let uploading = milliseconds(start);

            let mut cpu = vec![];
            let mut gpu = vec![];
            let mut gpu_passes: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
            let start = Instant::now();
            let time = |frame: u32| scene.time - (frames - 1 - frame) as f32 * step;
            let mut render = |frame: u32| {
                let before = frame.checked_sub(1).map(time);
                let report = stage.render(&mut renderer, target, frame, time(frame), before)?;
                cpu.push(report.cpu.as_secs_f64() * 1000.0);
                let times = renderer.gpu_times();
                gpu.push(times.iter().map(|&(_, milliseconds)| f64::from(milliseconds)).sum());
                for &(pass, milliseconds) in times {
                    gpu_passes.entry(pass).or_default().push(f64::from(milliseconds));
                }
                Ok::<_, anyhow::Error>(report)
            };
            let mut report = render(0)?;
            for frame in 1..frames {
                report = render(frame)?;
            }
            renderer.wait()?;
            let drawing = milliseconds(start) / f64::from(frames);
            let gpu_passes: BTreeMap<_, _> =
                gpu_passes.into_iter().map(|(pass, times)| (pass, median(times))).collect();
            let picture = Picture::new(scene.size, &renderer.read(target)?)?;
            picture.save(&out)?;

            let adapter = renderer.adapter().clone();
            let passes: Vec<_> = report
                .passes
                .iter()
                .map(|p| json!({ "name": p.name, "calls": p.calls, "triangles": p.triangles }))
                .collect();
            Ok(json!({
                "out": out,
                "size": scene.size,
                "adapter": {
                    "name": adapter.name,
                    "version": adapter.version,
                    "driver": adapter.driver,
                    "luid": adapter.luid.map(|l| format!("{l:#x}")),
                    "validation": adapter.validation,
                    "ray_query": adapter.capabilities.ray_query,
                    "mesh_shader": adapter.capabilities.mesh_shader,
                    "draw_indirect_count": adapter.capabilities.draw_indirect_count,
                },
                "draws": report.draws,
                "visible": report.visible,
                "joints": report.joints,
                "passes": passes,
                "milliseconds": {
                    "read_game": loading,
                    "open_device": device,
                    "upload": uploading,
                    "frame": drawing,
                    "frame_cpu": median(cpu),
                    "gpu": median(gpu),
                    "gpu_passes": gpu_passes,
                },
                "warnings": library.warnings,
                "validation_messages": renderer.messages(),
            }))
        }
        Command::Pose { scene, game } => {
            let scene = read_scene(&scene)?;
            let library = Library::open(&game, &scene.module)?;
            let mut people = vec![];
            for person in &scene.people {
                let figure = Figure::new(&library, person)?;
                let pose = figure.pose(scene.time);
                let rows = |m: &glam::Affine3A| wse3_render::Affine::from(*m).0;
                let bones = figure.skeleton.bones.iter().map(|b| &b.name);
                people.push(json!({
                    "skeleton": figure.skeleton.name,
                    "bones": bones.collect::<Vec<_>>(),
                    "world": pose.world.iter().map(rows).collect::<Vec<_>>(),
                    "joints": pose.joints.iter().map(rows).collect::<Vec<_>>(),
                }));
            }
            Ok(json!({ "people": people }))
        }
        Command::Compare { first, second, diff } => {
            let (a, b) = (Picture::load(&first)?, Picture::load(&second)?);
            // The top left corner of a scene shows its background.
            let background = a.pixels.first().copied().unwrap_or_default();
            let (difference, picture) = a.compare(&b, background)?;
            if let Some(path) = diff {
                picture.save(&path)?;
            }
            Ok(serde_json::to_value(difference)?)
        }
    }
}

fn main() -> ExitCode {
    match run(Arguments::parse().command) {
        Ok(value) => {
            println!("{value:#}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{:#}", json!({ "error": format!("{e:#}") }));
            ExitCode::FAILURE
        }
    }
}
