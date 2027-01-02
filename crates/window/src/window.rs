//! The window. Its thread does nothing but wait for events and note when they came, so that their
//! moments do not depend on how long a picture takes. Another thread plays and draws.

use crate::{
    bench::Bench,
    costs::Spread,
    display::{self, Display, Hanger, Wanted, Way},
    draw, keys,
    over::Over,
    painter::Painted,
    performance::{self, Parts, Performance},
    session::{Session, Setup},
    watch::Watch,
};
use anyhow::{Result, anyhow};
use openwarband_agent::{Agent, Next};
use openwarband_play::{Due, Key, Ticks};
use openwarband_version::VERSION;
use openwarband_words::{Words, say};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
        RawWindowHandle, WindowHandle,
    },
    window::{CursorGrabMode, Window, WindowId},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Down(Key),
    Up(Key),
    Move(Key, [f64; 2]),
    /// Where the pointer is while it is free, in pixels.
    Pointer([f64; 2]),
    /// A letter was written, or taken back with `\u{8}`.
    Letter(char),
    /// The keyboard belongs to somebody else now, or the player has let go of the mouse.
    Lost,
    Size([u32; 2]),
    /// The player wants the game back from an agent.
    TakeBack,
    /// He wants the window to tell more about how fast the game runs, or nothing again.
    Turn,
    /// He wants the game over the whole screen, or in a window again.
    Fill,
    Quit,
}

impl What {
    fn is_down(self, name: &str) -> bool {
        matches!(self, Self::Down(key) if key.name() == name)
    }
}

/// Something that happened, and when the window heard of it.
pub type Signal = (Instant, What);

/// Lets another thread draw into the window.
struct Handles {
    window: RawWindowHandle,
    display: RawDisplayHandle,
    /// Keeps the window for as long as the handles are used.
    _owner: Arc<Window>,
}

// SAFETY: the window outlives the handles, and drawing into a window from another thread than its
// own is allowed on Windows, X11 and Wayland.
unsafe impl Send for Handles {}
// SAFETY: as above.
unsafe impl Sync for Handles {}

impl HasWindowHandle for Handles {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: `_owner` keeps the window.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

impl HasDisplayHandle for Handles {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: as above.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

struct App {
    setup: Option<Setup>,
    /// Pictures a second, or as many as the screen shows.
    rate: Option<f64>,
    /// How long the window stays open, if not until somebody closes it.
    seconds: Option<f64>,
    signals: Sender<Signal>,
    receiver: Option<Receiver<Signal>>,
    /// Somebody else who wants to know everything as well.
    listener: Option<Sender<Signal>>,
    window: Option<Arc<Window>>,
    /// The mouse belongs to the game.
    caught: bool,
    /// An agent plays.
    held: Arc<AtomicBool>,
    /// The player changes the scene, and whether this side has heard of it.
    bench: Arc<AtomicBool>,
    benched: bool,
    /// A screen of the module is open that the player points at, and whether this side has heard of it.
    points: Arc<AtomicBool>,
    pointed: bool,
    /// The keyboard belongs to the window.
    focused: bool,
    /// Control is down, and Alt.
    ctrl: bool,
    alt: bool,
    /// How the game wants to be seen.
    wanted: Arc<Wanted>,
    hanger: Hanger,
    /// Where the pointer was while it was free.
    pointer: PhysicalPosition<f64>,
    player: Option<JoinHandle<Result<()>>>,
    /// Tells the window that the game is over.
    over: EventLoopProxy<()>,
    result: Result<()>,
}

impl App {
    fn send(&self, what: What) {
        let signal = (Instant::now(), what);
        // Fails only when the game has ended, and then the window goes too.
        let _ = self.signals.send(signal);
        if let Some(listener) = &self.listener {
            let _ = listener.send(signal);
        }
    }

