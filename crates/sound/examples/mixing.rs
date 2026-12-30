//! Measures what mixing costs.
//!
//!     cargo run --release -p openwarband-sound --no-default-features --example mixing

use glam::Vec3;
use openwarband_sound::{Clip, Command, Mixer, Place, Start, VoiceId};
use std::{sync::Arc, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let noise = |n: i64| ((n * 48_271 % 65_536) - 32_768) as i16 / 8;
    let clip = Arc::new(Clip::new(44_100, 1, &(0..44_100).map(noise).collect::<Vec<_>>())?);
    for voices in [1, 32, 96] {
        let mut mixer = Mixer::new(48_000);
        for number in 0..voices {
            mixer.apply(Command::Start(Start {
                looped: true,
                place: Place::At(Vec3::new(number as f32, 5.0, 0.0)),
                pitch: 0.9 + number as f32 * 0.01,
                ..Start::new(VoiceId(number), clip.clone())
            }));
        }
        // Ten seconds, ten milliseconds at a time.
        let mut out = vec![[0.0; 2]; 480];
        let start = Instant::now();
        (0..1000).for_each(|_| mixer.render(&mut out));
        let share = start.elapsed().as_secs_f64() / 10.0;
        println!(
            "{voices} voices: {:.3} ms for 10 ms, {:.2} % of a processor",
            share * 10.0,
            share * 100.0
        );
    }
    Ok(())
}
