//! How fast the game runs and what it is busy with, for whoever sits at the window.

use crate::{memory, session::Session};
use anyhow::Result;
use openwarband_mission::Kind;
use openwarband_play::{Choice, ENGINE, Status, World};
use openwarband_render::Api;
use openwarband_screens::{Data, Datum, Pages, Screens, Speech};
use openwarband_version::VERSION;
use std::{
    collections::VecDeque,
    num::NonZero,
    time::{Duration, Instant},
};

/// The screen in `crates/screens/original`.
const NAME: &str = "performance";
/// The parameter for how much is told: nothing, the pictures a second, or everything.
const TELLS: &str = "picture.performance";
const MOST: f64 = 2.0;

/// So many of the latest pictures say how evenly they come.
const KEPT: usize = 600;
/// So many of them are drawn one by one.
const BARS: usize = 150;
/// The height of the picture of them, in milliseconds.
const HIGH: f32 = 50.0;
/// Numbers that change more often than this cannot be read.
const AGAIN: Duration = Duration::from_millis(500);
/// Steps in a second of the game.
const STEPS: f64 = 60.0;

/// Pictures a second from which on a game looks smooth, and from which on it can be played.
const SMOOTH: f64 = 55.0;
const PLAYABLE: f64 = 28.0;

fn colour(rate: f64) -> u32 {
    match rate {
        rate if rate >= SMOOTH => 0x80_ff80,
        rate if rate >= PLAYABLE => 0xff_e060,
        _ => 0xff_7060,
    }
}

/// The time that all processors together have worked for this program.
#[cfg(unix)]
fn worked() -> Option<Duration> {
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: `time` has room for what is written there, and is read only if it was.
    let time = unsafe {
        if libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, time.as_mut_ptr()) != 0 {
            return None;
        }
        time.assume_init()
    };
    Some(Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
}

/// The times of processes and threads that Windows tells come from looking every 16 ms at who works, and miss the many
/// short pieces of work of a crowd. Cycles miss nothing. They are counted at the same pace as the clock of the
/// processor, whatever speed it runs at.
#[cfg(all(windows, target_arch = "x86_64"))]
fn worked() -> Option<Duration> {
    use windows::Win32::System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::GetCurrentProcess,
        WindowsProgramming::QueryProcessCycleTime,
    };
    static START: std::sync::OnceLock<(u64, i64)> = std::sync::OnceLock::new();
    let (mut cycles, mut count, mut pace) = (0u64, 0i64, 0i64);
    // SAFETY: every place is valid for the call, and every processor that this is made for has the clock.
    let clock = unsafe {
        QueryProcessCycleTime(GetCurrentProcess(), &mut cycles).ok()?;
        QueryPerformanceCounter(&mut count).ok()?;
        QueryPerformanceFrequency(&mut pace).ok()?;
        std::arch::x86_64::_rdtsc()
    };
    let (first_clock, first_count) = *START.get_or_init(|| (clock, count));
    let passed = (count - first_count) as f64 / pace as f64;
    let a_second = (clock - first_clock) as f64 / passed;
    (passed > 0.01).then(|| Duration::from_secs_f64(cycles as f64 / a_second))
}

#[cfg(all(windows, not(target_arch = "x86_64")))]
fn worked() -> Option<Duration> {
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let [mut start, mut end, mut system, mut own] = [FILETIME::default(); 4];
    // SAFETY: every place is valid for the call.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut start, &mut end, &mut system, &mut own) }
        .ok()?;
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some(Duration::from_nanos((ticks(system) + ticks(own)) * 100))
}

/// How long the parts of a picture took.
#[derive(Clone, Copy, Default)]
pub struct Parts {
    pub drawing: Duration,
    /// For the graphics card and for the screen.
    pub waiting: Duration,
    /// On the graphics card.
    pub card: Duration,
}

/// Counts pictures, and writes what comes of it over the game.
pub struct Performance {
    /// Milliseconds from each picture to the next, the latest one last.
    times: VecDeque<f32>,
    /// What has been added up since `since`.
    sum: Parts,
    count: u32,
    /// Work on steps, with plugins and scripts, and how many steps that were.
    played: (Duration, u64),
    since: Instant,
    steps: u64,
    worked: Option<Duration>,
    /// Pictures a second in the time before.
    pub rate: f64,
    pages: Pages,
    screens: Screens,
}

