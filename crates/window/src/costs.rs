//! What pictures and plugins have cost, over any length of time in the same amount of memory.

use openwarband_play::{Compiler, Spent};
use openwarband_words::{Words, say};
use std::{collections::BTreeMap, rc::Rc, time::Duration};

/// Each part of a [`Spread`] ends this much after the one before.
const WIDTH: f64 = 1.02;
/// Enough of them for everything up to two minutes.
const PARTS: usize = 940;

/// How long something took, many times.
pub struct Spread {
    parts: Vec<u32>,
    count: u64,
    most: Duration,
}

impl Default for Spread {
    fn default() -> Self {
        Self { parts: vec![0; PARTS], count: 0, most: Duration::ZERO }
    }
}

impl Spread {
    pub fn add(&mut self, time: Duration) {
        let microseconds = time.as_secs_f64() * 1e6;
        let part = (microseconds.max(1.0).ln() / WIDTH.ln()).ceil() as usize;
        let part = &mut self.parts[part.min(PARTS - 1)];
        *part = part.saturating_add(1);
        self.count += 1;
        self.most = self.most.max(time);
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn most(&self) -> Duration {
        self.most
    }

    /// The time within which this share of all lies, two hundredths too long at most.
    pub fn within(&self, share: f64) -> Duration {
        let wanted = (self.count as f64 * share).ceil() as u64;
        let mut sum = 0;
        let part = self.parts.iter().position(|part| {
            sum += u64::from(*part);
            sum >= wanted
        });
        let end =
            part.map_or(self.most, |part| Duration::from_secs_f64(WIDTH.powi(part as i32) / 1e6));
        end.min(self.most)
    }
}

/// How many of the longest calls are told one by one.
const LONGEST: usize = 5;

/// The calls of one plugin.
#[derive(Default)]
struct Calls {
    times: Spread,
    compiler: Compiler,
    /// The longest first, each with the number of its step.
    longest: Vec<(u64, Spent)>,
}

/// What each plugin has cost in steps, and before pictures.
#[derive(Default)]
pub struct Costs(BTreeMap<(Rc<str>, bool), Calls>);

impl Costs {
    pub fn add(&mut self, spent: Vec<Spent>, now: u64) {
        for spent in spent {
            let calls = self.0.entry((spent.plugin.clone(), spent.step.is_none())).or_default();
            calls.times.add(spent.time);
            calls.compiler.compiled += spent.compiler.compiled;
            calls.compiler.given_up += spent.compiler.given_up;
            calls.compiler.thrown_away += spent.compiler.thrown_away;
            let place = calls.longest.partition_point(|(_, other)| other.time >= spent.time);
            if place < LONGEST {
                calls.longest.insert(place, (spent.step.unwrap_or(now), spent));
                calls.longest.truncate(LONGEST);
            }
        }
    }

    pub fn print(&self) {
        let told = |c: &Compiler| {
            let Compiler { compiled, given_up, thrown_away, at } = c;
            let at = at.as_ref().map_or_else(Words::default, |at| say!(" at {at}", "（在 {at}）"));
            say!(
                "compiled {compiled}, gave up {given_up}{at}, threw all away {thrown_away}",
                "编译 {compiled} 段，放弃 {given_up} 次{at}，全部丢掉 {thrown_away} 次",
                at = at
            )
        };
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        for ((plugin, picture), calls) in &self.0 {
            let [middle, most] = [0.5, 0.99].map(|share| ms(calls.times.within(share)));
            let what = match picture {
                true => say!("before a picture", "出图之前"),
                false => say!("in a step", "每一步"),
            };
            let line = say!(
                "{plugin} {what}: {middle:.3} ms, 99 of 100 within {most:.3}",
                "{plugin} {what}：{middle:.3} 毫秒，一百次里九十九次在 {most:.3} 以内",
                what = what
            );
            println!("{line}");
            let all = say!("in all: {told}", "一共：{told}", told = told(&calls.compiler));
            println!("    {all}");
            for (step, Spent { time, worked, compiler, .. }) in &calls.longest {
                let (time, worked) = (ms(*time), ms(*worked));
                let line = say!(
                    "{time:.2} ms in step {step}, {worked:.0} of them on the processor: {told}",
                    "第 {step} 步 {time:.2} 毫秒，其中占用处理器 {worked:.0}：{told}",
                    told = told(compiler)
                );
                println!("    {line}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_of_many_times_are_found() {
        let mut spread = Spread::default();
        (1..=1000).for_each(|n| spread.add(Duration::from_micros(n * 100)));
        for (share, wanted) in [(0.5, 50.0), (0.99, 99.0), (1.0, 100.0)] {
            let found = spread.within(share).as_secs_f64() * 1e3;
            assert!((wanted..=wanted * 1.021).contains(&found), "{share}: {found}");
        }
        assert_eq!((spread.count(), spread.most()), (1000, Duration::from_millis(100)));
    }

    #[test]
    fn times_beyond_every_part_count_too() {
        let mut spread = Spread::default();
        spread.add(Duration::ZERO);
        spread.add(Duration::from_secs(5000));
        assert!(spread.within(1.0) > Duration::from_secs(100));
        assert_eq!((spread.within(0.5), spread.count()), (Duration::from_micros(1), 2));
        assert_eq!(Spread::default().within(0.5), Duration::ZERO);
    }

    #[test]
    fn the_longest_calls_are_kept_in_order() {
        let mut costs = Costs::default();
        let spent = |step: u64, ms: u64| Spent {
            plugin: "one".into(),
            step: Some(step),
            time: Duration::from_millis(ms),
            worked: Duration::ZERO,
            compiler: Compiler::default(),
        };
        costs.add([3, 9, 1, 7, 8, 2, 6].iter().zip(1..).map(|(ms, n)| spent(n, *ms)).collect(), 0);
        let calls = &costs.0[&("one".into(), false)];
        let steps: Vec<u64> = calls.longest.iter().map(|(step, _)| *step).collect();
        assert_eq!((steps, calls.times.count()), (vec![2, 5, 4, 7, 1], 7));
    }
}
