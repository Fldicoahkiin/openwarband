//! `openwarband`: draws scenes without a window. Every command answers with JSON on standard output.

mod layers;

use anyhow::{Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use layers::Layers;
use openwarband::{
    Fire, day, packing,
    picture::Picture,
    resources::Pace,
    scene::{Army, Place, Scene},
    stage::{Clips, Content, Figure, Stage},
    tour::{self, Plan},
    visuals,
};
use openwarband_assets::Library;
use openwarband_module::modules;
use openwarband_remaster::{Pack, Packs};
use openwarband_render::{
    AdapterChoice, Api, DeviceOptions, Light, LightKind, Renderer, TargetDesc, TargetFormat,
    adapters,
};
use openwarband_table::{By, Given, Parameters};
use openwarband_version::VERSION;
use openwarband_words::arguments;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Read,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(about = "Draws Warband scenes without a window and answers in JSON", version = VERSION)]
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
        #[command(flatten)]
        drawing: Drawing,
    },
    /// Draw a place of the game in the light of the hour
    Place {
        /// Name in scenes.txt, such as scn_village_1
        name: String,
        #[arg(long, default_value = "Native")]
        module: String,
        #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u32).range(0..24))]
        hour: u32,
        /// From 0 for a clear sky to 100
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u32).range(0..=100))]
        clouds: u32,
        /// From 0 for clear air to 100
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u32).range(0..=100))]
        haze: u32,
        /// How much grass grows, compared with the game
        #[arg(long, default_value_t = 1.0)]
        grass: f32,
        /// Soldiers of the module to put there, in their own gear
        #[arg(long, default_value_t = 0)]
        soldiers: u32,
        /// X,Y of the middle of the soldiers instead of the first entry point
        #[arg(long, value_parser = pair, requires = "soldiers")]
        soldiers_at: Option<[f32; 2]>,
        /// Entry point to stand at
        #[arg(long, default_value_t = 0)]
        entry: u32,
        /// Metres of the eye above the entry point
        #[arg(long, default_value_t = 2.2)]
        above: f32,
        /// Place of the eye as X,Y,Z instead of an entry point
        #[arg(long, value_parser = triple, requires = "toward")]
        eye: Option<[f32; 3]>,
        /// Direction from the eye as X,Y,Z
        #[arg(long, value_parser = triple, requires = "eye", allow_hyphen_values = true)]
        toward: Option<[f32; 3]>,
        /// Vertical field of view in degrees
        #[arg(long, default_value_t = 60.0)]
        fov: f32,
        /// Width and height as X,Y
        #[arg(long, default_value = "1920,1080", value_parser = size)]
        size: [u32; 2],
        /// JSON file with fields of a scene to use in place of those of the place
        #[arg(long)]
        with: Option<PathBuf>,
        /// Print the scene as JSON instead of drawing it
        #[arg(long)]
        print: bool,
        #[command(flatten)]
        drawing: Drawing,
    },
    /// Load every place of a module, one after the other, and list what they lack
    Tour {
        #[arg(long, default_value = "Native")]
        module: String,
        /// Only places whose name contains this
        #[arg(long, default_value = "")]
        only: String,
        /// How often to go through them all
        #[arg(long, default_value_t = 1)]
        rounds: u32,
        /// Width and height as X,Y
        #[arg(long, default_value = "960,540", value_parser = size)]
        size: [u32; 2],
        /// Folder for a picture of each place
        #[arg(long)]
        pictures: Option<PathBuf>,
        #[command(flatten)]
        device: Device,
    },
    /// Print the joint matrices of a scene's people, as sent to the graphics card
    Pose {
        /// JSON file, or - for standard input
        scene: PathBuf,
        #[arg(long, env = "OPENWARBAND_GAME")]
        game: PathBuf,
    },
    /// List the modules in the folder of the game and those that Steam has loaded from the Workshop
    Modules {
        /// Folder of the game, with Modules in it
        #[arg(long, env = "OPENWARBAND_GAME")]
        game: PathBuf,
    },
    /// List the plugins that lie over a module, say who has changed what, and choose others
    Layers(Layers),
    /// Look over a remaster, or make it ready for players
    Remaster {
        #[command(subcommand)]
        what: Remaster,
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

#[derive(Subcommand)]
enum Remaster {
    /// Read every file of a remaster and say what is wrong with it
    Check {
        /// The folder with `remaster` in it
        folder: PathBuf,
        /// Folder with CommonRes, Textures and Modules, to compare names and sizes with the original
        #[arg(long, env = "OPENWARBAND_GAME")]
        game: Option<PathBuf>,
        #[arg(long, default_value = "Native")]
        module: String,
    },
    /// Write a remaster with compressed textures, which load at once and take a quarter of the memory
    Pack {
        /// The folder with `remaster` in it
        folder: PathBuf,
        /// A new folder for the result
        out: PathBuf,
        /// The longest side of a texture, in pixels
        #[arg(long, default_value = "2048", value_parser = ["1024", "2048", "4096"])]
        size: String,
    },
}

#[derive(Args)]
struct Device {
    #[arg(long, value_enum, default_value = "vulkan")]
    api: ApiName,
    /// Part of the graphics card's name, or "software" for Direct3D 11 without one
    #[arg(long)]
    adapter: Option<String>,
    /// Folder with CommonRes, Textures and Modules
    #[arg(long, env = "OPENWARBAND_GAME")]
    game: PathBuf,
    /// Turn on the API's validation layer, if it is installed
    #[arg(long)]
    validation: bool,
    /// Anisotropic filtering of textures, from 1 for none to 16
    #[arg(long, default_value_t = 16)]
    anisotropy: u8,
    /// Draw the same picture in every run, to the last bit, even the first time that Direct3D 11 gets
    /// to see the shaders. The calling thread takes longer
    #[arg(long)]
    steady: bool,
}

impl Device {
    fn open(&self) -> Result<Renderer> {
        let adapter = match &self.adapter {
            None => AdapterChoice::Default,
            Some(name) if name.eq_ignore_ascii_case("software") => AdapterChoice::Software,
            Some(name) => AdapterChoice::Named(name.clone()),
        };
        Ok(Renderer::new(&DeviceOptions {
            api: self.api.into(),
            adapter,
            validation: self.validation,
            anisotropy: self.anisotropy,
            steady: self.steady,
        })?)
    }
}

#[derive(Args)]
struct Drawing {
    #[arg(long)]
    out: PathBuf,
    #[command(flatten)]
    device: Device,
    /// Frames to draw, of which the last is kept. Temporal antialiasing settles over 16
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..))]
    frames: u32,
    /// Seconds from one frame to the next
    #[arg(long, default_value_t = 0.0)]
    step: f32,
    /// Also write the depth of every pixel to this file, as 32-bit floats from the top left: 1 is as
    /// near as can be, and 0 far away
    #[arg(long)]
    depth: Option<PathBuf>,
    /// Milliseconds of each frame for uploads while the scene loads
    #[arg(long, default_value_t = 4.0)]
    upload: f64,
    /// Folder of a pack of visuals
    #[arg(long)]
    visuals: Option<PathBuf>,
    /// Folder of a remaster, whose models and textures take the place of those of the game. Of several, the last one
    /// that has something counts
    #[arg(long)]
    remaster: Vec<PathBuf>,
    /// One of its presets, in place of the first
    #[arg(long, requires = "visuals")]
    preset: Option<String>,
    /// Another value for a parameter of the engine or of the pack, such as `lamps.shadows=4`
    #[arg(long, value_parser = given)]
    set: Vec<(String, Given)>,
}