impl Performance {
    pub fn new(now: Instant) -> Self {
        Self {
            times: VecDeque::with_capacity(KEPT),
            sum: Parts::default(),
            count: 0,
            played: (Duration::ZERO, 0),
            since: now,
            steps: 0,
            worked: worked(),
            rate: 0.0,
            pages: Pages::default(),
            screens: Screens::default(),
        }
    }

    /// Takes in a picture that came so long after the one before.
    pub fn add(&mut self, after: Duration, parts: Parts) {
        if self.times.len() == KEPT {
            self.times.pop_front();
        }
        self.times.push_back(after.as_secs_f32() * 1e3);
        self.sum.drawing += parts.drawing;
        self.sum.waiting += parts.waiting;
        self.sum.card += parts.card;
        self.count += 1;
    }

    /// Takes in so many steps, which took so long together with what comes before a picture.
    pub fn played(&mut self, time: Duration, steps: u64) {
        self.played.0 += time;
        self.played.1 += steps;
    }

    /// Of a hundred pictures ninety-nine come at least this fast, in pictures a second.
    fn low(&self) -> f64 {
        let mut times: Vec<f32> = self.times.iter().copied().collect();
        times.sort_by(f32::total_cmp);
        let at = (times.len() as f64 * 0.99).ceil() as usize;
        at.checked_sub(1).map_or(0.0, |at| 1e3 / f64::from(times[at].max(1e-3)))
    }

    /// One line for each of the latest pictures, the latest one on the right.
    fn bars(&self) -> Datum {
        let first = self.times.len().saturating_sub(BARS);
        let gap = BARS - (self.times.len() - first);
        let bar = |(at, time): (usize, &f32)| {
            let bar = [
                ("x", (gap + at) as f64 / BARS as f64),
                ("high", f64::from((time / HIGH).min(1.0))),
                ("colour", f64::from(colour(1e3 / f64::from(*time)))),
            ];
            bar.map(|(name, number)| (name.to_owned(), Datum::Number(number))).into()
        };
        Datum::Lines(self.times.range(first..).enumerate().map(bar).collect())
    }

    /// What is told about the time since the last time, which begins anew.
    fn counted(&mut self, now: Instant, steps: u64) -> Data {
        let passed = (now - self.since).as_secs_f64().max(1e-6);
        self.rate = f64::from(self.count) / passed;
        let share = |sum: Duration, count: u64| {
            Datum::Text(format!("{:.1}", sum.as_secs_f64() * 1e3 / count.max(1) as f64))
        };
        let each = |sum: Duration| share(sum, self.count.into());
        // A new game counts its steps from the start.
        let stepped = steps.saturating_sub(self.steps) as f64 / passed;
        let worked = worked();
        let busy = worked.zip(self.worked).map(|(now, before)| now.saturating_sub(before));
        let cores =
            busy.map_or("?".to_owned(), |busy| format!("{:.1}", busy.as_secs_f64() / passed));
        let all_cores = std::thread::available_parallelism().map_or(1, NonZero::get);
        let data = [
            ("rate", Datum::Text(format!("{:.0}", self.rate))),
            ("colour", Datum::Number(colour(self.rate).into())),
            ("low", Datum::Text(format!("{:.0}", self.low()))),
            ("ms", Datum::Text(format!("{:.1}", 1e3 / self.rate.max(1e-3)))),
            ("speed", Datum::Text(format!("{:.0}", stepped / STEPS * 100.0))),
            ("steps", Datum::Text(format!("{stepped:.0}"))),
            ("game", share(self.played.0, self.played.1)),
            ("drawing", each(self.sum.drawing)),
            ("waiting", each(self.sum.waiting)),
            ("card", each(self.sum.card)),
            ("cores", Datum::Text(cores)),
            ("all_cores", Datum::Text(all_cores.to_string())),
            ("bars", self.bars()),
        ];
        (self.sum, self.count, self.since) = (Parts::default(), 0, now);
        self.played = (Duration::ZERO, 0);
        (self.steps, self.worked) = (steps, worked);
        data.map(|(name, datum)| (name.to_owned(), datum)).into()
    }

