//! Looks at a figure, checks how it moves, and films it without a window.
//!
//! ```text
//! act look <model>
//! act check <graph.lua>
//! act film <graph.lua> <folder, or picture.png> [--do "<second> <what>, …"] [--crowd <how many>]
//!          [--from <second>] [--to <second>] [--every <steps>] [--columns <pictures>]
//!          [--size <width>x<height>] [--stairs] [--slope] [--side] [--direct3d]
//! ```
//!
//! `--language en` or `--language zh` chooses the language, which is otherwise that of the system.

mod draw;
mod story;

use draw::Painter;
use glam::Vec3;
use openwarband_motion::{Error, Figure, Graph, STEP, Told};
use openwarband_words::{Language, Words, say};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use story::{Ground, Story};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Options {
    out: PathBuf,
    crowd: usize,
    script: Option<String>,
    from: f32,
    to: Option<f32>,
    every: Option<usize>,
    columns: usize,
    size: [u32; 2],
    api: openwarband_render::Api,
    ground: Ground,
    side: bool,
}

fn usage() -> Words {
    say!(
        "act look <model>\nact check <graph.lua>\nact film <graph.lua> <folder, or picture.png> \
         [--do \"0.5 speed 1.4, 3 attack, 5 struck back 0.8\"] [--crowd 6] [--from 0] [--to 10] \
         [--every 2] [--columns 6] [--size 960x540] [--stairs] [--slope] [--side] [--direct3d]\nall: [--language en|zh]",
        "act look <模型>\nact check <动画图.lua>\nact film <动画图.lua> <文件夹，或 图片.png> \
         [--do \"0.5 speed 1.4, 3 attack, 5 struck back 0.8\"] [--crowd 6] [--from 0] [--to 10] \
         [--every 2] [--columns 6] [--size 960x540] [--stairs] [--slope] [--side] [--direct3d]\n都可以加：[--language en|zh]"
    )
}

fn main() -> std::process::ExitCode {
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let at = words.iter().position(|word| word == "--language");
    let named = at.map(|at| words.drain(at..(at + 2).min(words.len())).nth(1).unwrap_or_default());
    named.map_or_else(Language::of_the_system, |name| Language::named(&name)).speak();
    match run(&words) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(words: &[String]) -> Result<()> {
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["look", model] => look(&Figure::open(Path::new(model))?),
        ["check", graph] => {
            let (figure, graph) = open(Path::new(graph))?;
            let (states, rules) = (graph.states.len(), graph.rules.len());
            let movements = figure.movements.len();
            println!(
                "{}",
                say!(
                    "good: {states} states and {rules} rules, {movements} movements in the model",
                    "没有问题：{states} 个状态，{rules} 条规则，模型里有 {movements} 个动作"
                )
            );
        }
        ["film", graph, out, ..] => film(Path::new(graph), &options(out, &words[3..])?)?,
        _ => return Err(usage().into()),
    }
    Ok(())
}

fn options(out: &str, words: &[String]) -> Result<Options> {
    let mut found = Options {
        out: out.into(),
        crowd: 0,
        script: None,
        from: 0.0,
        to: None,
        every: None,
        columns: 6,
        size: [960, 540],
        api: openwarband_render::Api::Vulkan,
        ground: Ground::Level,
        side: false,
    };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--direct3d" => found.api = openwarband_render::Api::Direct3d11,
            "--stairs" => found.ground = Ground::Stairs,
            "--slope" => found.ground = Ground::Slope,
            "--side" => found.side = true,
            _ => valued(&mut found, word, words.next().ok_or_else(usage)?)?,
        }
    }
    Ok(found)
}

