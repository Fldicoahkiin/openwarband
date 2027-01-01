//! People who come into a mission while it goes on are drawn, and those who go are not.
//!
//! `OPENWARBAND_GAME` names the folder of the game.

use openwarband_assets::{Library, Vertex};
use openwarband_play::{Folder, Language};
use openwarband_render::DeviceOptions;
use openwarband_script::Handed;
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    session::{Campaign, Session, Setup},
    sound::Listening,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    time::{Duration, Instant},
};

fn setup(game: PathBuf) -> Setup {
    let module = game.join("Modules").join("Native");
    let files = std::env::temp_dir().join("openwarband-arrivals");
    Setup {
        plugins: vec![],
        only: vec![],
        language: Language::English,
        settings: None,
        over: None,
        campaign: Some(Campaign {
            module: Folder::new(module),
            files,
            saves: None,
            language: "en".into(),
            first_menu: true,
            online: None,
            join: None,
        }),
        visit: Some(Visit { game, module: "Native".into(), place: Place::default() }),
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: DeviceOptions::default(),
        visuals: None,
        remaster: vec![],
        size: [320, 180],
        listening: Listening::default(),
        performance: None,
        agent: None,
    }
}

/// Runs an operation of the module, as a script does.
fn call(session: &Session, name: &str, values: &[i64]) {
    let mut world = session.play.plugins.world_mut();
    let machine = &mut world.module.as_mut().unwrap().machine;
    machine.call(name, &values.iter().copied().map(Handed::Number).collect::<Vec<_>>()).unwrap();
}

/// Agents who are in the mission, and those of them who can be seen.
fn agents(session: &mut Session) -> [BTreeSet<usize>; 2] {
    let there: BTreeSet<usize> = {
        let world = session.play.plugins.world();
        world.mission().unwrap().agents.iter().collect()
    };
    let stage = session.drawer.stage_mut().unwrap();
    let seen = there.iter().copied().filter(|agent| stage.is_dressed(*agent)).collect();
    [there, seen]
}

/// A folder of a test, which goes with it.
struct Pack(PathBuf);

