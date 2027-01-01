//! What a script wants of the computer of the player, as far as it ends up in files.
//!
//! `OPENWARBAND_GAME` names the folder of the game.

use openwarband_play::{Folder, Language, Ticks};
use openwarband_render::DeviceOptions;
use openwarband_screens::{Data, Page, Pages, Screens, Speech};
use openwarband_script::Handed;
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    session::{Campaign, Session, Setup},
    sound::Listening,
};
use std::{fs, path::Path};

const SIZE: [u32; 2] = [320, 180];

fn setup(game: &Path, folder: &Path) -> Setup {
    Setup {
        plugins: vec![],
        only: vec![],
        language: Language::English,
        settings: None,
        over: None,
        campaign: Some(Campaign {
            module: Folder::new(game.join("Modules/Native")),
            files: folder.join("files"),
            saves: Some(folder.join("saves")),
            language: "en".into(),
            first_menu: true,
            online: None,
            join: None,
        }),
        visit: Some(Visit { game: game.into(), module: "Native".into(), place: Place::default() }),
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: DeviceOptions::default(),
        visuals: None,
        remaster: vec![],
        size: SIZE,
        listening: Listening::default(),
        performance: None,
        agent: None,
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn pictures_of_the_screen_are_written_beside_the_saved_games() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game");
    let folder = std::env::temp_dir().join(format!("openwarband-wishes-{}", std::process::id()));
    let mut setup = setup(Path::new(&game), &folder);
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    // BMP, JPEG, which becomes PNG, TGA and PNG, and a name that leads out of the folder.
    for (format, name) in [(0, "a"), (1, "b"), (2, "c"), (3, "d"), (3, "../e")] {
        let mut world = session.play.plugins.world_mut();
        let machine = &mut world.module.as_mut().unwrap().machine;
        let values = [Handed::Number(format), Handed::Text(name.into())];
        assert_eq!(machine.call("make_screenshot", &values).is_ok(), name != "../e");
    }
    for _ in 0..3 {
        session.play.frame(Ticks::STEP);
        session.draw(1.0).unwrap();
    }
    let written = fs::read_dir(folder.join("screenshots")).unwrap();
    let mut names: Vec<_> = written.map(|file| file.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["a.bmp", "b.png", "c.tga", "d.png"]);
    let read = |name: &str| fs::read(folder.join("screenshots").join(name)).unwrap();
    let pixels = (SIZE[0] * SIZE[1] * 3) as usize;
    assert_eq!((read("a.bmp").len(), read("c.tga").len()), (54 + pixels, 18 + pixels));
    // The main menu is there, and both files show the same of it.
    assert!(read("c.tga")[18..].iter().any(|own| *own > 64));
    assert!(read("a.bmp")[54..] == read("c.tga")[18..]);
    assert_eq!(read("b.png"), read("d.png"));
    fs::remove_dir_all(&folder).unwrap();
}

/// A module has a page for the numbers that covers everything.
fn cover() -> Screens {
    let mut pages = Pages::default();
    let page = Page::read(
        "return { { \"picture\", mesh = \"white_plane\", size = { 1000, 750 }, colour = 0xFF0000 } }",
    );
    pages.set("performance", Some(page.unwrap()));
    let mut screens = Screens::default();
    let speech = Speech { words: &|_| None, language: "en", taken: &|_| false };
    screens.show(&pages, "performance", Some((&Data::new(), &speech)));
    screens
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn nothing_hides_the_question_about_an_address() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game");
    let folder = std::env::temp_dir().join(format!("openwarband-asks-{}", std::process::id()));
    let mut setup = setup(Path::new(&game), &folder);
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    let seen = |session: &mut Session, over: Option<&Screens>| {
        session.drawer.write_over(over).unwrap();
        for _ in 0..2 {
            session.play.frame(Ticks::STEP);
            session.draw(1.0).unwrap();
        }
        session.drawer.pixels().unwrap()
    };
    let cover = cover();
    let covered = seen(&mut session, Some(&cover));
    assert!(covered.chunks(4).all(|own| own[2] > 200 && own[1] < 50), "the page covers the menu");
    {
        let mut world = session.play.plugins.world_mut();
        let machine = &mut world.module.as_mut().unwrap().machine;
        let page = Handed::Text("https://example.org/".into());
        machine.call("shell_open_url", &[page]).unwrap();
    }
    let asked = seen(&mut session, None);
    assert!(asked == seen(&mut session, Some(&cover)), "the question is seen as it is");
    assert!(asked != covered);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
}
