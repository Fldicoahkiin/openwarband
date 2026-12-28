//! The window. Its thread does nothing but wait for events and note when they came, so that their
//! moments do not depend on how long a picture takes. Another thread plays and draws.

use crate::{
    keys,
    session::{Session, Setup},
};
use anyhow::{Result, anyhow};
use std::{
    num::NonZeroU32,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
        RawWindowHandle, WindowHandle,
    },
    window::{CursorGrabMode, Window, WindowId},
};
use wse3_play::{Key, Ticks};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Down(Key),
    Up(Key),
    Move(Key, [f64; 2]),
    /// The keyboard belongs to somebody else now, or the player has let go of the mouse.
    Lost,
    Size([u32; 2]),
    Quit,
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
    signals: Sender<Signal>,
    receiver: Option<Receiver<Signal>>,
    /// Somebody else who wants to know everything as well.
    listener: Option<Sender<Signal>>,
    window: Option<Arc<Window>>,
    /// The mouse belongs to the game.
    caught: bool,
    player: Option<JoinHandle<Result<()>>>,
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
        window.set_cursor_visible(!caught);
        self.caught = caught;
        if !caught {
            self.send(What::Lost);
        }
    }

    fn start(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let Some(setup) = self.setup.take() else { return Ok(()) };
        let [width, height] = setup.size;
        let attributes = Window::default_attributes()
            .with_title("WSE3")
            .with_inner_size(PhysicalSize::new(width, height));
        let window = Arc::new(events.create_window(attributes)?);
        let rate = self.rate.unwrap_or_else(|| {
            let screen = window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
            screen.map_or(60.0, |millihertz| f64::from(millihertz) / 1000.0)
        });
        let handles = Handles {
            window: window.window_handle()?.as_raw(),
            display: window.display_handle()?.as_raw(),
            _owner: window.clone(),
        };
        let receiver = self.receiver.take().ok_or_else(|| anyhow!("started twice"))?;
        crate::pad::watch(self.signals.clone());
        let shown = window.clone();
        let play = move || {
            let result = play(setup, handles, &receiver, rate, &shown);
            // Wakes the other thread, which then sees that this one is over.
            shown.request_redraw();
            result
        };
        let thread = std::thread::Builder::new().name("wse3 game".into());
        self.player = Some(thread.stack_size(wse3_play::STACK).spawn(play)?);
        self.window = Some(window);
        Ok(())
    }

    fn end(&mut self, events: &ActiveEventLoop) {
        self.send(What::Quit);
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

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.end(events),
            WindowEvent::RedrawRequested => {
                if self.player.as_ref().is_some_and(JoinHandle::is_finished) {
                    self.end(events);
                }
            }
            WindowEvent::Resized(size) => self.send(What::Size([size.width, size.height])),
            WindowEvent::Focused(true) => {}
            WindowEvent::Focused(false) => {
                self.catch(false);
                self.send(What::Lost);
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                let Some(key) = keys::key(event.physical_key) else { return };
                match event.state {
                    // Gives the pointer back to the player first, then ends the game.
                    ElementState::Pressed if key.name() == "escape" => {
                        if self.caught {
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
                match state {
                    // The click that catches the pointer is not one for the game.
                    ElementState::Pressed if !self.caught => self.catch(true),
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

/// Plays until the window is closed.
fn play(
    setup: Setup,
    handles: Handles,
    signals: &Receiver<Signal>,
    rate: f64,
    window: &Window,
) -> Result<()> {
    let mut size = setup.size;
    let handles = Arc::new(handles);
    let context = softbuffer::Context::new(handles.clone()).map_err(|e| anyhow!("{e}"))?;
    let mut surface =
        softbuffer::Surface::new(&context, handles.clone()).map_err(|e| anyhow!("{e}"))?;
    let mut session = Session::new(setup)?;
    // The first picture takes the driver a while. Time begins after it.
    session.draw(0.0)?;
    session.drawer.pixels()?;
    let start = Instant::now();
    let ticks = |at: Instant| Ticks::from(at.saturating_duration_since(start));
    // Simulated time is this much behind the clock.
    let mut lost = Ticks::default();
    let mut last = Ticks::default();
    let period = Duration::from_secs_f64(1.0 / rate.clamp(1.0, 1000.0));
    let mut next = start;
    let mut looked = start;
    let mut trouble = None;
    let (mut pictures, mut counted) = (0u32, start);
    loop {
        let now = Instant::now();
        let length = Ticks(ticks(now).0 - last.0);
        last = ticks(now);
        let due = session.play.advance(length);
        lost.0 += due.lost.0;
        let mut quit = false;
        while let Ok((at, what)) = signals.try_recv() {
            let time = Ticks(ticks(at).0.saturating_sub(lost.0));
            let input = &mut session.play.input;
            match what {
                What::Down(key) => input.press(key, time),
                What::Up(key) => input.release(key, time),
                What::Move(key, by) => input.moved(key, by, time),
                What::Lost => input.let_go(time),
                What::Size(new) if new[0] > 0 && new[1] > 0 => size = new,
                What::Size(_) => {}
                What::Quit => quit = true,
            }
        }
        if quit {
            return session.finish();
        }
        session.play.run(due, length);
        session.report();
        session.drawer.resize(size)?;
        match session.draw(due.part) {
            Ok(()) => {
                let pixels = session.drawer.pixels()?;
                let edge = |n: u32| NonZeroU32::new(n).ok_or_else(|| anyhow!("an empty window"));
                surface.resize(edge(size[0])?, edge(size[1])?).map_err(|e| anyhow!("{e}"))?;
                let mut buffer = surface.buffer_mut().map_err(|e| anyhow!("{e}"))?;
                for (to, from) in buffer.iter_mut().zip(pixels.as_chunks::<4>().0) {
                    *to = u32::from_le_bytes(*from) & 0x00ff_ffff;
                }
                buffer.present().map_err(|e| anyhow!("{e}"))?;
            }
            // The picture before stays. A model may be half written, for example.
            Err(error) => {
                let text = format!("{error:#}");
                if trouble.as_ref() != Some(&text) {
                    eprintln!("no picture: {text}");
                    trouble = Some(text);
                }
            }
        }
        if now.duration_since(looked) > Duration::from_millis(500) {
            looked = now;
            session.play.plugins.refresh();
        }
        pictures += 1;
        let passed = now.duration_since(counted).as_secs_f64();
        if passed > 1.0 {
            let rate = f64::from(pictures) / passed;
            let trouble = session.trouble.as_deref().map(|t| format!(" · {t}")).unwrap_or_default();
            window.set_title(&format!("WSE3 · {rate:.0} pictures a second{trouble}"));
            (pictures, counted) = (0, now);
        }
        next = (next + period).max(Instant::now());
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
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

/// Opens the window and plays until it is closed. `listener` hears of all input, for tests.
pub fn run(setup: Setup, rate: Option<f64>, listener: Option<Sender<Signal>>) -> Result<()> {
    let (signals, receiver) = channel();
    let mut builder = EventLoop::builder();
    #[cfg(windows)]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    let events = builder.build()?;
    hurry();
    let mut app = App {
        setup: Some(setup),
        rate,
        signals,
        receiver: Some(receiver),
        listener,
        window: None,
        caught: false,
        player: None,
        result: Ok(()),
    };
    events.run_app(&mut app)?;
    app.result
}