impl Drop for Pack {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A file with one object of this name, in the axes of glTF: Y up, and the front at +Z.
fn glb(name: &str, vertices: &[Vertex], indices: &[u32]) -> Vec<u8> {
    let turned = |[x, y, z]: [f32; 3]| [-x, z, y];
    let mut binary: Vec<u8> = vec![];
    let mut add = |numbers: &mut dyn Iterator<Item = f32>| {
        binary.extend(numbers.flat_map(f32::to_le_bytes));
    };
    add(&mut vertices.iter().flat_map(|vertex| turned(vertex.position)));
    add(&mut vertices.iter().flat_map(|vertex| turned(vertex.normal)));
    add(&mut vertices.iter().flat_map(|vertex| vertex.uv));
    binary.extend(indices.iter().flat_map(|index| index.to_le_bytes()));
    let (count, corners) = (vertices.len(), indices.len());
    let views = [
        (0, 12 * count),
        (12 * count, 12 * count),
        (24 * count, 8 * count),
        (32 * count, 4 * corners),
    ];
    let views =
        views.map(|(at, size)| format!(r#"{{"buffer":0,"byteOffset":{at},"byteLength":{size}}}"#));
    let accessor = |view: usize, kind: &str, number: u32, count: usize| {
        format!(
            r#"{{"bufferView":{view},"componentType":{number},"count":{count},"type":"{kind}","min":[-99,-99,-99],"max":[99,99,99]}}"#
        )
    };
    let bare = |text: String| text.replace(r#","min":[-99,-99,-99],"max":[99,99,99]"#, "");
    let accessors = [
        accessor(0, "VEC3", 5126, count),
        bare(accessor(1, "VEC3", 5126, count)),
        bare(accessor(2, "VEC2", 5126, count)),
        bare(accessor(3, "SCALAR", 5125, corners)),
    ];
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{name}","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],"materials":[{{"name":"materials/cloth"}}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
        accessors.join(","),
        views.join(","),
        binary.len(),
    );
    json.push_str(&" ".repeat(json.len().next_multiple_of(4) - json.len()));
    let word = |n: usize| (n as u32).to_le_bytes();
    let head = [word(2), word(28 + json.len() + binary.len()), word(json.len())].concat();
    let end = word(binary.len());
    [b"glTF", &head[..], b"JSON", json.as_bytes(), &end, b"BIN\0", &binary].concat()
}

/// A pack with a model for everything that somebody can wear or hold. They are those of the game in another cloth.
fn wardrobe(library: &Library) -> Pack {
    let pack =
        Pack(std::env::temp_dir().join(format!("openwarband-wardrobe-{}", std::process::id())));
    let folder = pack.0.join("remaster");
    std::fs::create_dir_all(folder.join("meshes")).unwrap();
    std::fs::create_dir_all(folder.join("materials/cloth")).unwrap();
    let mut picture = vec![];
    let mut encoder = png::Encoder::new(&mut picture, 256, 256);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&[180; 256 * 256 * 4]).unwrap();
    std::fs::write(folder.join("materials/cloth/color.png"), picture).unwrap();
    let names: BTreeSet<String> = library
        .items
        .iter()
        .flat_map(|item| {
            let right = item.mesh.strip_suffix(['l', 'L']).map(|base| format!("{base}R"));
            [Some(item.mesh.clone()), right].into_iter().flatten()
        })
        .collect();
    for name in names {
        let (mut vertices, mut indices) = (vec![], vec![]);
        for part in library.meshes(&name).unwrap_or_default() {
            let geometry = part.archive.geometry(part.mesh, None).unwrap();
            let first = vertices.len() as u32;
            vertices.extend(geometry.vertices);
            indices.extend(geometry.indices.iter().map(|index| index + first));
        }
        if !indices.is_empty() {
            let bytes = glb(&name, &vertices, &indices);
            std::fs::write(folder.join(format!("meshes/{name}.glb")), bytes).unwrap();
        }
    }
    pack
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn whoever_comes_into_a_battle_is_drawn() {
    come(None);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn whoever_comes_wears_what_a_pack_has() {
    let game: PathBuf =
        std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game").into();
    // A larger one can be named, to see how long it takes.
    let named = std::env::var_os("OPENWARBAND_REMASTER").map(PathBuf::from);
    let pack = wardrobe(&Library::open(&game, "Native").unwrap());
    come(Some(named.as_ref().unwrap_or(&pack.0)));
}

fn come(remaster: Option<&PathBuf>) {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game");
    let mut setup = setup(game.into());
    setup.remaster.extend(remaster.cloned());
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    session.drawer.hurry();
    let number = |session: &Session, wanted: &str| {
        let world = session.play.plugins.world();
        let data = world.module.as_ref().unwrap().machine.data();
        let missions = data.missions.iter().position(|own| own.id == wanted);
        missions.or(data.names.scenes.iter().position(|own| own == wanted)).expect(wanted) as i64
    };
    // Nobody comes by the records of this one.
    let (mission, scene) =
        (number(&session, "mst_multiplayer_dm"), number(&session, "scn_multi_scene_1"));
    session.play.plugins.world_mut().module.as_mut().unwrap().machine.quick_start();
    call(&session, "set_jump_mission", &[mission]);
    call(&session, "jump_to_scene", &[scene, 0]);
    call(&session, "change_screen_mission", &[]);
    let next = |session: &mut Session| {
        session.play.frame(openwarband_play::Ticks::STEP);
        session.follow_mission();
        session.report(None);
        session.draw(1.0).unwrap();
    };
    next(&mut session);
    next(&mut session);
    assert_eq!(agents(&mut session), [BTreeSet::new(), BTreeSet::new()]);

    // Reinforcements: forty people of twenty troops, some of them on horses, in two waves.
    for wave in 0..2i64 {
        for n in 0..40i64 {
            call(&session, "entry_point_get_position", &[1, n % 32]);
            call(&session, "set_spawn_position", &[1]);
            call(&session, "spawn_agent", &[40 + n % 20 + wave * 20]);
        }
        let [there, seen] = agents(&mut session);
        assert!(there.len() >= 40 && seen.len() < there.len());
        let (mut pictures, mut longest, first) = (0, Duration::ZERO, Instant::now());
        loop {
            let begun = Instant::now();
            next(&mut session);
            longest = longest.max(begun.elapsed());
            pictures += 1;
            let [there, seen] = agents(&mut session);
            if there == seen {
                break;
            }
            assert!(pictures < 2000, "{} of {} are drawn", seen.len(), there.len());
        }
        let all = first.elapsed();
        println!("wave {wave}: {pictures} pictures in {all:?}, the longest took {longest:?}");
        // They have come one after the other, and no picture has waited for all of them.
        assert!(pictures > 1);
        // Whoever goes is not drawn any more, and whoever has fallen still is.
        let [there, _] = agents(&mut session);
        let (gone, fallen) = (*there.first().unwrap(), *there.last().unwrap());
        {
            let mut world = session.play.plugins.world_mut();
            let mission = world.module.as_mut().unwrap().machine.mission.as_mut().unwrap();
            mission.agents.there[gone] = false;
            mission.hurt(fallen, 1e6, false);
        }
        next(&mut session);
        let [_, seen] = agents(&mut session);
        assert!(!seen.contains(&gone) && seen.contains(&fallen));
        assert!(!session.drawer.stage_mut().unwrap().is_dressed(gone));
    }
    if remaster.is_some() {
        let made = session.drawer.remade().unwrap();
        assert!(made.meshes.len() > 20 && made.problems.is_empty(), "{made:?}");
    }
}
