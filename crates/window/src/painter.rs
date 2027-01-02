//! The thread that paints. It draws what the game has told last, as often as the window takes pictures, and goes on with
//! that while the game works out its next step.

use crate::sketch::Sketch;
use anyhow::{Context, Result};
use openwarband_render::{Renderer, ScreenId, Shown, TargetId};
use openwarband_stage::stage::{Between, Moment};
use parking_lot::{ArcMutexGuard, Condvar, Mutex, RawMutex};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Time after which somebody who waits for the graphics card or for the window looks again.
const SOON: Duration = Duration::from_micros(300);

/// Time from one picture to the next in a window that nobody can see.
const HIDDEN: Duration = Duration::from_millis(50);

/// The renderer, and what it paints on.
pub(crate) struct Easel {
    pub renderer: Renderer,
    pub target: TargetId,
    pub screen: Option<ScreenId>,
}

/// What a picture has taken, and what is in it.
#[derive(Clone, Debug)]
pub(crate) struct Painted {
    pub at: Instant,
    /// Work of the processor.
    pub drawing: Duration,
    /// Until the graphics card was done with earlier pictures, and the window took this one.
    pub waiting: Duration,
    /// Milliseconds that each pass of an earlier picture has taken, as far as the card tells.
    pub passes: Vec<(&'static str, f32)>,
    /// Draws that are seen, all draws, and triangles.
    pub drawn: [u64; 3],
}

/// What is to be painted, from the moment before it to its own.
struct Told {
    sketch: Sketch,
    at: Instant,
    /// Time that goes by in the game between the two moments.
    span: Duration,
}

impl Told {
    fn way(&self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(self.at).as_secs_f32();
        (gone / self.span.as_secs_f32().max(1e-4)).min(1.0)
    }
}

/// Where the game and the painter leave something for each other.
#[derive(Default)]
struct Board {
    told: Option<Arc<Told>>,
    painted: Vec<Painted>,
    /// Why there was no picture the last time.
    trouble: Option<String>,
    /// The lists of a picture that nobody needs any more, for the next one.
    spare: Option<Moment>,
    ends: bool,
}

struct Studio {
    easel: Arc<Mutex<Easel>>,
    /// How many threads of the game wait for the easel. They come first.
    wanted: AtomicUsize,
    board: Mutex<Board>,
    news: Condvar,
    /// Nanoseconds from one picture to the next at least.
    period: AtomicU64,
}

impl Studio {
    /// The easel for the painter.
    fn easel(&self) -> ArcMutexGuard<RawMutex, Easel> {
        while self.wanted.load(Ordering::Acquire) > 0 {
            std::thread::yield_now();
        }
        self.easel.lock_arc()
    }

    /// Waits until there is something to paint. None once it is over.
    fn told(&self) -> Option<Arc<Told>> {
        let mut board = self.board.lock();
        loop {
            match &board.told {
                _ if board.ends => return None,
                Some(told) => return Some(told.clone()),
                None => self.news.wait(&mut board),
            }
        }
    }

    fn is_latest(&self, told: &Arc<Told>) -> bool {
        self.board.lock().told.as_ref().is_some_and(|own| Arc::ptr_eq(own, told))
    }
}

/// The easel as the game has it. It is taken when somebody needs it, and kept until [`Self::end`].
pub(crate) struct Turn {
    studio: Arc<Studio>,
    held: Option<ArcMutexGuard<RawMutex, Easel>>,
    painter: Option<JoinHandle<()>>,
}

impl Turn {
    pub fn new(easel: Easel) -> Self {
        let studio = Studio {
            easel: Arc::new(Mutex::new(easel)),
            wanted: AtomicUsize::new(0),
            board: Mutex::default(),
            news: Condvar::new(),
            period: AtomicU64::new(0),
        };
        Self { studio: Arc::new(studio), held: None, painter: None }
    }

    pub fn take(&mut self) -> &mut Easel {
        let studio = &self.studio;
        self.held.get_or_insert_with(|| {
            studio.wanted.fetch_add(1, Ordering::AcqRel);
            let easel = studio.easel.lock_arc();
            studio.wanted.fetch_sub(1, Ordering::AcqRel);
            easel
        })
    }

    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.take().renderer
    }

    /// Lets the painter go on.
    pub fn end(&mut self) {
        self.held = None;
    }

    /// Pictures are at least so far apart from now on.
    pub fn set_period(&self, period: Option<Duration>) {
        let period = period.unwrap_or_default().as_nanos() as u64;
        self.studio.period.store(period, Ordering::Relaxed);
    }