/// Takes one option that has a value.
fn valued(found: &mut Options, word: &str, value: &str) -> Result<()> {
    let wrong = || say!("{word} cannot be {value}", "{word} 不能是 {value}");
    match word {
        "--do" => found.script = Some(value.to_owned()),
        "--crowd" => found.crowd = value.parse::<usize>().map_err(|_| wrong())?.min(60),
        "--from" => found.from = value.parse::<f32>().map_err(|_| wrong())?,
        "--to" => found.to = Some(value.parse::<f32>().map_err(|_| wrong())?),
        "--every" => found.every = Some(value.parse::<usize>().map_err(|_| wrong())?.max(1)),
        "--columns" => found.columns = value.parse::<usize>().map_err(|_| wrong())?.max(1),
        "--size" => {
            let sides = value.split_once('x').ok_or_else(wrong)?;
            let side = |text: &str| text.parse::<u32>().ok().filter(|n| (16..8192).contains(n));
            let sides = side(sides.0).zip(side(sides.1)).ok_or_else(wrong)?;
            found.size = [sides.0, sides.1];
        }
        _ => return Err(usage().into()),
    }
    Ok(())
}

/// The figure and the graph of a file. The graph names its model, seen from its own folder.
fn open(path: &Path) -> Result<(Arc<Figure>, Arc<Graph>)> {
    let name = path.display().to_string();
    let text =
        std::fs::read_to_string(path).map_err(|error| Words::same(format!("{name}: {error}")))?;
    let model = Graph::model(&text).map_err(|p| Error::Graph(vec![p.in_file(name.clone())]))?;
    let model = model.ok_or_else(|| {
        say!(
            "{name}: the graph names no model. Write `model = \"man.glb\"`.",
            "{name}：动画图没有写模型。加一行 `model = \"man.glb\"`。"
        )
    })?;
    let figure = Figure::open(&path.with_file_name(model))?;
    let graph = Graph::read(&text, &name, &figure).map_err(Error::Graph)?;
    Ok((Arc::new(figure), Arc::new(graph)))
}

/// What the engine finds in a model.
fn look(figure: &Figure) {
    let (height, bones) = (figure.height, figure.bones.len());
    let name = |bone: usize| figure.bones[bone].name.as_str();
    println!("{}", say!("{height:.2} m high, {bones} bones", "高 {height:.2} 米，{bones} 根骨头"));
    let hips = name(figure.hips);
    println!("{}", say!("hips: {hips}", "髋部：{hips}"));
    for leg in &figure.legs {
        let [thigh, shin, foot, ball] = [leg.thigh, leg.shin, leg.foot, leg.ball].map(name);
        let side = if leg.left { say!("left", "左") } else { say!("right", "右") };
        println!(
            "{}",
            say!(
                "{side} leg: {thigh}, {shin}, {foot}, {ball}",
                "{side}腿：{thigh}、{shin}、{foot}、{ball}",
                side = side
            )
        );
    }
    if figure.legs.is_empty() {
        println!(
            "{}",
            say!(
                "no legs found, so no feet are held on the ground",
                "没有认出腿，所以脚不会踩住地面"
            )
        );
    }
    let parts = figure.physique().parts.len();
    println!(
        "{}",
        say!("{parts} solid parts when physics moves it", "交给物理时有 {parts} 个硬的部分")
    );
    println!();
    for movement in &figure.movements {
        let (name, length, speed) = (&movement.name, movement.length, movement.speed);
        let ends =
            if movement.loops { say!("goes on", "循环") } else { say!("ends", "放一次") };
        let walks = if speed > 0.0 { format!("{speed:.2} m/s") } else { String::new() };
        let counts: Vec<String> =
            movement.at.iter().map(|[from, until]| format!("{from:.2}–{until:.2} s")).collect();
        let counts = counts.join(", ");
        let counts = match counts.is_empty() {
            true => Words::default(),
            false => say!("a blow counts at {counts}", "{counts} 之间算打中"),
        };
        let ends = wide(&ends.to_string(), 8);
        println!("{}", format!("{name:16} {length:5.2} s  {ends} {walks:9} {counts}").trim_end());
    }
    for note in &figure.notes {
        println!("{}", say!("\nnote: {note}", "\n提示：{note}", note = *note));
    }
}