/// `name=2`, `name=true`
fn given(text: &str) -> Result<(String, Given), String> {
    let (name, value) = text.split_once('=').ok_or("write name=value")?;
    let value = match value.trim() {
        "true" | "on" => Given::Flag(true),
        "false" | "off" => Given::Flag(false),
        number => Given::Number(number.parse().map_err(|_| format!("{number} is no number"))?),
    };
    Ok((name.trim().to_owned(), value))
}

/// The packs with models and textures that somebody has asked for.
fn packs(drawing: &Drawing) -> Result<Packs> {
    let mut parameters = Parameters::of(&visuals::PARAMETERS);
    for (name, value) in drawing.set.iter().filter(|(name, _)| name.starts_with("remaster.")) {
        parameters.set(By::Player, name, *value).map_err(anyhow::Error::new)?;
    }
    let open = |folder: &PathBuf| {
        let pack = Pack::open(folder);
        pack.map(Arc::new).with_context(|| format!("{} is no remaster", folder.display()))
    };
    let packs = drawing.remaster.iter().map(open).collect::<Result<Vec<_>>>()?;
    for problem in packs.iter().flat_map(|pack| &pack.problems) {
        eprintln!("{problem}");
    }
    Ok(Packs::new(packs).chosen(&parameters))
}

/// Gives a stage the pack of visuals that somebody has asked for, with its values for the scene.
fn dress(renderer: &mut Renderer, stage: &mut Stage, drawing: &Drawing) -> Result<()> {
    let mut parameters = Parameters::of(&visuals::PARAMETERS);
    let read = drawing.visuals.as_ref().map(|folder| {
        let read = visuals::read(folder, renderer.adapter().api)?;
        let presets = &read.0.presets;
        let preset = drawing.preset.as_ref().map_or(Ok(0), |id| {
            presets.iter().position(|preset| preset.id == *id).with_context(|| {
                let ids: Vec<_> = presets.iter().map(|preset| &*preset.id).collect();
                format!("there is no preset {id}, but {}", ids.join(", "))
            })
        })?;
        parameters.renew(visuals::PREFIX, visuals::parameters(&read.0, preset));
        anyhow::Ok((folder, read))
    });
    let read = read.transpose()?;
    for (name, value) in &drawing.set {
        parameters.set(By::Player, name, *value).map_err(anyhow::Error::new)?;
    }
    if let Some((folder, read)) = read {
        let name = stage.scene.place.as_ref().map_or("", |place| &place.scene);
        let preset = read.0.presets.get(parameters.value(visuals::PRESET) as usize);
        for wrong in preset.map_or(vec![], |p| visuals::choose(p, name, &mut parameters)) {
            eprintln!("{wrong}");
        }
        stage.visuals.put(renderer, folder, read)?;
    } else if parameters.value(visuals::SHOWS) > 0.0 {
        let read = visuals::read_views(renderer.adapter().api)?;
        stage.visuals.put(renderer, std::path::Path::new(""), read)?;
    }
    stage.follow(&parameters);
    if stage.visuals.any() {
        renderer.prepare_visuals(visuals::on_threads)?;
    }
    Ok(())
}

