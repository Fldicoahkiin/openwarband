//! Values between two samples: a sinc under a Kaiser window.
//!
//! A clip that is played faster holds tones which are too high for what comes out. They would come
//! back as other tones, so there are kernels that leave them out, for some speeds. Tones just above
//! the edge, up to 1.4 times of it, are only made quieter: a sharper edge takes longer kernels.

/// Samples of the clip that count for one that comes out.
pub const TAPS: usize = 24;
/// Places between two samples for which there are shares. In between, a straight line does.
const PHASES: usize = 128;
/// Kernels for each octave, and octaves.
const FINE: usize = 4;
const OCTAVES: usize = 3;
/// How far the window keeps other tones down. This is about 70 dB.
const BETA: f64 = 7.0;

pub struct Table([[f32; TAPS]; PHASES + 1]);

pub struct Kernels(Vec<Table>);

/// The modified Bessel function of order 0.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for n in 1..30 {
        term *= (x / 2.0 / f64::from(n)).powi(2);
        sum += term;
    }
    sum
}

impl Kernels {
    pub fn new() -> Self {
        let table = |n: usize| {
            let cut = 0.5f64.powf(n as f64 / FINE as f64);
            Table(std::array::from_fn(|phase| {
                let half = TAPS as f64 / 2.0;
                let shares: [f64; TAPS] = std::array::from_fn(|tap| {
                    let x = tap as f64 - (half - 1.0) - phase as f64 / PHASES as f64;
                    let turn = std::f64::consts::PI * x * cut;
                    let sinc = if x == 0.0 { 1.0 } else { turn.sin() / turn };
                    let edge = (1.0 - (x / half).powi(2)).max(0.0).sqrt();
                    sinc * bessel(BETA * edge) / bessel(BETA)
                });
                // An even sound stays exactly as loud as it is.
                let sum: f64 = shares.iter().sum();
                let exact = n == 0 && matches!(phase, 0 | PHASES);
                shares.map(|share| if exact { share.round() as f32 } else { (share / sum) as f32 })
            }))
        };
        Self((0..=FINE * OCTAVES).map(table).collect())
    }

    /// For clips of which `step` frames go by for each one that comes out.
    pub fn for_step(&self, step: f32) -> &Table {
        let n = (step.max(1.0).log2() * FINE as f32 - 1e-3).ceil().max(0.0) as usize;
        &self.0[n.min(self.0.len() - 1)]
    }
}

impl Table {
    /// Shares of the samples around a place, which lies `part` of the way to the next one.
    pub fn at(&self, part: f32) -> [f32; TAPS] {
        let place = part.clamp(0.0, 1.0) * PHASES as f32;
        let phase = (place as usize).min(PHASES - 1);
        let rest = place - phase as f32;
        let (a, b) = (&self.0[phase], &self.0[phase + 1]);
        std::array::from_fn(|tap| a[tap] + (b[tap] - a[tap]) * rest)
    }
}
