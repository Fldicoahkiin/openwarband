//! How the game is seen on the screen: in a window, in one without a border over all of it, or with the screen to itself.
//! What is wanted comes from the thread of the game. Only the thread of the window can do it.

use anyhow::Result;
use openwarband_play::{Choice, ENGINE, Host, Parameters, Settings};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};
use winit::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    error::OsError,
    event_loop::ActiveEventLoop,
    monitor::{MonitorHandle, VideoModeHandle},
    window::{Fullscreen, Window},
};

/// Whether the game runs in a window, and if not, whether that is one without a border.
pub(crate) const WINDOWED: &str = "picture.windowed";
const BORDERLESS: &str = "picture.borderless";
/// What the screen shows while the game has it to itself.
const WIDTH: &str = "picture.width";
const HEIGHT: &str = "picture.height";
const SYNCED: &str = "picture.vsync";
const RATE: &str = "picture.rate";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Way {
    #[default]
    Window,
    Borderless,
    /// Pixels across and down, or those that the screen has anyway if one of them is 0.
    Alone([u32; 2]),
}

impl Way {
    fn of(value: impl Fn(&str) -> Option<f64>) -> Self {
        let on = |name: &str, usual: f64| value(name).unwrap_or(usual) != 0.0;
        let pixels = |name: &str| value(name).unwrap_or(0.0) as u32;
        match () {
            () if on(WINDOWED, 1.0) => Self::Window,
            () if on(BORDERLESS, 0.0) => Self::Borderless,
            () => Self::Alone([WIDTH, HEIGHT].map(pixels)),
        }
    }

    /// As the player has set it, before the game has read anything else. A file that is not there says nothing.
    pub fn of_file(path: Option<&Path>) -> Self {
        let text = path.and_then(|path| std::fs::read(path).ok()).unwrap_or_default();
        let settings: Settings = serde_json::from_slice(&text).unwrap_or_default();
        let own = settings.get(ENGINE);
        Self::of(|name| match own?.get(name)? {
            Choice::Flag(on) => Some(f64::from(u8::from(*on))),
            Choice::Number(number) => Some(*number),
            Choice::Text(_) => None,
        })
    }

    /// The one that a window begins with. It gets the screen to itself once there is something to see in it: while the
    /// screen changes, nothing can be made ready for it.
    pub fn at_first(self) -> Self {
        if self == Self::Window { self } else { Self::Borderless }
    }
}

/// Where a window is and how large, without what the system draws around it. All in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Framed {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

impl Framed {
    fn of(window: &Window) -> Option<Self> {
        let PhysicalSize { width, height } = window.inner_size();
        let is_seen = width > 0 && height > 0 && window.is_minimized() != Some(true);
        let place = window.outer_position().ok().filter(|_| is_seen)?;
        Some(Self { left: place.x, top: place.y, width, height })
    }

    /// Where it was when the program ended, if that is still on one of these screens: each has a place and a size.
    fn read(path: &Path, screens: &[([i32; 2], [u32; 2])]) -> Option<Self> {
        let framed: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        let corner = [framed.left, framed.top].map(i64::from);
        let is_on = |(place, size): &([i32; 2], [u32; 2])| {
            (0..2).all(|n| {
                let from = i64::from(place[n]);
                (from..from + i64::from(size[n]) - GRIP).contains(&corner[n])
            })
        };
        let is_large = framed.width > 0 && framed.height > 0;
        (is_large && screens.iter().any(is_on)).then_some(framed)
    }
}

/// So much of a window has to be on a screen that one can take hold of it.
const GRIP: i64 = 64;
/// A window that nobody has moved yet, before the system makes it larger for a fine screen.
const FIRST: LogicalSize<u32> = LogicalSize::new(1024, 768);

/// Changes how a window is seen. This is for the thread that has it.
#[derive(Default)]
pub(crate) struct Hanger {
    /// Where it was while it covers the screen.
    framed: Option<Framed>,
    /// The file that keeps where it was until the next time.
    file: Option<PathBuf>,
}