fn numbers<T: std::str::FromStr, const N: usize>(text: &str) -> Result<[T; N], String> {
    let numbers: Option<Vec<T>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    let numbers = numbers.and_then(|n| n.try_into().ok());
    numbers.ok_or_else(|| format!("{N} numbers with commas between them"))
}

fn triple(text: &str) -> Result<[f32; 3], String> {
    numbers(text)
}

fn pair(text: &str) -> Result<[f32; 2], String> {
    numbers(text)
}

fn size(text: &str) -> Result<[u32; 2], String> {
    numbers(text)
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

/// Puts the fields of one JSON object in place of those of another, and does the same with objects in
/// them.
fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (field, value) in from {
                merge(into.entry(field).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from,
    }
}

/// Draws a scene and says what came of it.
fn draw(scene: &Scene, library: &Library, loading: f64, drawing: Drawing) -> Result<Value> {
    let start = Instant::now();
    let mut renderer = drawing.device.open()?;
    let device = milliseconds(start);

    let start = Instant::now();
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc)?;
    let blank = openwarband_render::Frame::new(scene.camera());
    let per_frame = Duration::try_from_secs_f64(drawing.upload / 1000.0).context("--upload")?;
    let pace = Pace { per_frame };
    let content = Content::with(library, packs(&drawing)?, scene)?;
    let mut stage = Stage::load(&mut renderer, content, scene, pace, |renderer, _| {
        renderer.render(target, &blank)?;
        Ok(())
    })?;
    let uploading = milliseconds(start);
    let start = Instant::now();
    dress(&mut renderer, &mut stage, &drawing)?;
    let preparing = milliseconds(start);
    let Drawing { out, frames, step, depth, .. } = drawing;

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
        // Some passes have several steps of the same name.
        let mut whole: BTreeMap<&str, f64> = BTreeMap::new();
        for &(pass, milliseconds) in times {
            *whole.entry(pass).or_default() += f64::from(milliseconds);
        }
        for (pass, milliseconds) in whole {
            gpu_passes.entry(pass).or_default().push(milliseconds);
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
    if let Some(path) = depth {
        let depths = renderer.read_layer(target, openwarband_render::Layer::Depth)?;
        std::fs::write(&path, depths).with_context(|| path.display().to_string())?;
    }

    let adapter = renderer.adapter().clone();
    let pass = |p: &openwarband_render::PassReport| json!({ "name": p.name, "calls": p.calls, "triangles": p.triangles });
    let lamp =
        |light: &Light| json!({ "place": light.place, "color": light.color, "range": light.range });
    let fire = |fire: &Fire| {
        let [source, place, light] = [fire.source, fire.place, fire.light].map(|v| v.to_array());
        json!({ "prop": &*fire.prop, "source": source, "place": place, "light": light })
    };
    let content = stage.content();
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
        "place": content.place.as_ref().map(|place| &place.report),
        "lamps": stage.lights().iter().filter(|light| light.kind == LightKind::Point).map(lamp)
            .collect::<Vec<_>>(),
        "fires": stage.fires().iter().map(fire).collect::<Vec<_>>(),
        "missing": content.catalog.missing,
        "loaded": stage.load_report(),
        "draws": report.draws,
        "visible": report.visible,
        "culled": renderer.culled().map(|culled| json!({
            "tested": culled.tested,
            "drawn": culled.drawn,
            "triangles": culled.triangles,
        })),
        "joints": report.joints,
        "passes": report.passes.iter().map(pass).collect::<Vec<_>>(),
        "milliseconds": {
            "read_game": loading,
            "open_device": device,
            "load": uploading,
            "prepare_visuals": preparing,
            "frame": drawing,
            "frame_cpu": median(cpu),
            "gpu": median(gpu),
            "gpu_passes": gpu_passes,
        },
        "warnings": library.warnings,
        "validation_messages": renderer.messages(),
    }))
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
        Command::Render { scene, drawing } => {
            let scene = read_scene(&scene)?;
            let start = Instant::now();
            let library = Library::open(&drawing.device.game, &scene.module)?;
            draw(&scene, &library, milliseconds(start), drawing)
        }
        Command::Place {
            name,
            module,
            hour,
            clouds,
            haze,
            grass,
            soldiers,
            soldiers_at,
            entry,
            above,
            eye,
            toward,
            fov,
            size,
            with,
            print,
            drawing,
        } => {
            let start = Instant::now();
            let library = Library::open(&drawing.device.game, &module)?;
            let loading = milliseconds(start);
            let place = Place { scene: name, hour, clouds, haze, grass, ..Default::default() };
            let mut scene = day::visit(&library, place, size)?;
            scene.module = module;
            scene.camera.fov = fov;
            scene.army = (soldiers > 0).then(|| Army {
                soldiers,
                position: soldiers_at,
                ..Default::default()
            });
            if let Some(path) = with {
                let text = std::fs::read_to_string(&path);
                let text = text.with_context(|| path.display().to_string())?;
                let mut merged = serde_json::to_value(&scene)?;
                merge(&mut merged, serde_json::from_str(&text)?);
                scene = serde_json::from_value(merged)?;
            }
            match (eye, toward) {
                (Some(eye), Some(toward)) => scene.camera.look(eye, toward),
                _ => day::stand(&mut scene, &library, entry, above)?,
            }
            if print {
                return Ok(serde_json::to_value(&scene)?);
            }
            draw(&scene, &library, loading, drawing)
        }
        Command::Tour { module, only, rounds, size, pictures, device } => {
            let library = Library::open(&device.game, &module)?;
            let mut renderer = device.open()?;
            if let Some(folder) = &pictures {
                std::fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
            }
            let plan = Plan { only, rounds, size, pictures };
            let tour = tour::tour(&mut renderer, &library, &plan, |stop| {
                eprintln!("{} {}", stop.scene, stop.error.as_deref().unwrap_or("ok"));
            });
            Ok(serde_json::to_value(&tour)?)
        }
        Command::Pose { scene, game } => {
            let scene = read_scene(&scene)?;
            let library = Library::open(&game, &scene.module)?;
            let mut people = vec![];
            for person in &scene.people {
                let figure = Figure::new(&library, &mut Clips::new(), person)?;
                let world = figure.pose(scene.time);
                let rows = |m: &glam::Affine3A| openwarband_render::Affine::from(*m).0;
                let bones = figure.skeleton.bones.iter().map(|b| &b.name);
                people.push(json!({
                    "skeleton": figure.skeleton.name,
                    "bones": bones.collect::<Vec<_>>(),
                    "world": world.iter().map(rows).collect::<Vec<_>>(),
                    "joints": figure.skeleton.joints(&world).map(|own| rows(&own)).collect::<Vec<_>>(),
                }));
            }
            Ok(json!({ "people": people }))
        }
        Command::Modules { game } => Ok(json!({ "modules": modules(&game) })),
        Command::Layers(layers) => layers.run(),
        Command::Remaster { what: Remaster::Check { folder, game, module } } => {
            let library = game.map(|game| Library::open(&game, &module)).transpose()?;
            packing::check(&folder, library.as_ref())
        }
        Command::Remaster { what: Remaster::Pack { folder, out, size } } => {
            packing::pack(&folder, &out, size.parse()?, |line| eprintln!("{line}"))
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
    let run = || {
        let given = arguments::from_files(std::env::args_os()).map_err(anyhow::Error::msg)?;
        let matches = arguments::with_file(Arguments::command()).get_matches_from(given);
        run(Arguments::from_arg_matches(&matches)?.command)
    };
    match run() {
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
