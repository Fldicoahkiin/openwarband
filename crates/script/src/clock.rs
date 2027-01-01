//! Operations with clocks, the second kind of random numbers, and what the program around the game can do.

use crate::{
    campaign::Campaign,
    machine::{Does, Machine},
    outside::Options,
    state::State,
};
use openwarband_words::say;
use serde::{Deserialize, Serialize};

/// The generator MT19937 of Matsumoto and Nishimura, as `mtsrand` and `mtrand` know it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Twister {
    state: Vec<u32>,
    next: usize,
}

const COUNT: usize = 624;

impl Twister {
    fn new(seed: u32) -> Self {
        let mut state = vec![seed; COUNT];
        for at in 1..COUNT {
            let last = state[at - 1];
            state[at] = 1_812_433_253u32.wrapping_mul(last ^ (last >> 30)).wrapping_add(at as u32);
        }
        Self { state, next: COUNT }
    }

    /// Whether a file has brought one that works.
    pub(crate) fn is_whole(&self) -> bool {
        self.state.len() == COUNT
    }

    fn draw(&mut self) -> u32 {
        if self.next >= COUNT {
            for at in 0..COUNT {
                let mixed =
                    (self.state[at] & (1 << 31)) | (self.state[(at + 1) % COUNT] & !(1 << 31));
                let odd = if mixed & 1 == 0 { 0 } else { 0x9908_b0df };
                self.state[at] = self.state[(at + 397) % COUNT] ^ (mixed >> 1) ^ odd;
            }
            self.next = 0;
        }
        let mut drawn = self.state[self.next];
        self.next += 1;
        drawn ^= drawn >> 11;
        drawn ^= (drawn << 7) & 0x9d2c_5680;
        drawn ^= (drawn << 15) & 0xefc6_0000;
        drawn ^ (drawn >> 18)
    }

    /// A number from the first up to below the second, all with the same chance. If there is none, it is the first.
    fn between(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        let Ok(wide) = u32::try_from(high.wrapping_sub(low)) else {
            return low.wrapping_add(i64::from(self.draw()));
        };
        loop {
            let drawn = self.draw();
            // The last few numbers would make the first ones more frequent.
            if drawn / wide < u32::MAX / wide || u32::MAX % wide == wide - 1 {
                return low.wrapping_add(i64::from(drawn % wide));
            }
        }
    }
}

impl State {
    /// What the clock stands at that a timer goes by.
    fn clock_of(&self, timer: usize) -> f64 {
        if self.timers_of_game.contains(&timer) {
            self.milliseconds
        } else {
            self.mission_milliseconds
        }
    }
}

impl Machine {
    /// Whether there is a timer with this number. Otherwise that is written down.
    fn timer(&mut self, number: i64) -> Option<usize> {
        let timer = usize::try_from(number).ok().filter(|at| *at < self.state.timers.len());
        if timer.is_none() {
            self.wrong(say!("there is no timer {number}", "没有编号是 {number} 的计时器"));
        }
        timer
    }
}

/// The file of a saved game, by its place in the list.
pub fn saved_as(slot: i64) -> String {
    format!("save{slot:02}.json")
}

/// Milliseconds that scripts can have the game stand still for at once.
const MOST_SLEEP: f64 = 10_000.0;

/// The seed that the generator has if nobody gives one.
const USUAL: u32 = 5489;

/// The damage to the player counts as if it were at least so much. The slider of the original goes no further down.
const LEAST_DAMAGE: f64 = 0.1;
/// What it is worth that the player can save whenever he wants.
const SAVES: f64 = 0.75;

/// How hard the game is, in hundredths, by what the player has chosen. Couching a lance and choosing the side of a parry
/// are easy here, as they are in the original at the beginning.
fn rating(options: &Options) -> f64 {
    let damage = |hundredths: i64| hundredths as f64 / 100.0;
    let own = 1.0 + 0.15 * damage(options.damage_to_player).max(LEAST_DAMAGE).log2();
    let friends = 1.0 - 0.8 * (1.0 - damage(options.damage_to_friends));
    let combat = 1.0 - 0.09 * options.combat_ai as f64;
    let campaign = 1.0 - 0.15 * options.campaign_ai as f64;
    let size = 1.0 + 0.15 * (options.battle_size as f64 / 1000.0 - 0.5);
    let lance = 0.95;
    let speed = 0.9 + 0.05 * options.combat_speed as f64;
    (100.01 * SAVES * combat * campaign * friends * own * size * lance * speed).trunc()
}