    /// Writes the numbers over the game when it is time for new ones. True if it was.
    pub fn renew(&mut self, now: Instant, session: &mut Session) -> Result<bool> {
        if now - self.since < AGAIN {
            return Ok(false);
        }
        let mut data = self.counted(now, session.play.clock().steps());
        let tells = session.play.plugins.world().parameters.value(TELLS);
        if tells == 0.0 {
            session.drawer.write_over(None)?;
            return Ok(true);
        }
        data.insert("all".to_owned(), Datum::Number(f64::from(u8::from(tells == MOST))));
        data.extend(about(session));
        let can_write = session.can_write()?;
        let world = session.play.plugins.world();
        let machine = world.module.as_ref().map(|module| &module.machine);
        let speech = Speech {
            words: &|name| machine.and_then(|machine| machine.words.text(name)).map(str::to_owned),
            language: machine.map_or(session.texts(), |machine| &machine.words.language),
            taken: &|_| false,
        };
        let pages = machine.map_or(&self.pages, |machine| &machine.pages);
        self.screens.show(pages, NAME, Some((&data, &speech)));
        session.drawer.write_over(can_write.then_some(&self.screens))?;
        Ok(true)
    }

    /// Tells more, or nothing after everything, from now on and the next time that the game is started.
    pub fn turn(&mut self, session: &mut Session) -> Result<()> {
        let tells = session.play.plugins.world().parameters.value(TELLS);
        let next = if tells >= MOST { 0.0 } else { tells + 1.0 };
        session.play.plugins.set(ENGINE, TELLS, Choice::Number(next))?;
        // Whoever has pressed the key sees at once what it did.
        self.since -= AGAIN.min(self.since.elapsed());
        Ok(())
    }
}

/// Tells so much while the game runs, whatever the player has chosen.
pub fn tell(session: &mut Session, tells: f64) -> Result<()> {
    session.play.plugins.change(ENGINE, TELLS, Choice::Number(tells))?;
    Ok(())
}

/// People that are alive, all people, horses that are alive, and what flies.
fn people(world: &World) -> Option<[usize; 4]> {
    let mission = world.module.as_ref()?.machine.mission.as_ref()?;
    let agents = &mission.agents;
    let count = |kind: Kind, all: bool| {
        let of_kind = agents.iter().filter(|id| agents.kinds[*id] == kind);
        of_kind.filter(|id| all || agents.is_alive(*id)).count()
    };
    let flying = mission.missiles.iter().filter(|missile| !missile.lies).count();
    Some([count(Kind::Human, false), count(Kind::Human, true), count(Kind::Horse, false), flying])
}

/// A number with its thousands or millions in short.
fn short(number: u64) -> String {
    match number {
        1_000_000.. => format!("{:.1}M", number as f64 / 1e6),
        10_000.. => format!("{:.0}k", number as f64 / 1e3),
        _ => number.to_string(),
    }
}

/// What the game is busy with.
fn about(session: &Session) -> Data {
    let world = session.play.plugins.world();
    let drawer = &session.drawer;
    let [width, height] = drawer.size();
    let (card_name, api) = drawer.card_and_api();
    let [eye, _] = drawer.eye();
    let people = people(&world);
    let [alive, all, horses, missiles] = people.unwrap_or_default();
    let [draws, all_draws, triangles] = drawer.drawn();
    let running =
        session.play.plugins.plugins().filter(|plugin| *plugin.status == Status::Running).count();
    let texts = [
        ("draws", short(draws)),
        ("all_draws", short(all_draws)),
        ("triangles", short(triangles)),
        ("people", alive.to_string()),
        ("all_people", all.to_string()),
        ("horses", horses.to_string()),
        ("missiles", missiles.to_string()),
        ("memory", format!("{:.0}", memory::megabytes())),
        ("lua", format!("{:.0}", session.play.plugins.memory() as f64 / f64::from(1 << 20))),
        ("plugins", running.to_string()),
        ("where", session.place_name().unwrap_or_else(|| "-".to_owned())),
        ("x", format!("{:.1}", eye.x)),
        ("y", format!("{:.1}", eye.y)),
        ("z", format!("{:.1}", eye.z)),
        ("version", VERSION.to_owned()),
        ("module", session.module_name().unwrap_or("-").to_owned()),
        ("card_name", card_name.to_owned()),
        ("api", api_name(api).to_owned()),
        ("width", width.to_string()),
        ("height", height.to_string()),
    ];
    let has_mission = Datum::Number(f64::from(u8::from(people.is_some())));
    let texts = texts.map(|(name, text)| (name.to_owned(), Datum::Text(text)));
    texts.into_iter().chain([("has_mission".to_owned(), has_mission)]).collect()
}

