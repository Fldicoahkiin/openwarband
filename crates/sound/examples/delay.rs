//! Measures how long a sound takes from the command to the speakers.
//!
//!     cargo run --release -p openwarband-sound --example delay [voices]
//!
//! Every quarter of a second it starts a click that nobody can hear, 60 dB down, and records what the
//! system plays. The recording says when the click left the system's own mixer. What the sound card
//! and the speakers add on top, no program can see. Works on Windows, where an output can be
//! recorded. Other sounds must be quiet.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use openwarband_sound::{Clip, Command, Speaker, Start, VoiceId};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CLICKS: usize = 40;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let voices: u64 = std::env::args().nth(1).map_or(Ok(0), |text| text.parse())?;
    let mut speaker = Speaker::new();
    let start = Instant::now();
    while speaker.report().device.is_none() {
        if start.elapsed() > Duration::from_secs(3) {
            return Err(speaker.report().trouble.unwrap_or("no device".into()).into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // Voices that keep the mixer busy with nothing to hear.
    let nothing = Arc::new(Clip::new(44_100, 1, &[0; 44_100])?);
    for number in 0..voices {
        let start = Start::new(VoiceId(1_000_000 + number), nothing.clone());
        speaker.send(Command::Start(Start { looped: true, pitch: 1.03, ..start }));
    }

    let output = cpal::default_host().default_output_device().ok_or("no device")?;
    let config = output.default_output_config()?;
    let (rate, channels) = (config.sample_rate(), usize::from(config.channels()));
    // The moment at which each loud sample was recorded, by the clock of this program.
    let heard: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let keep = heard.clone();
    let record = move |samples: &[f32], info: &cpal::InputCallbackInfo| {
        let time = info.timestamp();
        let age = time.callback.saturating_duration_since(time.capture);
        let begin = Instant::now().checked_sub(age);
        for (n, frame) in samples.chunks_exact(channels).enumerate() {
            if frame[0].abs() > 0.0004
                && let Some(begin) = begin
                && let Ok(mut heard) = keep.lock()
            {
                heard.push(begin + Duration::from_secs_f64(n as f64 / f64::from(rate)));
            }
        }
    };
    let trouble = |error| eprintln!("{error}");
    let recorder = output.build_input_stream(config.config(), record, trouble, None)?;
    recorder.play()?;
    std::thread::sleep(Duration::from_millis(500));

    let click = Arc::new(Clip::new(rate, 1, &vec![33; rate as usize / 1000])?);
    let mut delays = vec![];
    for number in 0..CLICKS {
        if let Ok(mut heard) = heard.lock() {
            heard.clear();
        }
        let sent = Instant::now();
        speaker.send(Command::Start(Start::new(VoiceId(number as u64), click.clone())));
        // Not in step with the device.
        std::thread::sleep(Duration::from_micros(250_000 + number as u64 * 1_370));
        let first =
            heard.lock().ok().and_then(|heard| heard.iter().find(|at| **at > sent).copied());
        delays.extend(first.map(|at| (at - sent).as_secs_f64() * 1e3));
    }
    let report = speaker.report();
    println!(
        "{:?} {} Hz, {} at a time, {} voices",
        report.device, report.rate, report.frames, report.voices
    );
    let middle = |mut list: Vec<f64>| {
        list.sort_by(f64::total_cmp);
        let at = |share: f64| {
            list.get((share * (list.len() as f64 - 1.0)) as usize).copied().unwrap_or(0.0)
        };
        format!(
            "{} clicks, milliseconds: least {:.1}, middle {:.1}, most {:.1}",
            list.len(),
            at(0.0),
            at(0.5),
            at(1.0)
        )
    };
    println!("recorded: {}", middle(delays));
    println!(
        "as the system says: {}",
        middle(report.delays.iter().map(|d| f64::from(*d) * 1e3).collect())
    );
    Ok(())
}
