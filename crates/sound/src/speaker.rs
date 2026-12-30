//! The way from commands to the speakers.
//!
//! A thread of its own looks after the device. While there is none it goes on taking voices forward
//! by the clock and tries again now and then, so that nothing else has to care: a voice that was
//! started before headphones are pulled out ends when it would have ended, and a long one goes on in
//! the middle when there is a device again.

mod system;

use crate::{Clip, Command, Mixer, Result};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    any::Any,
    sync::{
        Arc, Mutex, TryLockError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Commands that wait for the next samples. More are lost, which only a thread that never gets to
/// run can bring about.
const WAITING: usize = 4096;
/// How often the thread looks after the device.
const LOOK: Duration = Duration::from_millis(20);
/// Between two attempts to find a device.
const AGAIN: Duration = Duration::from_millis(500);
/// A device that has asked for nothing for so long has gone without a word.
const DEAF: Duration = Duration::from_secs(2);
/// Starts whose delay is kept.
const DELAYS: usize = 512;

/// How it goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The name of the device, if there is one.
    pub device: Option<String>,
    /// Why there is none, or what the last one said before it went.
    pub trouble: Option<String>,
    /// Samples a second, and moments that the device asks for at a time.
    pub rate: u32,
    pub frames: u32,
    /// How often a device was found.
    pub opened: u32,
    pub voices: u32,
    /// Commands that got lost.
    pub lost: u64,
    /// Seconds from [`Speaker::send`] to the moment at which the system says that the first sample
    /// can be heard, for the last voices that were started.
    pub delays: Vec<f32>,
}

struct Order {
    sent: Instant,
    command: Command,
}

/// What the thread that feeds the device works on.
struct Desk {
    mixer: Mixer,
    orders: Consumer<Order>,
    spent: Producer<Arc<Clip>>,
    delays: Producer<f32>,
}

struct Opened {
    name: String,
    rate: u32,
    /// Lives as long as the device is used.
    stream: Box<dyn Any>,
}

/// What a device has to do with this side.
#[derive(Clone)]
struct Line {
    desk: Arc<Mutex<Desk>>,
    /// The device has gone, and why.
    gone: Arc<Mutex<Option<String>>>,
    /// Counts how often it has asked for samples.
    asked: Arc<AtomicU64>,
    frames: Arc<AtomicU64>,
}

/// Finds a device and lets it ask for samples. Called on the thread that looks after it.
type Open = Box<dyn FnMut(&Line) -> Result<Opened> + Send>;

pub struct Speaker {
    orders: Producer<Order>,
    lost: u64,
    quit: Arc<AtomicBool>,
    report: Arc<Mutex<Report>>,
    thread: Option<JoinHandle<()>>,
}

impl Speaker {
    /// Plays on the device that the system prefers, and on the next one when that changes. This
    /// never fails: without a device, [`Self::report`] says why.
    pub fn new() -> Self {
        Self::with(Box::new(system::open))
    }

    fn with(open: Open) -> Self {
        let (orders, waiting) = RingBuffer::new(WAITING);
        let (spent, back) = RingBuffer::new(WAITING);
        let (delays, measured) = RingBuffer::new(DELAYS);
        let quit = Arc::new(AtomicBool::new(false));
        let report = Arc::new(Mutex::new(Report::default()));
        let desk = Desk { mixer: Mixer::new(48_000), orders: waiting, spent, delays };
        let keeper = Keeper {
            line: Line {
                desk: Arc::new(Mutex::new(desk)),
                gone: Arc::default(),
                asked: Arc::default(),
                frames: Arc::default(),
            },
            back,
            measured,
            report: report.clone(),
            quit: quit.clone(),
        };
        let thread = std::thread::Builder::new().name("openwarband sound".into());
        let thread = thread.spawn(move || keeper.keep(open));
        if let Err(error) = &thread
            && let Ok(mut report) = report.lock()
        {
            report.trouble = Some(error.to_string());
        }
        Self { orders, lost: 0, quit, report, thread: thread.ok() }
    }

    /// Hands over a command. It counts from the next samples that the device asks for.
    pub fn send(&mut self, command: Command) {
        if self.orders.push(Order { sent: Instant::now(), command }).is_err() {
            self.lost += 1;
        }
    }

    pub fn report(&self) -> Report {
        let report = self.report.lock().map(|report| report.clone()).unwrap_or_default();
        Report { lost: self.lost, ..report }
    }
}

impl Default for Speaker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            // It panics only if a device does, and then there is nothing left to end.
            _ = thread.join();
        }
    }
}