impl Hanger {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self { framed: None, file }
    }

    /// Makes the window: as it was the last time if that is kept, and otherwise with this size.
    pub fn open(
        &self,
        events: &ActiveEventLoop,
        title: String,
        size: [u32; 2],
    ) -> Result<Window, OsError> {
        let attributes = Window::default_attributes().with_title(title);
        let Some(file) = &self.file else {
            return events
                .create_window(attributes.with_inner_size(PhysicalSize::<u32>::from(size)));
        };
        let screens = events.available_monitors();
        let screens: Vec<_> =
            screens.map(|screen| (screen.position().into(), screen.size().into())).collect();
        if let Some(Framed { left, top, width, height }) = Framed::read(file, &screens) {
            let (place, size) =
                (PhysicalPosition::new(left, top), PhysicalSize::new(width, height));
            let window =
                events.create_window(attributes.with_position(place).with_inner_size(size))?;
            // macOS leaves out the title when it makes a window at a place, and counts it when it tells where one is.
            window.set_outer_position(place);
            return Ok(window);
        }
        let window = events.create_window(attributes.with_inner_size(FIRST))?;
        if let Some(screen) = window.current_monitor().or_else(|| window.primary_monitor()) {
            let (place, room, own) = (screen.position(), screen.size(), window.outer_size());
            let middle =
                |from: i32, room: u32, own: u32| from + (room.saturating_sub(own) / 2) as i32;
            let left = middle(place.x, room.width, own.width);
            let top = middle(place.y, room.height, own.height);
            window.set_outer_position(PhysicalPosition::new(left, top));
        }
        Ok(window)
    }

    /// Writes down where the window is, for the next time.
    pub fn keep(&self, window: &Window) -> std::io::Result<()> {
        let now = if window.fullscreen().is_some() { self.framed } else { Framed::of(window) };
        let Some((file, framed)) = self.file.as_ref().zip(now) else { return Ok(()) };
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        std::fs::write(file, serde_json::to_vec(&framed)?)
    }

    pub fn hang(&mut self, window: &Window, way: Way) {
        if window.fullscreen().is_none() {
            self.framed = Framed::of(window);
        }
        let monitor = window.current_monitor().or_else(|| window.primary_monitor());
        window.set_fullscreen(match way {
            Way::Window => None,
            Way::Borderless => Some(Fullscreen::Borderless(None)),
            Way::Alone(size) => {
                let mode = monitor.and_then(|monitor| mode(&monitor, size));
                // A screen that cannot do that stays as it is.
                Some(mode.map_or(Fullscreen::Borderless(None), Fullscreen::Exclusive))
            }
        });
        if way == Way::Window
            && let Some(framed) = self.framed.take()
        {
            // What the system remembers is the last way, and that may have covered the screen as well.
            window.set_outer_position(PhysicalPosition::new(framed.left, framed.top));
            _ = window.request_inner_size(PhysicalSize::new(framed.width, framed.height));
        }
    }
}

/// The best mode of a screen with this size.
fn mode(monitor: &MonitorHandle, size: [u32; 2]) -> Option<VideoModeHandle> {
    let size = if size.contains(&0) { monitor.size().into() } else { size };
    let fits = monitor.video_modes().filter(|mode| <[u32; 2]>::from(mode.size()) == size);
    fits.max_by_key(|mode| (mode.bit_depth(), mode.refresh_rate_millihertz()))
}

/// The sizes that the screen of a window can show, the small ones first.
pub(crate) fn sizes(window: &Window) -> Vec<[u32; 2]> {
    let monitor = window.current_monitor().or_else(|| window.primary_monitor());
    let modes = monitor.iter().flat_map(MonitorHandle::video_modes);
    let all: BTreeSet<[u32; 2]> = modes.map(|mode| mode.size().into()).collect();
    all.into_iter().collect()
}

/// All that the parameters say about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Display {
    pub way: Way,
    /// Pictures wait for the screen.
    pub synced: bool,
    /// Time from one picture to the next at least.
    pub period: Option<Duration>,
}

impl Display {
    /// `rate` is what somebody has asked for who started the program. It counts more.
    pub fn of(parameters: &Parameters, rate: Option<f64>) -> Self {
        let value = |name: &str| parameters.value(name);
        let synced = rate.is_none() && value(SYNCED) != 0.0;
        let most = rate.or(Some(value(RATE)).filter(|most| *most > 0.0 && !synced));
        let period = most.map(|most| Duration::from_secs_f64(1.0 / most.clamp(1.0, 1000.0)));
        Self { way: Way::of(|name| Some(value(name))), synced, period }
    }
}

