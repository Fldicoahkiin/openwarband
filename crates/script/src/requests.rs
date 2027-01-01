//! Requests of scripts to web pages. Whoever runs the engine decides whether to send them, and brings the answers.

use crate::{
    machine::{Does, Given, Machine},
    shown::or,
    text::{MOST_TEXT, within},
};
use openwarband_words::say;

const MOST_REQUESTS: usize = 256;

/// Seconds, if a script does not say how long it waits, as in `[Http]` of WSE2, and at most.
const PATIENCE: i64 = 10;
const MOST_PATIENCE: i64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Counts up, and says which request an answer belongs to.
    pub number: u64,
    pub url: String,
    pub agent: String,
    /// What a form sends. Without it, the page is only asked for.
    pub post: Option<String>,
    pub seconds: i64,
    /// The scripts for an answer and for a failure.
    then: [Option<i64>; 2],
    is_whole: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Requests {
    count: u64,
    asked: Vec<Request>,
    /// Those that somebody has taken, until he brings their answers.
    sent: Vec<Request>,
}

impl Machine {
    /// Takes the requests that scripts have made, in their order.
    pub fn take_requests(&mut self) -> Vec<Request> {
        let asked = std::mem::take(&mut self.requests.asked);
        self.requests.sent.extend(asked.iter().cloned());
        asked
    }

    /// Brings the answer to a request, or says that there is none. The scripts that it has named run.
    pub fn answer_request(&mut self, number: u64, answer: Option<&str>) {
        let sent = &mut self.requests.sent;
        let Some(at) = sent.iter().position(|request| request.number == number) else { return };
        let request = sent.remove(at);
        let [then, fails] = request.then.map(|number| {
            let number = usize::try_from(number?).ok()?;
            self.program().script(number)
        });
        let Some(answer) = answer else {
            if let Some(fails) = fails {
                self.run(fails, &[]);
            }
            return;
        };
        let counts = match request.is_whole {
            true => {
                self.state.strings[0] = within(answer, MOST_TEXT).to_owned();
                vec![]
            }
            false => self.split_answer(answer).to_vec(),
        };
        if let Some(then) = then {
            self.run(then, &counts);
        }
    }

    fn ask_for(&mut self, v: Given, post: Option<String>, first: usize) -> bool {
        let waiting = self.requests.asked.len() + self.requests.sent.len();
        if waiting >= MOST_REQUESTS {
            return self.stop_for(say!(
                "{waiting} requests to web pages wait for their answers",
                "已有 {waiting} 个网络请求在等回复"
            ));
        }
        let script =
            |at: usize| if at < v.count { Some(self.get(v, at)).filter(|n| *n >= 0) } else { None };
        let then = [script(first), script(first + 1)];
        let is_whole = or(self, v, first + 2, 0) != 0;
        let seconds = match or(self, v, first + 3, 0) {
            ..=0 => PATIENCE,
            seconds => seconds.min(MOST_PATIENCE),
        };
        let (Some(url), Some(agent)) = (self.known_text(v, 0), self.known_text(v, 1)) else {
            return true;
        };
        self.requests.count += 1;
        let number = self.requests.count;
        self.requests.asked.push(Request { number, url, agent, post, seconds, then, is_whole });
        true
    }
}

/// Replaces everything but letters, digits and a few signs by its code.
fn encoded(text: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte);
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if plain(byte) { out.push(byte.into()) } else { out += &format!("%{byte:02X}") }
    }
    out
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("send_message_to_url_advanced", |m, v| m.ask_for(v, None, 2)),
    ("send_post_message_to_url_advanced", |m, v| {
        let post = m.known_text(v, 2);
        post.is_none_or(|post| m.ask_for(v, Some(post), 3))
    }),
    // Answers come as soon as somebody brings them.
    ("process_advanced_url_messages", |_, _| true),
    ("str_encode_url", |m, v| {
        let register = usize::try_from(m.get(v, 0)).ok();
        let Some(text) = register.and_then(|at| m.state.strings.get(at)) else { return true };
        if m.claim(&[text.len()], 3).is_none() {
            return false;
        }
        let encoded = register.and_then(|at| m.state.strings.get(at)).map(|text| encoded(text));
        m.put_text(v, 0, encoded.unwrap_or_default());
        true
    }),
];

#[cfg(test)]
mod tests {
    #[test]
    fn signs_that_mean_something_in_an_address_are_replaced() {
        assert_eq!(super::encoded("a b&c=1/王~"), "a%20b%26c%3D1%2F%E7%8E%8B~");
    }
}