impl Desk {
    /// Applies what has come in, and makes samples. `delay` is how long it takes until the first of
    /// them can be heard.
    fn make(&mut self, out: &mut [[f32; 2]], delay: Option<Duration>) {
        while let Ok(Order { sent, command }) = self.orders.pop() {
            if let (Command::Start(_), Some(delay)) = (&command, delay) {
                // If nobody has taken the last ones, this one is not missed.
                _ = self.delays.push((sent.elapsed() + delay).as_secs_f32());
            }
            self.mixer.apply(command);
        }
        self.mixer.render(out);
        // Freeing takes as long as it takes, so another thread does it.
        for clip in self.mixer.spent() {
            if let Err(rtrb::PushError::Full(clip)) = self.spent.push(clip) {
                drop(clip);
            }
        }
    }
}

impl Line {
    /// Fills what a device has asked for. The other threads hold the desk only while there is no
    /// device, so this never waits.
    fn feed<T: Copy>(
        &self,
        out: &mut [T],
        channels: usize,
        delay: Duration,
        sample: impl Fn(f32) -> T,
    ) {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.frames.store((out.len() / channels.max(1)) as u64, Ordering::Relaxed);
        out.fill(sample(0.0));
        let mut desk = match self.desk.try_lock() {
            Ok(desk) => desk,
            Err(TryLockError::Poisoned(desk)) => desk.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        let mut frames = [[0.0; 2]; 256];
        for part in out.chunks_mut(256 * channels.max(1)) {
            let frames = &mut frames[..part.len() / channels.max(1)];
            desk.make(frames, Some(delay));
            for (place, frame) in part.chunks_exact_mut(channels.max(1)).zip(frames) {
                match place {
                    [one] => *one = sample((frame[0] + frame[1]) * 0.5),
                    [left, right, ..] => (*left, *right) = (sample(frame[0]), sample(frame[1])),
                    [] => {}
                }
            }
        }
    }

    fn lose(&self, why: String) {
        if let Ok(mut gone) = self.gone.lock() {
            gone.get_or_insert(why);
        }
    }
}

/// The thread that looks after the device.
struct Keeper {
    line: Line,
    back: Consumer<Arc<Clip>>,
    measured: Consumer<f32>,
    report: Arc<Mutex<Report>>,
    quit: Arc<AtomicBool>,
}

impl Keeper {
    fn keep(mut self, mut open: Open) {
        while !self.quit.load(Ordering::Relaxed) {
            if let Ok(mut gone) = self.line.gone.lock() {
                *gone = None;
            }
            match open(&self.line) {
                Ok(opened) => self.listen(opened),
                Err(error) => self.wait(error.to_string()),
            }
        }
    }

    fn tell(&self, tell: impl FnOnce(&mut Report)) {
        if let Ok(mut report) = self.report.lock() {
            tell(&mut report);
        }
    }

    /// While there is a device.
    fn listen(&mut self, opened: Opened) {
        let Opened { name, rate, stream } = opened;
        self.tell(|report| {
            report.opened += 1;
            (report.device, report.trouble, report.rate) = (Some(name), None, rate);
        });
        // Counted in looks: while the computer sleeps, nobody looks and no device asks.
        let (mut heard, mut looks) = (0, 0);
        let why = loop {
            if self.quit.load(Ordering::Relaxed) {
                break None;
            }
            let gone = self.line.gone.lock().ok().and_then(|mut gone| gone.take());
            if gone.is_some() {
                break gone;
            }
            let asked = self.line.asked.load(Ordering::Relaxed);
            if asked != heard {
                (heard, looks) = (asked, 0);
            } else if LOOK * looks > DEAF {
                break Some("the device does not ask for samples any more".into());
            }
            looks += 1;
            self.tidy();
            std::thread::park_timeout(LOOK);
        };
        drop(stream);
        self.tidy();
        self.tell(|report| (report.device, report.trouble) = (None, why));
    }

    /// While there is none. Voices go on as if somebody heard them.
    fn wait(&mut self, why: String) {
        self.tell(|report| (report.device, report.trouble) = (None, Some(why)));
        let start = Instant::now();
        let mut made = 0;
        let mut frames = [[0.0; 2]; 256];
        while start.elapsed() < AGAIN && !self.quit.load(Ordering::Relaxed) {
            {
                let desk = self.line.desk.lock();
                let mut desk = desk.unwrap_or_else(|poisoned| poisoned.into_inner());
                let rate = f64::from(desk.mixer.rate());
                let due = (start.elapsed().min(AGAIN).as_secs_f64() * rate) as usize;
                while made < due {
                    let count = (due - made).min(frames.len());
                    desk.make(&mut frames[..count], None);
                    made += count;
                }
            }
            self.tidy();
            std::thread::park_timeout(LOOK);
        }
    }

