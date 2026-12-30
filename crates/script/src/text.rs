//! Texts with places in them that are filled in, such as `{reg3}`.

/// What a text can ask for.
pub(crate) trait Fill {
    fn register(&self, number: usize) -> i64;
    fn string(&self, number: usize) -> &str;
    fn player(&self) -> &str;
    /// Whether the player is a woman, for `{sir/madam}`.
    fn female(&self) -> bool;
}

/// How many registers for numbers, texts and places there are.
pub(crate) const REGISTERS: usize = 128;

/// Bytes that a text may have. What goes beyond is cut off. WSE2 has no limit, and modules stay far below.
pub const MOST_TEXT: usize = 1 << 20;

/// Places within places. What is deeper stays as it is written.
const DEEPEST: usize = 32;

/// So much of a text as there is room for, without cutting a letter in two.
pub(crate) fn within(text: &str, room: usize) -> &str {
    &text[..text.floor_char_boundary(room)]
}

/// Adds to a text for as long as there is room.
fn push(out: &mut String, text: &str) {
    out.push_str(within(text, MOST_TEXT.saturating_sub(out.len())));
}

/// Where the brackets are that are closed again: the outermost ones only.
fn places(text: &str) -> Vec<(usize, usize)> {
    let (mut open, mut found) = (vec![], vec![]);
    for (at, letter) in text.bytes().enumerate() {
        match letter {
            b'{' => open.push(at),
            b'}' => {
                let Some(start) = open.pop() else { continue };
                // Those within this one are looked at when it is their turn.
                while found.last().is_some_and(|(inner, _)| *inner > start) {
                    found.pop();
                }
                found.push((start, at));
            }
            _ => {}
        }
    }
    found
}

/// Splits at the first of these signs that is not within brackets.
fn split(text: &str, sign: u8) -> Option<(&str, &str)> {
    let mut depth = 0;
    let at = text.bytes().position(|letter| {
        depth += i32::from(letter == b'{') - i32::from(letter == b'}');
        depth == 0 && letter == sign
    })?;
    Some((&text[..at], &text[at + 1..]))
}

/// Fills in a text. What comes out of a register is not looked at again.
pub(crate) fn fill(text: &str, with: &impl Fill, out: &mut String) {
    fill_within(within(text, MOST_TEXT), with, out, 0);
}

fn fill_within(text: &str, with: &impl Fill, out: &mut String, depth: usize) {
    if depth > DEEPEST {
        return push(out, text);
    }
    let mut at = 0;
    for (start, end) in places(text) {
        push(out, &text[at..start]);
        token(&text[start + 1..end], with, out, depth + 1);
        at = end + 1;
    }
    push(out, &text[at..]);
}

fn token(token: &str, with: &impl Fill, out: &mut String, depth: usize) {
    let number = |start: &str| -> Option<usize> { token.strip_prefix(start)?.parse().ok() };
    let literally = |out: &mut String| ["{", token, "}"].iter().for_each(|text| push(out, text));
    if token == "!" {
    } else if let Some((condition, choices)) = split(token, b'?') {
        let number = condition.strip_prefix("reg").and_then(|number| number.parse().ok());
        let (yes, no) = split(choices, b':').unwrap_or((choices, ""));
        match number {
            Some(number) if with.register(number) != 0 => fill_within(yes, with, out, depth),
            Some(_) => fill_within(no, with, out, depth),
            None => literally(out),
        }
    } else if let Some(register) = number("reg") {
        match register < REGISTERS {
            true => push(out, &with.register(register).to_string()),
            false => beyond(token, out),
        }
    } else if let Some(string) = number("s") {
        match string < REGISTERS {
            true => push(out, with.string(string)),
            false => beyond(token, out),
        }
    } else if token == "playername" {
        push(out, with.player());
    } else if let Some((man, woman)) = split(token, b'/') {
        fill_within(if with.female() { woman } else { man }, with, out, depth);
    } else {
        literally(out);
    }
}

/// As WSE2 1.1.5.9 says it.
fn beyond(token: &str, out: &mut String) {
    ["TOKEN EXCEEDS MAX REGISTERS: <", token, ">"].iter().for_each(|text| push(out, text));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Registers;

    impl Fill for Registers {
        fn register(&self, number: usize) -> i64 {
            [0, 1, -1, 5][number.min(3)]
        }

        fn string(&self, number: usize) -> &str {
            ["none", "{reg3}", "Praven"][number.min(2)]
        }

        fn player(&self) -> &str {
            "Mira"
        }

        fn female(&self) -> bool {
            true
        }
    }

    #[track_caller]
    fn filled(text: &str, wanted: &str) {
        let mut out = String::new();
        fill(text, &Registers, &mut out);
        assert_eq!(out, wanted, "{text}");
    }

    /// The first three groups were measured in WSE2 1.1.5.9.
    #[test]
    fn texts_are_filled_in_as_in_the_original() {
        filled("{reg0?A:B}{reg1?A:B}{reg2?A:B}", "BAA");
        filled("got {s1}", "got {reg3}");
        filled("{!}abc ab{!}c {s128}", "abc abc TOKEN EXCEEDS MAX REGISTERS: <s128>");
        filled("{reg3} men at {s2}, {playername}", "5 men at Praven, Mira");
        filled("Yes, {sir/madam}. {Brother/Sister}!", "Yes, madam. Sister!");
        filled("{reg1?you estimate:{s3} estimates}", "you estimate");
        filled("{reg0?you:{s2}} {reg1?{reg3}:}{reg0?s:}.", "Praven 5.");
        filled("{reg1?{sir/madam}:}", "madam");
    }

    #[test]
    fn a_text_is_cut_off_between_two_letters() {
        let mut out = "王".repeat(MOST_TEXT / 3 - 1);
        fill("{s2}王王", &Registers, &mut out);
        assert!(out.ends_with("王Prav") && out.len() == MOST_TEXT, "{}", out.len());
    }

    /// Every bracket would look for its end once more if they were not found all at once.
    #[test]
    fn brackets_without_an_end_take_no_time() {
        let many = "{".repeat(MOST_TEXT);
        filled(&many, &many);
        let deep = "{reg1?".repeat(5000) + &":}".repeat(5000);
        let mut out = String::new();
        fill(&deep, &Registers, &mut out);
        assert!(out.starts_with("{reg1?"), "what is too deep stays");
    }

    #[test]
    fn what_makes_no_sense_stays() {
        filled("{s2", "{s2");
        filled("a } b {what} {}", "a } b {what} {}");
        filled("{regx?a:b}", "{regx?a:b}");
    }
}