/// A text with spaces up to a width. Chinese letters are as wide as two others.
fn wide(text: &str, width: usize) -> String {
    let taken: usize = text.chars().map(|c| if c < '\u{2e80}' { 1 } else { 2 }).sum();
    text.to_owned() + &" ".repeat(width.saturating_sub(taken))
}

fn film(path: &Path, options: &Options) -> Result<()> {
    let (figure, graph) = open(path)?;
    let mut story = match &options.script {
        Some(script) => Story::told(&figure, &graph, script, options.ground)?,
        None => Story::crowd(&figure, &graph, if options.crowd > 0 { options.crowd } else { 6 }),
    };
    let sheet = options.out.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("png"));
    let every = options.every.unwrap_or(if sheet { 15 } else { 2 });
    let to = options.to.unwrap_or(story.lasts);
    if !(0.0..=600.0).contains(&to) || !options.from.is_finite() {
        return Err(say!("a film lasts up to 600 s", "最长拍 600 秒").into());
    }
    let mut painter = Painter::new(options.size, options.api)?;
    for (corners, color) in &story.still {
        painter.add_still(corners, *color)?;
    }
    if !sheet {
        std::fs::create_dir_all(&options.out)?;
    }
    let mut pictures = vec![];
    let mut count = 0;
    for step in 0..=(to / STEP).round() as usize {
        story.step();
        if (step as f32 * STEP) < options.from || step % every != 0 {
            continue;
        }
        painter.start();
        for (n, id) in story.people.iter().enumerate() {
            let Some(person) = story.world.person(*id) else { continue };
            painter.person(&figure, person.bones(), Story::color(n))?;
        }
        let (eye, at) = story.camera(options.side);
        let picture = painter.picture(eye, at, 40.0)?;
        if sheet {
            pictures.push(picture);
        } else {
            write(&options.out.join(format!("{count:04}.png")), options.size, &picture)?;
        }
        count += 1;
    }
    if sheet {
        let (size, whole) = beside_each_other(&pictures, options.columns, options.size);
        write(&options.out, size, &whole)?;
    }
    let out = options.out.display();
    println!("{}", say!("{count} pictures in {out}", "{count} 张图，写在 {out}"));
    Ok(())
}

/// Pictures of one size as a single one, in rows.
fn beside_each_other(pictures: &[Vec<u8>], columns: usize, size: [u32; 2]) -> ([u32; 2], Vec<u8>) {
    let columns = columns.min(pictures.len()).max(1);
    let rows = pictures.len().div_ceil(columns);
    let [width, height] = size.map(|side| side as usize);
    let mut whole = vec![0u8; width * columns * height * rows * 4];
    for (n, picture) in pictures.iter().enumerate() {
        let (left, top) = (n % columns * width, n / columns * height);
        for y in 0..height {
            let to = ((top + y) * width * columns + left) * 4;
            whole[to..to + width * 4].copy_from_slice(&picture[y * width * 4..][..width * 4]);
        }
    }
    ([(width * columns) as u32, (height * rows) as u32], whole)
}

fn write(path: &Path, size: [u32; 2], picture: &[u8]) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(picture)?;
    Ok(())
}

/// The six sides of a box.
fn block(low: Vec3, high: Vec3) -> Vec<Vec3> {
    let mut out = vec![];
    for axis in 0..3 {
        let (u, v) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
        let size = high - low;
        let (u, v) = (u * size, v * size);
        for (start, u, v) in [(low, v, u), (low + Vec3::AXES[axis] * size, u, v)] {
            out.extend([start, start + u, start + u + v, start, start + u + v, start + v]);
        }
    }
    out
}

/// What a blow tells: which way it pushes, and how many metres.
fn blow(way: Vec3, push: f32, number: u64) -> Told {
    Told { dx: way.x, dy: way.y, push, height: 1.2, blow: Some(number), ..Told::default() }
}
