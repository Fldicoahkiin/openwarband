//! A figure whose bones are all at rest looks like its file.
//!
//! `OPENWARBAND_PLUGIN` names the folder of the action mod. Its `character/rig.json` is the skeleton that
//! the mod itself works with: Z up, facing +Y, written by another program than the model.

use openwarband_play::Ticks;
use openwarband_render::DeviceOptions;
use openwarband_window::{
    models::Library,
    session::{Session, Setup},
};
use std::path::{Path, PathBuf};

fn mod_folder() -> PathBuf {
    std::env::var_os("OPENWARBAND_PLUGIN")
        .expect("OPENWARBAND_PLUGIN names the folder of the action mod")
        .into()
}

#[test]
#[ignore = "needs OPENWARBAND_PLUGIN"]
fn bones_of_a_file_are_where_its_author_put_them() {
    let folder = mod_folder().join("character");
    let loaded = Library::default().load(&folder.join("hero.glb")).unwrap();
    let text = std::fs::read_to_string(folder.join("rig.json")).unwrap();
    let rig: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(rig.len(), 89);
    let mut most = 0.0f32;
    for bone in &rig {
        let name = bone["name"].as_str().unwrap();
        let (_, rest) = loaded.bones.iter().find(|(n, _)| n == name).expect(name);
        let head: [f32; 3] = std::array::from_fn(|i| bone["head"][i].as_f64().unwrap() as f32);
        most = most.max(rest.distance(head.into()));
    }
    println!("{} bones, {most} metres apart at most", rig.len());
    assert!(most < 1e-5);
    assert!(loaded.parts.iter().all(|part| part.tied.is_none()));
}

/// A picture of one plugin after some frames.
fn picture(folder: &Path, name: &str, main: &str) -> Vec<u8> {
    let plugin = folder.join(name);
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(mod_folder().join("character/hero.glb"), plugin.join("hero.glb")).unwrap();
    std::fs::write(plugin.join("main.lua"), main).unwrap();
    let mut session = Session::new(
        Setup {
            plugins: vec![folder.to_owned()],
            only: vec![name.to_owned()],
            language: Default::default(),
            settings: None,
            campaign: None,
            visit: None,
            over: None,
            keep: None,
            by_hand: false,
            solid: false,
            still: None,
            replay: None,
            record: None,
            device: DeviceOptions::default(),
            visuals: None,
            remaster: vec![],
            size: [480, 640],
            listening: Default::default(),
            performance: None,
            agent: None,
        },
        None,
        None,
    )
    .unwrap();
    for _ in 0..12 {
        let due = session.play.frame(Ticks::STEP);
        session.report(None);
        session.draw(due.part).unwrap();
    }
    assert_eq!(session.trouble, None);
    session.drawer.pixels().unwrap()
}

fn save(path: &Path, pixels: &[u8]) {
    let mut pixels = pixels.to_vec();
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), 480, 640);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

#[test]
#[ignore = "needs OPENWARBAND_PLUGIN and a graphics card"]
fn a_figure_at_rest_gives_the_picture_of_its_file() {
    let run = || {
        let folder = std::env::temp_dir().join(format!("openwarband-rest-{}", std::process::id()));
        // From ahead, so that it shows its face. With a shape of its own it gets no yard.
        let look = "plugin.scene.add_shape({ 0, 0, -9, 1, 0, -9, 0, 1, -9 })
            plugin.set_view({ x = 0.9, y = 2.6, z = 1.3, yaw = math.pi - 0.33, pitch = -0.12, fov = 0.8 })\n";
        let file = "plugin.scene.add_model('hero.glb', 0, 0, 0, 0)";
        let posed = "local body, values = plugin.body('hero.glb'), {}
            for i, at in ipairs(body.rest) do
                for _, v in ipairs({ at[1], at[2], at[3], 0, 0, 0, 1, 1, 1, 1 }) do values[#values + 1] = v end
            end
            plugin.on_step(function() body:pose(values) end)";
        let nothing = "";
        let [file, posed, nothing] = [("file", file), ("posed", posed), ("nothing", nothing)]
            .map(|(name, main)| picture(&folder, name, &format!("{look}{main}")));
        std::fs::remove_dir_all(&folder).unwrap();
        let apart = |a: &[u8], b: &[u8]| {
            let pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
            pixels.filter(|(a, b)| a != b).count()
        };
        if let Some(out) = std::env::var_os("OPENWARBAND_OUT") {
            for (name, pixels) in [("file", &file), ("posed", &posed)] {
                save(&PathBuf::from(&out).join(format!("rest_{name}.png")), pixels);
            }
        }
        let most = file.iter().zip(&posed).map(|(a, b)| a.abs_diff(*b)).max();
        let sum: u64 = file.iter().zip(&posed).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        println!("{} pixels show the figure", apart(&file, &nothing));
        println!("{} differ, by {most:?} of 255 at most, {sum} in all", apart(&file, &posed));
        assert!(apart(&file, &nothing) > 20_000);
        assert_eq!(apart(&file, &posed), 0, "pixels differ");
    };
    std::thread::Builder::new()
        .stack_size(openwarband_play::STACK)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}
