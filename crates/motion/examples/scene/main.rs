//! Plays a short scene without a window and writes its pictures: a soldier walks up, strikes, is
//! struck, is thrown at a wall, and gets up again.
//!
//! scene <model.glb> <graph.lua> <folder> [--every <steps>] [--size <width>x<height>]
//!       [--sheet <columns>] [--from <second>] [--to <second>] [--direct3d]

mod draw;

use draw::Painter;
use glam::Vec3;
use std::{path::PathBuf, sync::Arc};
use wse3_motion::{Figure, Graph, Person, PersonId, STEP, Told, World};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Options {
    model: PathBuf,
    graph: PathBuf,
    out: PathBuf,
    every: usize,
    size: [u32; 2],
    sheet: Option<usize>,
    from: f32,
    to: f32,
    api: wse3_render::Api,
}

fn options() -> Result<Options> {
    let mut rest = std::env::args().skip(1);
    let mut next = || rest.next().ok_or("an argument is missing");
    let mut out = Options {
        model: next()?.into(),
        graph: next()?.into(),
        out: next()?.into(),
        every: 2,
        size: [960, 540],
        sheet: None,
        from: 0.0,
        to: 14.5,
        api: wse3_render::Api::Vulkan,
    };
    while let Ok(word) = next() {
        match word.as_str() {
            "--every" => out.every = next()?.parse::<usize>()?.max(1),
            "--size" => {
                let size = next()?;
                let (width, height) = size.split_once('x').ok_or("sizes look like 960x540")?;
                out.size = [width.parse()?, height.parse()?];
            }
            "--sheet" => out.sheet = Some(next()?.parse::<usize>()?.max(1)),
            "--from" => out.from = next()?.parse()?,
            "--to" => out.to = next()?.parse()?,
            "--direct3d" => out.api = wse3_render::Api::Direct3d11,
            other => return Err(format!("unknown argument {other}").into()),
        }
    }
    Ok(out)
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

/// What happens at which second.
fn act(person: &mut Person, time: f32) {
    let at = |second: f32| (time - second).abs() < STEP * 0.5;
    if at(0.5) {
        person.set("speed", 1.4);
    }
    if at(2.0) {
        person.set("speed", 3.2);
    }
    if at(3.0) {
        person.send("attack", Told::default());
    }
    if at(3.7) {
        person.set("speed", 0.0);
    }
    if at(4.6) {
        person.send("attack", Told::default());
    }
    if at(6.0) {
        person.send("struck", Told { x: 0.3, y: -1.0, push: 1.0, height: 1.4, blow: Some(1) });
    }
    if at(7.4) {
        person.send("struck", Told { x: 0.2, y: 1.0, push: 9.0, height: 1.2, blow: Some(2) });
    }
}

fn main() -> Result<()> {
    let options = options()?;
    std::fs::create_dir_all(&options.out)?;
    let figure = Arc::new(Figure::open(&options.model)?);
    let text = std::fs::read_to_string(&options.graph)?;
    let name = options.graph.display().to_string();
    let graph = Graph::read(&text, &name, &figure).map_err(wse3_motion::Error::Graph)?;
    let mut world = World::new();
    let mut painter = Painter::new(options.size, options.api)?;
    let ground = block(Vec3::new(-20.0, -20.0, -0.5), Vec3::new(20.0, 20.0, 0.0));
    let wall = block(Vec3::new(-4.0, 11.5, 0.0), Vec3::new(4.0, 12.0, 3.0));
    for (corners, color) in [(&ground, [0.34, 0.33, 0.30]), (&wall, [0.45, 0.40, 0.34])] {
        world.add_solid(corners).ok_or("no triangles")?;
        painter.add_still(corners, color)?;
    }
    // Lines across the way, one metre apart, show whether feet slide.
    for n in -4..12 {
        let y = n as f32;
        let line = block(Vec3::new(-1.5, y - 0.01, 0.0), Vec3::new(1.5, y + 0.01, 0.002));
        painter.add_still(&line, [0.75, 0.72, 0.62])?;
    }
    let id: PersonId = world.add(Person::new(figure.clone(), Arc::new(graph), Vec3::ZERO, 0.0));
    let steps = (options.to / STEP).round() as usize;
    let mut pictures = vec![];
    let mut state = String::new();
    let mut look = Vec3::new(0.0, 0.0, 0.9);
    for step in 0..=steps {
        let time = step as f32 * STEP;
        let person = world.person_mut(id).ok_or("nobody is there")?;
        act(person, time);
        world.step();
        let person = world.person(id).ok_or("nobody is there")?;
        if person.state() != state {
            state = person.state().to_owned();
            println!("{time:6.2} s  {state:10} at {:.2} m", person.root.at.y);
        }
        let hips = person.bones()[figure.hips].at;
        look += (Vec3::new(hips.x * 0.6, hips.y, 0.85) - look) * 0.12;
        if time < options.from || step % options.every != 0 {
            continue;
        }
        painter.start();
        painter.person(&figure, person.bones(), [1.0; 3])?;
        let eye = look + Vec3::new(5.2, -1.4, 1.1);
        let picture = painter.picture(eye, look, 34.0)?;
        if options.sheet.is_none() {
            let path = options.out.join(format!("{:04}.png", pictures.len()));
            write(&path, options.size, &picture)?;
            pictures.push(vec![]);
        } else {
            pictures.push(picture);
        }
    }
    if let Some(columns) = options.sheet {
        let rows = pictures.len().div_ceil(columns);
        let [width, height] = options.size.map(|side| side as usize);
        let mut sheet = vec![0u8; width * columns * height * rows * 4];
        for (n, picture) in pictures.iter().enumerate() {
            let (left, top) = (n % columns * width, n / columns * height);
            for y in 0..height {
                let to = ((top + y) * width * columns + left) * 4;
                sheet[to..to + width * 4].copy_from_slice(&picture[y * width * 4..][..width * 4]);
            }
        }
        let size = [(width * columns) as u32, (height * rows) as u32];
        write(&options.out.join("sheet.png"), size, &sheet)?;
    }
    println!("{} pictures", pictures.len());
    Ok(())
}

fn write(path: &std::path::Path, size: [u32; 2], picture: &[u8]) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(picture)?;
    Ok(())
}