/// What the game wants of the window.
#[derive(Default)]
pub(crate) struct Wanted(Mutex<Option<Way>>);

impl Wanted {
    pub fn ask(&self, way: Way, window: &Window) {
        *self.0.lock() = Some(way);
        // Wakes the thread of the window.
        window.request_redraw();
    }

    pub fn take(&self) -> Option<Way> {
        self.0.lock().take()
    }
}

/// Over the whole screen instead of in a window, or the other way round, from now on and the next time that the game is
/// started.
pub(crate) fn turn(plugins: &mut Host) -> Result<()> {
    let windowed = plugins.world().parameters.value(WINDOWED) != 0.0;
    plugins.set(ENGINE, WINDOWED, Choice::Flag(!windowed))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_stage::visuals::PARAMETERS;
    use openwarband_table::By;

    #[test]
    fn a_window_counts_more_than_the_border_and_that_more_than_the_size() {
        let way = |set: &[(&str, f64)]| {
            Way::of(|name| set.iter().find(|(own, _)| *own == name).map(|(_, value)| *value))
        };
        let size = [(WIDTH, 1920.0), (HEIGHT, 1080.0)];
        assert_eq!(way(&[]), Way::Window);
        assert_eq!(way(&[(BORDERLESS, 1.0), size[0], size[1]]), Way::Window);
        assert_eq!(way(&[(WINDOWED, 0.0), (BORDERLESS, 1.0), size[0]]), Way::Borderless);
        assert_eq!(way(&[(WINDOWED, 0.0), size[0], size[1]]), Way::Alone([1920, 1080]));
        assert_eq!(way(&[(WINDOWED, 0.0)]), Way::Alone([0, 0]));
    }

    #[test]
    fn the_screen_decides_how_many_pictures_there_are_if_they_wait_for_it() {
        let mut parameters = Parameters::of(&PARAMETERS);
        let all = |parameters: &Parameters, rate| {
            let Display { synced, period, .. } = Display::of(parameters, rate);
            (synced, period.map(|period| (1.0 / period.as_secs_f64()).round()))
        };
        assert_eq!(all(&parameters, None), (false, Some(90.0)));
        parameters.set(By::Player, RATE, 0.0).unwrap();
        assert_eq!(all(&parameters, None), (false, None));
        parameters.set(By::Player, SYNCED, true).unwrap();
        assert_eq!(all(&parameters, None), (true, None));
        // Whoever has started the program with a number means it.
        assert_eq!(all(&parameters, Some(30.0)), (false, Some(30.0)));
    }

    #[test]
    fn a_window_comes_back_where_it_was_as_long_as_there_is_a_screen() {
        let file = std::env::temp_dir().join(format!("openwarband-framed-{}", std::process::id()));
        let framed = Framed { left: -1500, top: 200, width: 900, height: 600 };
        let (main, left) = (([0, 0], [1920, 1080]), ([-1920, 0], [1920, 1080]));
        assert_eq!(Framed::read(&file, &[main, left]), None);
        std::fs::write(&file, serde_json::to_vec(&framed).unwrap()).unwrap();
        assert_eq!(Framed::read(&file, &[main, left]), Some(framed));
        // The second screen is gone.
        assert_eq!(Framed::read(&file, &[main]), None);
        std::fs::write(&file, r#"{"left": 10, "top": 10, "width": 0, "height": 600}"#).unwrap();
        assert_eq!(Framed::read(&file, &[main]), None);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_file_that_is_not_there_or_says_something_else_leaves_the_window() {
        let file = std::env::temp_dir().join(format!("openwarband-display-{}", std::process::id()));
        assert_eq!(Way::of_file(Some(&file)), Way::Window);
        for (text, way) in [
            (
                r#"{"engine": {"picture.windowed": false, "picture.borderless": true}}"#,
                Way::Borderless,
            ),
            (r#"{"engine": {"picture.windowed": "no"}, "other": {"a": 1}}"#, Way::Window),
            ("no settings", Way::Window),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Way::of_file(Some(&file)), way, "{text}");
        }
        std::fs::remove_file(&file).unwrap();
    }
}