    /// Lets another thread paint from here on what it is told.
    pub fn let_paint(&mut self) -> Result<()> {
        let studio = self.studio.clone();
        let thread = std::thread::Builder::new().name("openwarband painter".into());
        let painter = thread.spawn(move || paint(&studio));
        self.painter = Some(painter.context("no thread to paint with")?);
        Ok(())
    }

    /// Something else is to be painted from now on. The answer is a moment that nobody needs any more, if there is one.
    pub fn tell(&self, sketch: Sketch, span: Duration) -> Option<Moment> {
        let told = Arc::new(Told { sketch, at: Instant::now(), span });
        let (old, spare) = {
            let mut board = self.studio.board.lock();
            (board.told.replace(told), board.spare.take())
        };
        self.studio.news.notify_all();
        old.and_then(Arc::into_inner).map(|told| told.sketch.moment).or(spare)
    }

    /// Nothing that was told is painted any more. What it is made of goes.
    pub fn forget(&self) {
        self.studio.board.lock().told = None;
    }

    /// The pictures since the last time, and what has gone wrong with the last one.
    pub fn painted(&self) -> (Vec<Painted>, Option<String>) {
        let mut board = self.studio.board.lock();
        (std::mem::take(&mut board.painted), board.trouble.take())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.studio.board.lock().ends = true;
        self.studio.news.notify_all();
        self.end();
        if let Some(painter) = self.painter.take() {
            // If it has panicked, it has said so itself.
            _ = painter.join();
        }
    }
}

/// What the painter knows of the picture before.
struct Last {
    told: Arc<Told>,
    way: f32,
    index: u32,
}

impl Last {
    /// So much of the way of `told` the picture before was on, and its number. That is below 0 if it showed something from
    /// before. Nothing if the one has nothing to do with the other.
    fn was(&self, told: &Arc<Told>) -> Option<f32> {
        if Arc::ptr_eq(&self.told, told) {
            return Some(self.way);
        }
        let longer = self.told.span.as_secs_f32() / told.span.as_secs_f32().max(1e-4);
        told.sketch.goes_on().then_some((self.way - 1.0) * longer)
    }
}