    fn catch(&mut self, caught: bool) {
        let Some(window) = &self.window else { return };
        if caught == self.caught {
            return;
        }
        if caught {
            let grabbed = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            if let Err(error) = grabbed {
                eprintln!("the pointer stays free: {error}");
            }
        } else if let Err(error) = window.set_cursor_grab(CursorGrabMode::None) {
            eprintln!("{error}");
        }
        if !caught && self.bench.load(Ordering::Relaxed) {
            // Whoever has looked around goes on where they pointed before.
            if let Err(error) = window.set_cursor_position(self.pointer) {
                eprintln!("the pointer is somewhere else: {error}");
            }
        }
        window.set_cursor_visible(!caught);
        self.caught = caught;
        if !caught {
            self.send(What::Lost);
        }
    }

    fn start(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let Some(mut setup) = self.setup.take() else { return Ok(()) };
        let window = self.hanger.open(events, format!("OpenWarband {VERSION}"), setup.size)?;
        let window = Arc::new(window);
        let way = Way::of_file(setup.settings.as_deref()).at_first();
        if way != Way::Window {
            self.hanger.hang(&window, way);
        }
        setup.size = <[u32; 2]>::from(window.inner_size()).map(|pixels| pixels.max(1));
        let (sizes, wanted) = (display::sizes(&window), self.wanted.clone());
        let screen = Screen { way, sizes, wanted, changes: None };
        let (rate, seconds) = (self.rate, self.seconds);
        let handles = Handles {
            window: window.window_handle()?.as_raw(),
            display: window.display_handle()?.as_raw(),
            _owner: window.clone(),
        };
        let receiver = self.receiver.take().ok_or_else(|| anyhow!("started twice"))?;
        crate::pad::watch(self.signals.clone());
        let (shown, held, bench) = (window.clone(), self.held.clone(), self.bench.clone());
        let (points, over) = (self.points.clone(), self.over.clone());
        let play = move || {
            openwarband_mission::take_part();
            let tells = [&*held, &*bench, &*points];
            let result = play(setup, handles, &receiver, (rate, seconds), (&shown, screen), tells);
            // Fails only if the window is gone already.
            let _ = over.send_event(());
            result
        };
        let thread = std::thread::Builder::new().name("openwarband game".into());
        self.player = Some(thread.stack_size(openwarband_play::STACK).spawn(play)?);
        self.window = Some(window);
        Ok(())
    }

    fn end(&mut self, events: &ActiveEventLoop) {
        self.send(What::Quit);
        if let Some(Err(error)) = self.window.as_ref().map(|window| self.hanger.keep(window)) {
            eprintln!("where the window was is not kept: {error}");
        }
        if let Some(player) = self.player.take() {
            self.result =
                player.join().unwrap_or_else(|_| Err(anyhow!("the game ended by a panic")));
        }
        events.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Err(error) = self.start(events) {
            self.result = Err(error);
            events.exit();
        }
    }

