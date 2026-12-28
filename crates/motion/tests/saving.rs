//! A graph that is saved while somebody follows it.

mod support;

use glam::Vec3;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use support::{MAN_MOVES, man};
use wse3_motion::{Error, Figure, Graph, GraphFile, Person, PersonId, Result, World};

struct Game {
    path: PathBuf,
    file: GraphFile,
    world: World,
    id: PersonId,
}

impl Game {
    /// Somebody who walks, and the file that he follows.
    fn new(name: &str, figure: &Arc<Figure>) -> Self {
        let path = std::env::temp_dir().join(format!("wse3-{name}-{}.lua", std::process::id()));
        std::fs::write(&path, MAN_MOVES).unwrap();
        let file = GraphFile::open(&path, "man.lua", figure.clone()).unwrap();
        let mut world = World::new();
        let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 50.0;
        let ground =
            [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
        world.add_solid(&ground).unwrap();
        let id = world.add(Person::new(figure.clone(), file.graph().clone(), Vec3::ZERO, 0.0));
        world.person_mut(id).unwrap().set("speed", 1.4);
        (0..80).for_each(|_| world.step());
        Self { path, file, world, id }
    }

    /// Saves the file, and waits until that is noticed.
    fn save(&mut self, text: &str) -> (Result<Arc<Graph>>, Duration) {
        std::fs::write(&self.path, text).unwrap();
        let start = Instant::now();
        loop {
            if let Some(found) = self.file.refresh() {
                return (found, start.elapsed());
            }
            assert!(start.elapsed().as_secs() < 5, "nobody has noticed that the file was saved");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn person(&self) -> &Person {
        self.world.person(self.id).unwrap()
    }

    fn places(&self) -> Vec<Vec3> {
        self.person().bones().iter().map(|bone| bone.at).collect()
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn a_file_that_is_saved_changes_him_within_a_second_and_without_a_jump() {
    let (figure, _) = man();
    let mut game = Game::new("saved", &figure);
    let old = game.file.graph().clone();
    // He runs where he has walked, and gets a state that he did not have.
    let text =
        MAN_MOVES.replace("{ 1.4, \"walk\" }, { 4.2, \"run\" }", "{ 1.0, \"run\" }").replace(
            "stand = { play = \"stand\" },",
            "stand = { play = \"stand\" }, rest = { play = \"thrown\" },",
        );
    let (found, took) = game.save(&text);
    assert!(took.as_secs_f32() < 1.0);
    let (time, one) = (game.person().time(), game.places());
    game.world.step();
    let two = game.places();
    game.world.change_graph(&old, &found.unwrap());
    let mut last = [one, two];
    let mut worst = 0.0f32;
    for _ in 0..60 {
        game.world.step();
        let now = game.places();
        let off = (0..now.len()).map(|n| (now[n] - last[1][n] * 2.0 + last[0][n]).length());
        worst = worst.max(off.sum::<f32>() / now.len() as f32);
        last = [std::mem::take(&mut last[1]), now];
    }
    println!(
        "noticed after {took:?}; joints are beside their course by {:.2} cm at most",
        worst * 100.0
    );
    assert!(worst < 0.033);
    assert_eq!(game.person().state(), "walk");
    assert!(game.person().time() > time + 1.0, "he has begun anew");
    assert!(game.person().graph().state("rest").is_some());
}

#[test]
fn a_mistake_leaves_him_as_he_is_and_names_its_line() {
    let (figure, _) = man();
    let mut game = Game::new("mistake", &figure);
    let good = game.file.graph().clone();
    let (found, _) = game.save(&MAN_MOVES.replace("\"walk\" }, { 4.2", "\"wlak\" }, { 4.2"));
    let Err(Error::Graph(problems)) = found else { panic!("it is taken") };
    let line = MAN_MOVES.lines().position(|line| line.contains("{ 1.4, \"walk\" }")).unwrap() + 1;
    assert!(problems[0].to_string().starts_with(&format!("man.lua:{line}: ")), "{}", problems[0]);
    assert!(Arc::ptr_eq(game.file.graph(), &good));
    assert!(game.file.refresh().is_none(), "it is told twice");
    let (found, _) = game.save(MAN_MOVES);
    assert!(found.is_ok());
}

#[test]
fn what_is_no_text_at_all_is_a_mistake() {
    let (figure, _) = man();
    let mut game = Game::new("bytes", &figure);
    std::fs::write(&game.path, [0xff, 0xfe, 0x00, 0x7b, 0x80]).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert!(matches!(game.file.refresh(), Some(Err(Error::Graph(_)))));
}

#[test]
fn a_state_that_is_gone_lets_him_begin_anew() {
    let (figure, _) = man();
    let mut game = Game::new("gone", &figure);
    let text = "return { start = \"rest\", states = { rest = { play = \"stand\" } } }";
    let old = game.file.graph().clone();
    let (found, _) = game.save(text);
    game.world.change_graph(&old, &found.unwrap());
    (0..120).for_each(|_| game.world.step());
    assert_eq!(game.person().state(), "rest");
    assert!(game.places().iter().all(|p| p.is_finite()));
}
