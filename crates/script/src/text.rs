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

/// The end of what has begun behind this opening bracket.
fn end(text: &str) -> Option<usize> {
    let mut depth = 1;
    text.char_indices().find_map(|(at, letter)| {
        depth += i32::from(letter == '{') - i32::from(letter == '}');
        (depth == 0).then_some(at)
    })
}

/// Splits at the first of these signs that is not within brackets.
fn split(text: &str, sign: char) -> Option<(&str, &str)> {
    let mut depth = 0;
    let at = text.char_indices().find(|(_, letter)| {
        depth += i32::from(*letter == '{') - i32::from(*letter == '}');
        depth == 0 && *letter == sign
    })?;
    Some((&text[..at.0], &text[at.0 + sign.len_utf8()..]))
}

/// Fills in a text. What comes out of a register is not looked at again.
pub(crate) fn fill(text: &str, with: &impl Fill, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(close) = end(rest) else {
            // Something that nobody has closed stays as it is.
            out.push('{');
            continue;
        };
        token(&rest[..close], with, out);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
}

fn token(token: &str, with: &impl Fill, out: &mut String) {
    let number = |start: &str| -> Option<usize> { token.strip_prefix(start)?.parse().ok() };
    if token == "!" {
    } else if let Some((condition, choices)) = split(token, '?') {
        let number = condition.strip_prefix("reg").and_then(|number| number.parse().ok());
        let (yes, no) = split(choices, ':').unwrap_or((choices, ""));
        match number {
            Some(number) if with.register(number) != 0 => fill(yes, with, out),
            Some(_) => fill(no, with, out),
            None => out.extend(["{", token, "}"]),
        }
    } else if let Some(register) = number("reg") {
        match register < REGISTERS {
            true => out.push_str(&with.register(register).to_string()),
            false => beyond(token, out),
        }
    } else if let Some(string) = number("s") {
        match string < REGISTERS {
            true => out.push_str(with.string(string)),
            false => beyond(token, out),
        }
    } else if token == "playername" {
        out.push_str(with.player());
    } else if let Some((man, woman)) = split(token, '/') {
        fill(if with.female() { woman } else { man }, with, out);
    } else {
        out.extend(["{", token, "}"]);
    }
}

/// As WSE2 1.1.5.9 says it.
fn beyond(token: &str, out: &mut String) {
    out.extend(["TOKEN EXCEEDS MAX REGISTERS: <", token, ">"]);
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
    fn what_makes_no_sense_stays() {
        filled("{s2", "{s2");
        filled("a } b {what} {}", "a } b {what} {}");
        filled("{regx?a:b}", "{regx?a:b}");
    }
}