    /// The game is over. A window that nobody sees hears of this as well.
    fn user_event(&mut self, events: &ActiveEventLoop, (): ()) {
        self.end(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.end(events),
            WindowEvent::RedrawRequested => {
                if let (Some(window), Some(way)) = (&self.window, self.wanted.take()) {
                    self.hanger.hang(window, way);
                }
                let bench = self.bench.load(Ordering::Relaxed);
                if bench && !self.benched {
                    self.catch(false);
                    self.send(What::Pointer(self.pointer.into()));
                }
                self.benched = bench;
                let points = self.points.load(Ordering::Relaxed);
                if points != self.pointed && !bench {
                    // The game takes the mouse again when it is not pointed with any more.
                    self.catch(!points && self.focused);
                    if points {
                        self.send(What::Pointer(self.pointer.into()));
                    }
                }
                self.pointed = points;
            }
            WindowEvent::Resized(size) => self.send(What::Size([size.width, size.height])),
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.catch(false);
                self.send(What::Lost);
            }
            WindowEvent::CursorMoved { position, .. } if !self.caught => {
                self.pointer = position;
                self.send(What::Pointer(position.into()));
            }
            WindowEvent::ModifiersChanged(now) => {
                (self.ctrl, self.alt) = (now.state().control_key(), now.state().alt_key());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let bench = self.bench.load(Ordering::Relaxed);
                let points = self.points.load(Ordering::Relaxed);
                let down = event.state == ElementState::Pressed;
                if (bench || points) && down {
                    let text = event.text.iter().flat_map(|text| text.chars());
                    text.for_each(|letter| self.send(What::Letter(letter)));
                }
                if event.repeat {
                    return;
                }
                let Some(key) = keys::key(event.physical_key) else { return };
                match event.state {
                    ElementState::Pressed if self.ctrl && key.name() == "f10" => {
                        self.send(What::Turn);
                    }
                    ElementState::Pressed if self.alt && key.name() == "enter" => {
                        self.send(What::Fill);
                    }
                    // Gives the game back to the player, then the pointer, then ends the game.
                    ElementState::Pressed if key.name() == "escape" => {
                        if self.held.swap(false, Ordering::Relaxed) {
                            self.send(What::TakeBack);
                        } else if bench || points {
                            self.send(What::Down(key));
                        } else if self.caught {
                            self.catch(false)
                        } else {
                            self.end(events)
                        }
                    }
                    ElementState::Pressed => self.send(What::Down(key)),
                    ElementState::Released => self.send(What::Up(key)),
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let Some(key) = keys::button(button) else { return };
                if self.bench.load(Ordering::Relaxed) {
                    // The pointer points at things, unless the right button turns the view.
                    if key.name() == "mouse_right" {
                        self.catch(state == ElementState::Pressed);
                    }
                    let down = state == ElementState::Pressed;
                    self.send(if down { What::Down(key) } else { What::Up(key) });
                    return;
                }
                let points = self.points.load(Ordering::Relaxed);
                match state {
                    // The click that catches the pointer is not one for the game.
                    ElementState::Pressed if !self.caught && !points => self.catch(true),
                    ElementState::Pressed => self.send(What::Down(key)),
                    ElementState::Released => self.send(What::Up(key)),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let by = match delta {
                    MouseScrollDelta::LineDelta(x, y) => [f64::from(x), f64::from(y)],
                    MouseScrollDelta::PixelDelta(p) => [p.x / 40.0, p.y / 40.0],
                };
                if let Some(wheel) = Key::named("wheel") {
                    self.send(What::Move(wheel, by));
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && self.caught
            && let Some(mouse) = Key::named("mouse")
        {
            self.send(What::Move(mouse, [x, y]));
        }
    }
}

/// What the gamepad's thread sends.
pub struct Pad(Sender<Signal>);

impl Pad {
    pub fn button(&self, key: Key, down: bool) -> bool {
        self.0.send((Instant::now(), if down { What::Down(key) } else { What::Up(key) })).is_ok()
    }

    pub fn moved(&self, key: Key, to: [f64; 2]) -> bool {
        self.0.send((Instant::now(), What::Move(key, to))).is_ok()
    }
}

impl From<Sender<Signal>> for Pad {
    fn from(signals: Sender<Signal>) -> Self {
        Self(signals)
    }
}

/// How long the parts of a picture took, and the work between two steps.
#[derive(Default)]
struct Times {
    parts: [Spread; 6],
    /// What the graphics card did in each pass, in the order in which they came first.
    passes: Vec<(&'static str, Spread)>,
}

impl Times {
    fn parts() -> [Words; 6] {
        [
            say!("steps and scripts", "步和脚本"),
            say!("drawing", "画"),
            say!("showing", "显示"),
            say!("from one to the next", "一张到下一张"),
            say!("on the graphics card", "显卡"),
            say!("of that, triangles of scripts", "其中脚本画的三角形"),
        ]
    }

    fn played(&mut self, time: Duration) {
        self.parts[0].add(time);
    }

    /// The times of a picture, beginning with how long it took to draw it.
    fn painted(&mut self, times: [Duration; 5]) {
        self.parts[1..].iter_mut().zip(times).for_each(|(spread, time)| spread.add(time));
    }

    /// The times of the passes of a picture. Those with the same name count as one.
    fn passed(&mut self, passes: &[(&'static str, f32)]) {
        for (at, (name, _)) in passes.iter().enumerate() {
            let same = |(other, _): &&(&str, f32)| other == name;
            if passes[..at].iter().any(|pass| same(&pass)) {
                continue;
            }
            let all: f32 = passes[at..].iter().filter(same).map(|(_, ms)| ms).sum();
            let own = self.passes.iter().position(|(other, _)| other == name);
            let own = own.unwrap_or_else(|| {
                self.passes.push((name, Spread::default()));
                self.passes.len() - 1
            });
            self.passes[own].1.add(Duration::from_secs_f32(all.max(0.0) / 1e3));
        }
    }

    fn print(&self) {
        let count = self.parts[1].count();
        let head = say!(
            "{count} pictures. Milliseconds: middle, 99 of 100, most",
            "{count} 张画面。毫秒：中位数、一百张里九十九张以内、最长"
        );
        println!("{head}");
        let print = |space: &str, name: &dyn std::fmt::Display, spread: &Spread| {
            let times = [spread.within(0.5), spread.within(0.99), spread.most()];
            let [a, b, c] = times.map(|time| time.as_secs_f64() * 1e3);
            println!("    {space}{name}: {a:.3} {b:.3} {c:.3}");
        };
        Self::parts().iter().zip(&self.parts).for_each(|(name, spread)| print("", name, spread));
        let head =
            say!("passes of the graphics card, by what they are for", "显卡的每一遍，按用途");
        println!("    {head}");
        self.passes.iter().for_each(|(name, spread)| print("    ", name, spread));
    }
}

/// Steps of an agent that are made up for in one picture.
const MOST_STEPS: u64 = 6;
/// Steps of the game after which the painter gets to know how everything is, if it is behind.
const AT_ONCE: u64 = 2;
/// A game that has run for this long has got going.
const GOING: Duration = Duration::from_secs(1);

/// Runs the steps of an agent by the clock, so that somebody can watch. `time` is what has gone by
/// and was not used yet. True if the game belongs to the player.
fn follow(session: &mut Session, agent: &mut Agent, time: &mut Ticks) -> Result<bool> {
    // What piles up while a picture takes long is let go.
    time.0 = time.0.min(MOST_STEPS * Ticks::STEP.0);
    loop {
        match agent.next(session, Duration::ZERO) {
            Next::Step if time.0 >= Ticks::STEP.0 => {
                time.0 -= Ticks::STEP.0;
                session.step(agent)?;
            }
            Next::Step => return Ok(false),
            next => {
                time.0 = 0;
                return Ok(next == Next::Free);
            }
        }
    }
}

/// What the thread of the game knows of the window.
struct Screen {
    /// How it is seen now.
    way: Way,
    /// What its screen can show.
    sizes: Vec<[u32; 2]>,
    wanted: Arc<Wanted>,
    /// How often the parameters had changed when they were looked at last.
    changes: Option<u64>,
}

impl Screen {
    /// Does what the parameters say, if that is something else than before.
    fn follow(&mut self, session: &mut Session, window: &Window, rate: Option<f64>) -> Result<()> {
        let changes = session.play.plugins.world().parameters.changes();
        if self.changes.replace(changes) == Some(changes) {
            return Ok(());
        }
        let wanted = Display::of(&session.play.plugins.world().parameters, rate);
        session.drawer.set_pace(wanted.synced, wanted.period)?;
        if self.way != wanted.way {
            self.way = wanted.way;
            self.wanted.ask(wanted.way, window);
        }
        Ok(())
    }
}

/// Plays until the window is closed. A saved game that needs other plugins under the module gets a session of its
/// own in the same window.
fn play(
    mut setup: Setup,
    handles: Handles,
    signals: &Receiver<Signal>,
    (rate, seconds): (Option<f64>, Option<f64>),
    (window, mut screen): (&Window, Screen),
    tells: [&AtomicBool; 3],
) -> Result<()> {
    if let Some(over) = &mut setup.over {
        over.reopens = true;
    }
    let start = Instant::now();
    loop {
        let before = setup.clone();
        let left = seconds.map(|seconds| seconds - start.elapsed().as_secs_f64());
        let shown = (window, &mut screen);
        let Some(over) = play_one(setup, &handles, signals, (rate, left), shown, tells)? else {
            return Ok(());
        };
        setup = before.next(over);
        let size = window.inner_size();
        setup.size = [size.width.max(1), size.height.max(1)];
    }
}

/// Plays one session. The answer is what the next one begins with, if there is one.
fn play_one(
    mut setup: Setup,
    handles: &Handles,
    signals: &Receiver<Signal>,
    (rate, seconds): (Option<f64>, Option<f64>),
    (window, screen): (&Window, &mut Screen),
    [held, bench_on, points_on]: [&AtomicBool; 3],
) -> Result<Option<Over>> {
    let mut size = setup.size;
    let (opening, by_hand, tells) = (setup.agent.clone(), setup.by_hand, setup.performance);
    let (game, work) = setup.game()?;
    let mut session = Session::new(setup, game.as_ref(), work)?;
    session.drawer.hurry();
    // SAFETY: `handles` keeps the window, and goes after the session.
    unsafe { session.drawer.open(handles, false)? };
    session.play.plugins.world_mut().sizes.clone_from(&screen.sizes);
    screen.changes = None;
    screen.follow(&mut session, window, rate)?;
    // The first picture takes the driver a while. Time begins after it.
    session.draw(0.0)?;
    session.drawer.pixels()?;
    session.drawer.let_paint()?;
    let start = Instant::now();
    let ticks = |at: Instant| Ticks::from(at.saturating_duration_since(start));
    let mut agent = opening.map(|opening| session.open(&opening)).transpose()?;
    // Time that has gone by and belongs to the steps of an agent.
    let mut owed = Ticks::default();
    let mut bench = Bench::default();
    let named = |name| Key::named(name).expect("it is in the list");
    let [wide, pointer, letter] = ["window", "pointer", "letter"].map(named);
    session.play.input.moved(wide, size.map(f64::from), Ticks::default());
    // Simulated time is this much behind the clock. It is ahead after an agent has played a
    // recording.
    let mut lost = 0i64;
    // Time that has gone by, and whose steps are still to come.
    let mut behind = Ticks::default();
    let mut last = Ticks::default();
    let mut looked = start;
    let mut watch = Watch::default();
    let mut trouble = None;
    let mut titled = String::new();
    let mut settled = false;
    let mut times = Times::default();
    let mut before = start;
    let mut performance = Performance::new(start);
    if let Some(tells) = tells {
        performance::tell(&mut session, tells)?;
    }
    loop {
        let now = Instant::now();
        let length = Ticks(ticks(now).0 - last.0);
        last = ticks(now);
        owed.0 += length.0;
        behind.0 += length.0;
        let free = agent.as_mut().map(|agent| follow(&mut session, agent, &mut owed));
        let free = free.transpose()?.unwrap_or(true);
        held.store(!free, Ordering::Relaxed);
        // The game waits for whoever changes the scene as well.
        let free = free && !bench.on;
        // However long the program or the computer has slept, it is a moment.
        let slept = behind.0.saturating_sub(openwarband_play::MOST_STEPS * Ticks::STEP.0);
        lost += slept as i64;
        behind.0 -= slept;
        let length = Ticks(behind.0.min(AT_ONCE * Ticks::STEP.0));
        behind.0 -= length.0;
        let due = match free {
            true => session.play.advance(length),
            false => Due { steps: 0, part: 1.0, lost: Ticks::default() },
        };
        // The painter finds what lies between two steps by itself, and everything else is as it is at the last one.
        let ahead = due.part;
        let due = Due { part: 1.0, ..due };
        if !free {
            behind.0 = 0;
            lost = last.0 as i64 - session.play.clock().now().0 as i64;
        }
        let (mut quit, mut back, mut turns, mut fills) = (false, false, false, false);
        while let Ok((at, what)) = signals.try_recv() {
            let time = Ticks(ticks(at).0.saturating_add_signed(-lost));
            if by_hand
                && let Some(editing) = &mut session.editing
                && (bench.on || what.is_down("tab"))
                && !matches!(
                    what,
                    What::Size(_) | What::Quit | What::TakeBack | What::Turn | What::Fill
                )
            {
                if what.is_down("tab") {
                    let drawer = &mut session.drawer;
                    if bench.on {
                        bench.on = false;
                        drawer.look_from(bench.before.take());
                    } else {
                        let [eye, forward] = drawer.eye();
                        bench.begin(eye, forward);
                        bench.before = drawer.look_from(None);
                    }
                    drawer.begin_again();
                    bench_on.store(bench.on, Ordering::Relaxed);
                    // Wakes the other thread, which has the pointer.
                    window.request_redraw();
                    session.play.input.let_go(time);
                } else {
                    bench.hear(what, editing, size);
                }
                continue;
            }
            let again = what.is_down("f5") && free && session.stopped().is_some();
            let input = &mut session.play.input;
            match what {
                What::TakeBack => back = true,
                What::Turn => turns = true,
                What::Fill => fills = true,
                What::Size(new) if new[0] > 0 && new[1] > 0 => {
                    size = new;
                    input.moved(wide, size.map(f64::from), time);
                }
                What::Size(_) => {}
                What::Quit => quit = true,
                // The game does not listen to the player meanwhile.
                _ if !free => {}
                // Nothing of the plugin is left that could have wanted the key.
                What::Down(_) if again => _ = session.play.plugins.restart_stopped(),
                What::Down(key) => input.of_player().press(key, time),
                What::Up(key) => input.of_player().release(key, time),
                What::Move(key, by) => input.of_player().moved(key, by, time),
                What::Lost => input.let_go(time),
                What::Pointer([x, y]) if points_on.load(Ordering::Relaxed) => {
                    let [width, height] = size.map(f64::from);
                    let place = [x / width * 1000.0, (1.0 - y / height) * 750.0];
                    input.of_player().moved(pointer, place, time);
                }
                What::Letter(written) if points_on.load(Ordering::Relaxed) => {
                    input.of_player().moved(letter, [f64::from(u32::from(written)), 0.0], time);
                }
                What::Pointer(_) | What::Letter(_) => {}
            }
        }
        if turns {
            performance.turn(&mut session)?;
        }
        if fills {
            display::turn(&mut session.play.plugins)?;
        }
        screen.follow(&mut session, window, rate)?;
        if back && let Some(agent) = agent.take() {
            agent.close(&mut session);
            println!("the player has taken the game back, and no agent gets in any more");
        }
        let leaves = quit
            || session.quits()
            || seconds.is_some_and(|seconds| ticks(now).seconds() > seconds);
        if !settled && (leaves || now - start > GOING) {
            settled = true;
            session.got_going()?;
        }
        if leaves {
            times.print();
            session.drawer.report();
            return session.finish().map(|()| None);
        }
        if let Some(over) = session.reopening(agent.is_some()) {
            // The agent goes with this session. The next one lets it in again, unless the player has taken the game
            // back.
            drop(agent);
            session.finish()?;
            return Ok(Some(over));
        }
        if free {
            session.play.run(due, length);
            session.follow_mission();
            session.part = due.part;
            session.hear(due.played(length).seconds())?;
        }
        let points = !bench.on && session.play.plugins.world().wants_pointer();
        if points_on.swap(points, Ordering::Relaxed) != points {
            window.request_redraw();
        }
        session.report(agent.as_mut());
        session.drawer.resize(size)?;
        session.edit_by_hand(&mut bench, length.seconds());
        // Nothing of the game has changed between two steps. Whoever changes the scene sees what he does at once.
        let told = if due.steps > 0 || !free {
            let span = Ticks(due.steps.max(1) * Ticks::STEP.0).seconds();
            session.tell(Duration::from_secs_f64(span))
        } else {
            Ok(())
        };
        let (painted, failed) = session.drawer.painted();
        session.drawer.end_turn();
        if due.steps > 0 {
            times.played(now.elapsed());
            performance.played(now.elapsed(), due.steps);
        }
        for own in painted {
            let [card, strokes] = draw::card(&own.passes);
            let next = own.at - before;
            times.painted([own.drawing, own.waiting, next, card, strokes]);
            times.passed(&own.passes);
            let Painted { drawing, waiting, .. } = own;
            performance.add(next, Parts { drawing, waiting, card });
            before = own.at;
        }
        // The picture before stays. A model may be half written, for example.
        if let Some(text) = told.err().map(|error| format!("{error:#}")).or(failed)
            && trouble.as_ref() != Some(&text)
        {
            eprintln!("no picture: {text}");
            trouble = Some(text);
        }
        if now.duration_since(looked) > Duration::from_millis(500) {
            looked = now;
            if watch.changed(session.play.plugins.looks_in()) {
                session.play.plugins.refresh();
            }
        }
        let said = bench.said(session.editing.as_ref());
        if performance.renew(now, &mut session)? || said != titled {
            let trouble = session.stopped().or_else(|| session.trouble.clone());
            let trouble = trouble.map(|trouble| format!(" · {trouble}")).unwrap_or_default();
            let who = match held.load(Ordering::Relaxed) {
                true => say!(" · an agent plays, Escape takes over", " · AI 在玩，按 Esc 自己来"),
                false => Words::default(),
            };
            let (title, rate) = (performance::title(&session), performance.rate);
            window.set_title(&format!("{title} · {rate:.0} FPS{who}{said}{trouble}"));
            titled.clone_from(&said);
        }
        session.drawer.end_turn();
        let step = Ticks::STEP.seconds();
        let rest = match free {
            true if behind.0 > 0 => 0.0,
            true => (1.0 - ahead) * step,
            false => step,
        };
        let rest = Duration::from_secs_f64(rest).saturating_sub(now.elapsed());
        std::thread::sleep(rest);
    }
}

/// Lets this thread run as soon as there is an event, even when all processors are busy. It only
/// notes the time and goes back to sleep.
fn hurry() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        };
        // SAFETY: changes only this thread.
        let done = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        if let Err(error) = done {
            eprintln!("events may be noted late: {error}");
        }
    }
}

/// Opens the window and plays until it is closed or `seconds` are over. `listener` hears of all
/// input, for tests. `place` is the file that keeps where the window was the last time. Without it, the window has the
/// size of `setup`.
pub fn run(
    setup: Setup,
    rate: Option<f64>,
    seconds: Option<f64>,
    listener: Option<Sender<Signal>>,
    place: Option<PathBuf>,
) -> Result<()> {
    let (signals, receiver) = channel();
    let mut builder = EventLoop::builder();
    #[cfg(windows)]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    let events = builder.build()?;
    hurry();
    let mut app = App {
        setup: Some(setup),
        rate,
        seconds,
        signals,
        receiver: Some(receiver),
        listener,
        window: None,
        caught: false,
        held: Arc::default(),
        bench: Arc::default(),
        benched: false,
        points: Arc::default(),
        pointed: false,
        focused: true,
        ctrl: false,
        alt: false,
        wanted: Arc::default(),
        hanger: Hanger::new(place),
        pointer: PhysicalPosition::default(),
        player: None,
        over: events.create_proxy(),
        result: Ok(()),
    };
    events.run_app(&mut app)?;
    app.result
}