    /// Frees clips and takes in what was measured.
    fn tidy(&mut self) {
        while self.back.pop().is_ok() {}
        let voices = self.line.desk.try_lock().map(|desk| desk.mixer.voices() as u32);
        let frames = self.line.frames.load(Ordering::Relaxed) as u32;
        let measured = &mut self.measured;
        if let Ok(mut report) = self.report.lock() {
            while let Ok(delay) = measured.pop() {
                if report.delays.len() == DELAYS {
                    report.delays.remove(0);
                }
                report.delays.push(delay);
            }
            report.frames = frames;
            report.voices = voices.unwrap_or(report.voices);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Error, Start, VoiceId};
    use std::sync::atomic::AtomicU32;

    fn clip(seconds: f32) -> Arc<Clip> {
        Arc::new(Clip::new(8_000, 1, &vec![9_000; (seconds * 8_000.0) as usize]).unwrap())
    }

    /// Waits until the report says so.
    fn wait_for(speaker: &Speaker, what: impl Fn(&Report) -> bool) -> Report {
        let start = Instant::now();
        loop {
            let report = speaker.report();
            if what(&report) {
                return report;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{report:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A device that asks for ten milliseconds at a time, and keeps what it gets.
    struct Fake {
        quit: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.quit.store(true, Ordering::Relaxed);
            self.thread.take().unwrap().join().unwrap();
        }
    }

    impl Fake {
        fn open(line: &Line, name: &str, heard: Arc<Mutex<Vec<f32>>>) -> Opened {
            let (line, quit) = (line.clone(), Arc::new(AtomicBool::new(false)));
            let until = quit.clone();
            let thread = std::thread::spawn(move || {
                while !until.load(Ordering::Relaxed) {
                    let mut out = [0.0f32; 960];
                    line.feed(&mut out, 2, Duration::from_millis(5), |v| v);
                    heard.lock().unwrap().extend(out);
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
            let stream = Box::new(Self { quit, thread: Some(thread) });
            Opened { name: name.into(), rate: 48_000, stream }
        }
    }

    #[test]
    fn without_a_device_voices_end_when_they_would_have() {
        let nothing = |_: &Line| Err(Error::Device("nothing is plugged in".into()));
        let mut speaker = Speaker::with(Box::new(nothing));
        let clip = clip(0.3);
        let begin = Instant::now();
        speaker.send(Command::Start(Start::new(VoiceId(1), clip.clone())));
        // The speaker lets go of the clip when the voice has ended.
        let report =
            wait_for(&speaker, |report| report.voices == 0 && Arc::strong_count(&clip) == 1);
        assert!(begin.elapsed() > Duration::from_millis(250), "{:?}", begin.elapsed());
        assert_eq!((report.device, report.opened, report.voices), (None, 0, 0));
        assert!(report.trouble.unwrap().contains("nothing is plugged in"));
    }

    #[test]
    fn a_long_voice_goes_on_with_the_next_device() {
        let heard = Arc::new(Mutex::new(vec![]));
        let (keep, count) = (heard.clone(), Arc::new(AtomicU32::new(0)));
        let mut speaker = Speaker::with(Box::new(move |line: &Line| {
            let number = count.fetch_add(1, Ordering::Relaxed);
            if number == 0 {
                line.lose("pulled out".into());
            }
            Ok(Fake::open(line, &format!("device {number}"), keep.clone()))
        }));
        speaker.send(Command::Start(Start { looped: true, ..Start::new(VoiceId(1), clip(0.1)) }));
        let report = wait_for(&speaker, |report| report.opened > 1 && report.voices == 1);
        assert_ne!(report.device.as_deref(), Some("device 0"));
        heard.lock().unwrap().clear();
        wait_for(&speaker, |_| heard.lock().unwrap().len() > 2_000);
        assert!(heard.lock().unwrap().iter().all(|v| (v - 9_000.0 / 32_768.0).abs() < 1e-3));
    }

    #[test]
    fn a_device_that_falls_silent_is_replaced() {
        let count = Arc::new(AtomicU32::new(0));
        let speaker = Speaker::with(Box::new(move |line: &Line| {
            if count.fetch_add(1, Ordering::Relaxed) == 0 {
                return Ok(Opened { name: "deaf".into(), rate: 48_000, stream: Box::new(()) });
            }
            Ok(Fake::open(line, "good", Arc::default()))
        }));
        wait_for(&speaker, |report| report.device.as_deref() == Some("good"));
    }

    #[test]
    fn the_delay_of_a_start_is_known() {
        let open = |line: &Line| Ok(Fake::open(line, "", Arc::default()));
        let mut speaker = Speaker::with(Box::new(open));
        wait_for(&speaker, |report| report.opened > 0);
        let begin = Instant::now();
        speaker.send(Command::Start(Start::new(VoiceId(1), clip(0.1))));
        let report = wait_for(&speaker, |report| !report.delays.is_empty());
        // Five milliseconds are the device's own.
        let most = begin.elapsed().as_secs_f32() + 0.005;
        assert!((0.005..=most).contains(&report.delays[0]), "{:?}", report.delays);
    }
}