fn paint(studio: &Studio) {
    let mut between = Between::default();
    let mut last: Option<Last> = None;
    let mut next = Instant::now();
    while let Some(told) = studio.told() {
        let begun = Instant::now();
        let way = told.way(begun);
        let was = last.as_ref().and_then(|last| last.was(&told));
        let index = last.as_ref().filter(|_| was.is_some()).map_or(0, |last| last.index + 1);
        let shares = [way, was.unwrap_or(way)];
        let frame = told.sketch.between(shares, index, &mut between);
        let mut drawing = begun.elapsed();
        let waits = Instant::now();
        let mut easel = studio.easel();
        // The game may have the easel while the graphics card is at work.
        while easel.renderer.is_behind().unwrap_or(false) {
            drop(easel);
            std::thread::sleep(SOON);
            easel = studio.easel();
        }
        let mut waiting = waits.elapsed();
        // Something else has come in between, or what it is made of is gone.
        if !studio.is_latest(&told) {
            continue;
        }
        let draws = Instant::now();
        let Easel { renderer, target, .. } = &mut *easel;
        let report = told.sketch.draw_between(renderer, *target, (&frame, shares), &between);
        drawing += draws.elapsed();
        let waits = Instant::now();
        let mut is_hidden;
        let shown = loop {
            let Easel { renderer, target, screen } = &mut *easel;
            let shows = match (&report, screen) {
                (Ok(_), Some(screen)) => renderer.try_show(*screen, *target),
                _ => Ok(Shown::Yes),
            };
            is_hidden = matches!(shows, Ok(Shown::Hidden));
            match shows {
                Ok(Shown::Yes | Shown::Hidden) => break report,
                Ok(Shown::Later) => {}
                Err(error) => break Err(error),
            }
            drop(easel);
            std::thread::sleep(SOON);
            easel = studio.easel();
        };
        waiting += waits.elapsed();
        match shown {
            Ok(report) => {
                let passes = easel.renderer.gpu_times().to_vec();
                let triangles = report.passes.iter().map(|pass| pass.triangles).sum();
                let drawn = [report.visible as u64, report.draws as u64, triangles];
                let drawing = drawing.saturating_sub(report.waited);
                let waiting = waiting + report.waited;
                drop(easel);
                let painted = Painted { at: begun, drawing, waiting, passes, drawn };
                let old = last.replace(Last { told, way, index });
                let spare = old.and_then(|last| Arc::into_inner(last.told));
                let spare = spare.map(|told| {
                    let mut moment = told.sketch.moment;
                    moment.let_go();
                    moment
                });
                let mut board = studio.board.lock();
                board.painted.push(painted);
                board.spare = spare.or(board.spare.take());
            }
            // The picture before stays. A model may be half written, for example.
            Err(error) => {
                drop(easel);
                studio.board.lock().trouble = Some(format!("{error:#}"));
                last = None;
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let period = Duration::from_nanos(studio.period.load(Ordering::Relaxed));
        let period = if is_hidden { period.max(HIDDEN) } else { period };
        // One that came late is not made up for.
        next = (next + period).max(begun);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use crate::session::{Campaign, Session, Setup};
    use openwarband_play::{Folder, Language, Ticks};
    use openwarband_render::DeviceOptions;
    use openwarband_script::Handed;
    use openwarband_site::Visit;
    use openwarband_stage::scene::{Place, View};
    use std::path::PathBuf;

    /// Forty people who fight, in the picture after some steps. Each step is drawn by the game, or as the painter does.
    fn fight(as_told: bool) -> Vec<u8> {
        let game = std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game");
        let game = PathBuf::from(game);
        let mut setup = Setup {
            plugins: vec![],
            only: vec![],
            language: Language::English,
            settings: None,
            over: None,
            campaign: Some(Campaign {
                module: Folder::new(game.join("Modules").join("Native")),
                files: std::env::temp_dir().join("openwarband-painter"),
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
            device: DeviceOptions { steady: true, ..DeviceOptions::default() },
            visuals: None,
            remaster: vec![],
            size: [640, 360],
            listening: Default::default(),
            performance: None,
            agent: None,
        };
        let (library, work) = setup.game().unwrap();
        let mut session = Session::new(setup, library.as_ref(), work).unwrap();
        let call = |session: &Session, name: &str, values: &[i64]| {
            let mut world = session.play.plugins.world_mut();
            let machine = &mut world.module.as_mut().unwrap().machine;
            let values: Vec<_> = values.iter().copied().map(Handed::Number).collect();
            machine.call(name, &values).unwrap();
        };
        let (mission, scene) = {
            let world = session.play.plugins.world();
            let data = world.module.as_ref().unwrap().machine.data();
            let mission = data.missions.iter().position(|own| own.id == "mst_multiplayer_dm");
            let scene = data.names.scenes.iter().position(|own| own == "scn_multi_scene_1");
            (mission.unwrap() as i64, scene.unwrap() as i64)
        };
        session.play.plugins.world_mut().module.as_mut().unwrap().machine.quick_start();
        call(&session, "set_jump_mission", &[mission]);
        call(&session, "jump_to_scene", &[scene, 0]);
        call(&session, "change_screen_mission", &[]);
        let next = |session: &mut Session, as_told: bool| {
            session.play.frame(Ticks::STEP);
            session.follow_mission();
            session.draw_step(as_told).unwrap();
        };
        next(&mut session, false);
        next(&mut session, false);
        for n in 0..40 {
            call(&session, "entry_point_get_position", &[1, n % 2]);
            call(&session, "set_spawn_position", &[1]);
            call(&session, "spawn_agent", &[40 + n % 20]);
        }
        let middle = {
            let world = session.play.plugins.world();
            world.mission().unwrap().agents.frame(0).at
        };
        let (eye, target) = (middle + glam::Vec3::new(0.0, -7.0, 2.5), middle);
        let view =
            View { eye: eye.into(), target: target.into(), fov: 60.0, near: 0.1, far: 900.0 };
        session.drawer.look_from(Some(view));
        (0..30).for_each(|_| next(&mut session, as_told));
        session.drawer.pixels().unwrap()
    }

    #[test]
    #[ignore = "needs OPENWARBAND_GAME and a graphics card"]
    fn at_the_end_of_a_step_the_painter_draws_what_the_game_would_draw() {
        let [drawn, painted] = [false, true].map(fight);
        let apart = drawn.iter().zip(&painted).filter(|(a, b)| a.abs_diff(**b) > 1).count();
        println!("{apart} of {} bytes differ", drawn.len());
        assert!(apart * 1000 < drawn.len());
    }
}