fn api_name(api: Api) -> &'static str {
    match api {
        Api::Vulkan => "Vulkan",
        Api::Direct3d11 => "Direct3D 11",
    }
}

/// What the window is called: the engine with its version, what is played, and what draws it.
pub fn title(session: &Session) -> String {
    let (_, api) = session.drawer.card_and_api();
    let module = session.module_name().map(|name| format!(" · {name}")).unwrap_or_default();
    format!("OpenWarband {VERSION}{module} · {}", api_name(api))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(pictures: &[u64]) -> (Performance, Instant) {
        let start = Instant::now();
        let mut performance = Performance::new(start);
        for ms in pictures {
            performance.played(Duration::from_millis(ms / 2), 1);
            performance.add(Duration::from_millis(*ms), Parts::default());
        }
        (performance, start + Duration::from_millis(pictures.iter().sum()))
    }

    fn text(data: &Data, name: &str) -> String {
        match &data[name] {
            Datum::Text(text) => text.clone(),
            other => panic!("{name} is {other:?}"),
        }
    }

    #[test]
    fn a_stutter_shows_in_the_slowest_pictures_and_not_in_the_rate() {
        let mut pictures = vec![10; 196];
        pictures.extend([100; 4]);
        let (mut performance, now) = after(&pictures);
        let data = performance.counted(now, 142);
        assert_eq!([text(&data, "rate"), text(&data, "low")], ["85", "10"]);
        assert_eq!([text(&data, "steps"), text(&data, "speed")], ["60", "100"]);
        assert_eq!(text(&data, "game"), "5.9");
    }

    #[test]
    fn every_number_begins_anew_with_the_next_time() {
        let (mut performance, now) = after(&[20; 50]);
        performance.counted(now, 60);
        performance.add(Duration::from_millis(500), Parts::default());
        let data = performance.counted(now + Duration::from_millis(500), 60);
        assert_eq!([text(&data, "rate"), text(&data, "speed")], ["2", "0"]);
    }

    /// Everything that is on the screen, in this language.
    fn written(tells: f64, language: &str) -> Vec<String> {
        let (mut performance, now) = after(&[10; 300]);
        let mut data = performance.counted(now, 180);
        let names = [
            "draws",
            "all_draws",
            "triangles",
            "people",
            "all_people",
            "horses",
            "missiles",
            "memory",
            "lua",
            "plugins",
            "where",
            "x",
            "y",
            "z",
            "version",
            "module",
            "card_name",
            "api",
            "width",
            "height",
        ];
        data.extend(names.map(|name| (name.to_owned(), Datum::Text(format!("<{name}>")))));
        data.insert("all".to_owned(), Datum::Number(f64::from(u8::from(tells == MOST))));
        data.insert("has_mission".to_owned(), Datum::Number(1.0));
        let speech = Speech { words: &|_| None, language, taken: &|_| false };
        performance.screens.show(&performance.pages, NAME, Some((&data, &speech)));
        let screens = performance.screens.screens();
        let parts = screens.iter().flat_map(|screen| screen.parts());
        let texts = parts.filter(|part| matches!(part.kind, openwarband_screens::Kind::Text(_)));
        texts.map(|part| part.text.to_string()).collect()
    }

    #[test]
    fn the_player_chooses_how_much_is_told() {
        assert_eq!(written(1.0, "en"), ["100 FPS"]);
        for (language, line) in [("en", "People <people> of <all_people>"), ("cns", "人")] {
            let all = written(MOST, language);
            assert_eq!(all[0], "100 FPS");
            assert!(all.iter().any(|text| text.contains(line)), "{language}: {all:?}");
            assert!(all.iter().any(|text| text.contains("<card_name> · <api>")), "{all:?}");
        }
    }
}