impl Campaign {
    /// Counts how hard the game is for so long.
    pub(crate) fn rate(&mut self, milliseconds: f64, options: &Options) {
        self.rated[0] += milliseconds;
        self.rated[1] += milliseconds * rating(options);
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("mtsrand", |m, v| {
        m.state.twister = Some(Twister::new(m.get(v, 0) as u32));
        true
    }),
    ("mtrand", |m, v| {
        let (low, high) = (m.get(v, 1), m.get(v, 2));
        let twister = m.state.twister.get_or_insert_with(|| Twister::new(USUAL));
        let drawn = twister.between(low, high);
        m.put(v, 0, drawn);
        true
    }),
    // Whoever runs the game says what time it is, so that a recording can say the same.
    ("get_time", |m, v| {
        let [universal, local] = m.now;
        m.put(v, 0, if m.get(v, 1) != 0 { local } else { universal });
        true
    }),
    ("store_application_time", |m, v| {
        m.put(v, 0, m.state.milliseconds.round() as i64);
        true
    }),
    ("timer_reset", |m, v| {
        let Some(timer) = m.timer(m.get(v, 0)) else { return true };
        let (is_of_game, all) = (m.get(v, 1) != 0, &mut m.state.timers_of_game);
        _ = if is_of_game { all.insert(timer) } else { all.remove(&timer) };
        m.state.timers[timer] = m.state.clock_of(timer);
        true
    }),
    ("timer_get_elapsed_time", |m, v| {
        let Some(timer) = m.timer(m.get(v, 1)) else { return true };
        let passed = (m.state.clock_of(timer) - m.state.timers[timer]) / 1000.0;
        // The nearest second, and the lower one from right between two.
        m.put(v, 0, (passed - 0.5).ceil() as i64);
        true
    }),
    // No time passes for so long.
    ("sleep_ms", |m, v| {
        let more = m.get(v, 0).clamp(0, MOST_SLEEP as i64) as f64;
        m.sleeps = m.sleeps.map(|left| (left + more).min(MOST_SLEEP));
        true
    }),
    ("profiler_start", |m, _| {
        m.profiles = true;
        true
    }),
    ("profiler_stop", |m, _| {
        m.profiles = false;
        true
    }),
    ("profiler_is_recording", |m, _| m.profiles),
    ("profiler_mark", |m, v| {
        m.known_text(v, 0);
        true
    }),
    ("is_trial_version", |_, _| false),
    // Only a game without WSE answers that it holds.
    ("race_completed_by_player", |_, _| false),
    ("is_edit_mode_enabled", |m, _| m.options.edit_mode != 0),
    ("is_zoom_disabled", |m, _| {
        m.data().settings.get("disable_zoom").is_some_and(|value| value.trim() == "1")
    }),
    ("allow_ironman", |m, v| {
        m.state.campaign.allows_ironman = m.get(v, 0) != 0;
        true
    }),
    ("get_average_game_difficulty", |m, v| {
        let [played, points] = m.state.campaign.rated;
        let mean = if played > 0.0 { points / played } else { rating(&m.options) };
        m.put(v, 0, mean as i64);
        true
    }),
    ("order_flag_is_active", |_, _| false),
    ("set_random_seed", |m, v| {
        // With 0 there would be no others.
        m.state.random = u64::from(m.get(v, 0) as u32).max(1);
        true
    }),
    ("str_store_savegame_md5", |m, v| {
        let file = m.storage.as_ref().map(|folder| folder.join(saved_as(m.get(v, 1))));
        let bytes = file.and_then(|file| std::fs::read(file).ok());
        m.spend(bytes.as_ref().map_or(0, Vec::len));
        let sum = bytes.map(|bytes| crate::md5::md5(&bytes)).unwrap_or_default();
        m.put_text(v, 0, sum);
        true
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_hard_the_game_is_goes_by_the_choices_and_by_how_long_they_were_there() {
        let usual = Options::default();
        let hard = Options {
            damage_to_player: 100,
            damage_to_friends: 100,
            combat_ai: 0,
            campaign_ai: 0,
            combat_speed: 4,
            battle_size: 1000,
            ..usual.clone()
        };
        let easy = Options { damage_to_player: 0, damage_to_friends: 0, ..usual.clone() };
        assert_eq!([&usual, &hard, &easy].map(rating), [36.0, 84.0, 5.0]);
        let mut campaign = Campaign::default();
        campaign.rate(1000.0, &usual);
        campaign.rate(3000.0, &hard);
        assert_eq!(campaign.rated, [4000.0, 288_000.0]);
    }

    /// The ten thousandth number, by the standard of C++ for `mt19937`.
    #[test]
    fn it_draws_the_numbers_of_the_standard() {
        let mut twister = Twister::new(USUAL);
        let last = (0..10_000).map(|_| twister.draw()).last();
        assert_eq!(last, Some(4_123_659_995));
        let drawn: Vec<_> = (0..1000).map(|_| twister.between(-2, 3)).collect();
        assert!((-2..3).all(|number| drawn.contains(&number)));
        assert!(drawn.iter().all(|number| (-2..3).contains(number)));
    }
}
