//! Operations that take texts apart and put them together, by the source of WSE 4.8.5.

use crate::{
    floats::leading,
    machine::{Does, Given, MOST_NAME, Machine},
    md5::md5,
    room::Growing,
    text::{MOST_TEXT, within},
};
use fancy_regex::{Captures, Regex, RegexBuilder};
use openwarband_words::{Words, say};

/// Bytes of a text that a regular expression looks at. Some expressions take the square of that in time.
const MOST_SEARCHED: usize = 1 << 16;

impl Machine {
    /// Puts what an operation has made of texts into a register.
    fn store_made(&mut self, given: Given, at: usize, text: &str) -> bool {
        let text = within(text, MOST_TEXT).to_owned();
        self.spend(text.len());
        self.put_text(given, at, text);
        true
    }

    fn or(&self, given: Given, at: usize, otherwise: i64) -> i64 {
        if at < given.count { self.get(given, at) } else { otherwise }
    }
}

/// Two texts, in small letters if case does not matter. Only those from A to Z have any. If one of the texts is not
/// there, that is written down.
fn pair(m: &mut Machine, v: Given, case: usize) -> Option<(String, String)> {
    let (mut one, mut other) = (m.known_text(v, case - 2)?, m.known_text(v, case - 1)?);
    if m.get(v, case) != 0 {
        m.spend(one.len() + other.len());
        [&mut one, &mut other].into_iter().for_each(|text| text.make_ascii_lowercase());
    }
    Some((one, other))
}

/// Asks about two texts. It holds if one of them is not there.
fn compared(m: &mut Machine, v: Given, holds: fn(&str, &str) -> bool) -> bool {
    pair(m, v, 2).is_none_or(|(one, other)| holds(&one, &other))
}

/// How many letters a text has. Those that take two units of UTF-16, such as emoji, count twice, as everywhere here.
fn length(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.encode_utf16().count() }
}

/// Where a letter begins, by its number. The second half of one that counts twice is where it begins as well.
fn place(text: &str, letter: usize) -> usize {
    if text.is_ascii() {
        return letter.min(text.len());
    }
    let mut left = letter;
    let found = text.char_indices().find(|(_, letter)| {
        let wide = letter.len_utf16();
        let is_here = left < wide;
        left = left.saturating_sub(wide);
        is_here
    });
    found.map_or(text.len(), |(at, _)| at)
}

fn no_letter(index: i64, count: usize) -> Words {
    say!(
        "there is no letter {index} in a text with {count}",
        "文字有 {count} 个字，没有第 {index} 个"
    )
}

/// The unit of UTF-16 with this number, counted from 0.
fn letter(m: &mut Machine, text: &str, index: i64) -> Option<u16> {
    let found = usize::try_from(index).ok().and_then(|at| text.encode_utf16().nth(at));
    if found.is_none() {
        m.wrong(no_letter(index, length(text)));
    }
    found
}

/// Whether one letter is of a kind, or all are. It holds for one that is not there.
fn is_of(m: &mut Machine, v: Given, kind: fn(char) -> bool) -> bool {
    let Some(text) = m.known_text(v, 0) else { return true };
    match m.or(v, 1, -1) {
        -1 => text.chars().all(kind),
        index => {
            letter(m, &text, index).is_none_or(|unit| char::from_u32(unit.into()).is_some_and(kind))
        }
    }
}

/// Where a text begins within another one for the first or the last time, as a number of letters. It has to
/// begin between the two letters that are given.
fn found(m: &mut Machine, v: Given, last: bool) -> bool {
    let (Some(text), Some(wanted)) = (m.known_text(v, 1), m.known_text(v, 2)) else { return true };
    let count = length(&text) as i64;
    let (start, end) = (m.or(v, 3, 0), m.or(v, 4, count - 1));
    let mut at = -1;
    if (0..count).contains(&start) && (start..count).contains(&end) {
        let [from, to] = [start, end].map(|letter| place(&text, letter as usize));
        // So much of the text that one beginning at the last letter still fits.
        let limit = text.floor_char_boundary(to + wanted.len().max(1));
        let part = &text[from..limit.max(from)];
        let found = if last { part.rfind(&wanted) } else { part.find(&wanted) };
        let found = found.filter(|place| from + place <= to);
        at = found.map_or(-1, |place| start + length(&part[..place]) as i64);
    }
    m.put(v, 0, at);
    true
}

/// Replaces one text by another one for as long as there is room.
fn replaced(text: &str, old: &str, new: &str) -> Growing {
    let mut out = Growing::default();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(old).filter(|_| !old.is_empty()) {
        if !out.push(before) || !out.push(new) {
            return out;
        }
        rest = after;
    }
    out.push(rest);
    out
}

fn change(m: &mut Machine, v: Given, how: fn(&str) -> String) -> bool {
    m.known_text(v, 1).is_none_or(|text| m.store_made(v, 0, &how(&text)))
}

/// A text as regular expressions see it: each of its bytes is a letter, and `^` is the end of a line.
fn by_bytes(text: &str) -> String {
    text.bytes().map(|byte| if byte == b'^' { '\n' } else { char::from(byte) }).collect()
}

/// The text back again. Where somebody has cut a letter in two, there is a mark for that.
fn of_bytes(text: &str) -> String {
    let bytes: Vec<_> = text.chars().map(|letter| letter as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Lets `\w`, `\d` and `\s` mean letters, digits and spaces of ASCII, as they do for expressions of bytes.
fn of_ascii(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let (mut letters, mut is_within) = (pattern.chars(), false);
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            is_within = if is_within { letter != ']' } else { letter == '[' };
            out.push(letter);
            continue;
        }
        let Some(after) = letters.next() else {
            out.push(letter);
            break;
        };
        let kind = match after.to_ascii_lowercase() {
            'w' => "word",
            'd' => "digit",
            's' => "space",
            _ => {
                out.extend([letter, after]);
                continue;
            }
        };
        let (open, close) = if is_within { ("", "") } else { ("[", "]") };
        let not = if after.is_ascii_uppercase() { "^" } else { "" };
        out += &format!("{open}[:{not}{kind}:]{close}");
    }
    out
}

/// Reads a text and the regular expression for it, both as [`by_bytes`] gives them. The answer is nothing if one of
/// them is not there or makes no sense.
fn expression(m: &mut Machine, v: Given, at: usize, whole: bool) -> Option<(String, Regex)> {
    let (text, pattern) = (m.known_text(v, at)?, m.known_text(v, at + 1)?);
    let (text, mut pattern) = (by_bytes(&text), of_ascii(&by_bytes(within(&pattern, MOST_NAME))));
    m.spend(pattern.len() * 4096 + text.len() * 16);
    if text.len() > MOST_SEARCHED {
        m.wrong(say!(
            "a regular expression looks at {MOST_SEARCHED} bytes at most",
            "正则表达式最多看 {MOST_SEARCHED} 字节的文字"
        ));
        return None;
    }
    if whole {
        pattern = format!(r"\A(?:{pattern})\z");
    }
    let size = 1 << 21;
    let built = RegexBuilder::new(&pattern)
        .backtrack_limit(100_000)
        .delegate_size_limit(size)
        .delegate_dfa_size_limit(size)
        .build();
    match built {
        Ok(regex) => Some((text, regex)),
        Err(error) => {
            m.wrong(say!(
                "this regular expression makes no sense: {error}",
                "看不懂这个正则表达式：{error}"
            ));
            None
        }
    }
}

/// What a regular expression has found, or nothing if the search has taken too long.
fn searched<T>(m: &mut Machine, answer: Result<T, fancy_regex::Error>) -> Option<T> {
    if answer.is_err() {
        m.wrong(say!(
            "this regular expression takes too long for this text",
            "这个正则表达式在这段文字上要找太久"
        ));
    }
    answer.ok()
}

/// It holds for an expression that makes no sense.
fn matches(m: &mut Machine, v: Given, whole: bool) -> bool {
    let Some((text, regex)) = expression(m, v, 0, whole) else { return true };
    let answer = regex.is_match(&text);
    searched(m, answer).unwrap_or(false)
}

/// Fills in `$1`, `$&` and so on. False once there is no more room.
fn fill(format: &str, captures: &Captures<str>, text: &str, out: &mut Growing) -> bool {
    let whole = captures.get(0).map_or(0..0, |found| found.range());
    let mut rest = format;
    while let Some((before, after)) = rest.split_once('$') {
        let digits = after.bytes().take(2).take_while(u8::is_ascii_digit).count();
        // Of two digits, only the first one counts if there are not so many groups.
        let group = (1..=digits).rev().find_map(|length| {
            let number: usize = after[..length].parse().ok()?;
            (number < captures.len()).then_some((number, length))
        });
        let (part, length) = match (group, after.bytes().next()) {
            (Some((number, length)), _) => {
                (captures.get(number).map_or("", |found| found.as_str()), length)
            }
            (None, Some(b'&')) => (&text[whole.clone()], 1),
            (None, Some(b'`')) => (&text[..whole.start], 1),
            (None, Some(b'\'')) => (&text[whole.end..], 1),
            (None, Some(b'$')) => ("$", 1),
            _ => ("$", 0),
        };
        if !out.push(before) || !out.push(part) {
            return false;
        }
        rest = &after[length..];
    }
    out.push(rest)
}

fn replace_found(m: &mut Machine, text: &str, regex: &Regex, format: &str) -> Option<Growing> {
    let mut out = Growing::default();
    let mut end = 0;
    for captures in regex.captures_iter(text) {
        let captures = searched(m, captures)?;
        let place = captures.get(0)?.range();
        m.spend((text.len() - place.start) * 4 + format.len() + 4096);
        if !out.push(&text[end..place.start]) || !fill(format, &captures, text, &mut out) {
            return Some(out);
        }
        end = place.end;
    }
    out.push(&text[end..]);
    Some(out)
}

/// Name and text of a skill, or nothing if there is none with this number.
fn skill(m: &mut Machine, v: Given) -> Option<[String; 2]> {
    let found = usize::try_from(m.get(v, 1)).ok().and_then(|at| m.data().skills.get(at));
    found.map(|skill| [skill.name.clone(), skill.text.clone()])
}

/// The registers for texts from one on, so many of them or up to the last one. That the first one is not there is
/// written down.
fn registers(m: &mut Machine, v: Given, at: usize, count: i64) -> Option<std::ops::Range<usize>> {
    let start = m.known_register(v, at)?;
    let end = start.saturating_add(usize::try_from(count).unwrap_or(0));
    Some(start..end.min(m.state.strings.len()))
}

/// So many at most. 0 is no limit.
fn limit(most: i64) -> i64 {
    if most > 0 { most } else { i64::MAX }
}

fn item(m: &mut Machine, v: Given) -> Option<usize> {
    let number = m.get(v, 1);
    let found = usize::try_from(number).ok().filter(|at| *at < m.data().items.len());
    if found.is_none() {
        m.wrong(say!("there is no item {number}", "没有编号是 {number} 的物品"));
    }
    found
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("str_equals", |m, v| compared(m, v, |one, other| one == other)),
    ("str_contains", |m, v| compared(m, v, |text, part| text.contains(part))),
    ("str_starts_with", |m, v| compared(m, v, |text, part| text.starts_with(part))),
    ("str_ends_with", |m, v| compared(m, v, |text, part| text.ends_with(part))),
    ("str_is_alpha", |m, v| is_of(m, v, char::is_alphabetic)),
    ("str_is_digit", |m, v| is_of(m, v, |letter| letter.is_ascii_digit())),
    ("str_is_whitespace", |m, v| is_of(m, v, char::is_whitespace)),
    ("str_length", |m, v| {
        let count = m.known_text(v, 1).map(|text| length(&text) as i64);
        count.into_iter().for_each(|count| m.put(v, 0, count));
        true
    }),
    ("str_index_of", |m, v| found(m, v, false)),
    ("str_last_index_of", |m, v| found(m, v, true)),
    ("str_get_char", |m, v| {
        let Some(text) = m.known_text(v, 1) else { return true };
        if let Some(letter) = letter(m, &text, m.get(v, 2)) {
            m.put(v, 0, letter.into());
        }
        true
    }),
    ("str_to_num", |m, v| {
        let Some(value) = m.known_text(v, 1).map(|text| leading(&text)) else { return true };
        let unit = if m.get(v, 2) != 0 { m.state.multiplier as f64 } else { 1.0 };
        m.put(v, 0, (value * unit) as i64);
        true
    }),
    ("str_compare", |m, v| {
        let Some((one, other)) = pair(m, v, 3) else { return true };
        m.put(v, 0, one.cmp(&other) as i64);
        true
    }),
    ("str_split", |m, v| {
        let (Some(text), Some(sign)) = (m.known_text(v, 2), m.known_text(v, 3)) else {
            return true;
        };
        let (skips, most) = (m.get(v, 4) != 0, limit(m.get(v, 5)));
        let Some(room) = registers(m, v, 1, most) else { return true };
        if sign.is_empty() {
            m.wrong(say!(
                "a text cannot be split at nothing; write what stands between its parts",
                "拆分文字要给出分隔符，不能为空"
            ));
            return true;
        }
        let parts = text.split(&sign).filter(|part| !(skips && part.is_empty()));
        let mut count = 0;
        for (register, part) in room.zip(parts) {
            m.spend(part.len());
            m.state.strings[register] = part.to_owned();
            count += 1;
        }
        m.put(v, 0, count);
        true
    }),
    ("str_sort", |m, v| {
        let (any_case, is_down) = (m.get(v, 2) != 0, m.get(v, 3) != 0);
        let Some(all) = registers(m, v, 0, m.get(v, 1)) else { return true };
        let list = &mut m.state.strings[all];
        let bytes: usize = list.iter().map(String::len).sum();
        match any_case {
            true => list.sort_by_cached_key(|text| text.to_ascii_lowercase()),
            false => list.sort(),
        }
        if is_down {
            list.reverse();
        }
        m.spend(bytes * 8);
        true
    }),
    ("str_store_lower", |m, v| change(m, v, str::to_ascii_lowercase)),
    ("str_store_upper", |m, v| change(m, v, str::to_ascii_uppercase)),
    ("str_store_trim", |m, v| {
        let Some(text) = m.known_text(v, 1) else { return true };
        let text = match m.get(v, 2) {
            0 => text.trim(),
            1 => text.trim_start(),
            2 => text.trim_end(),
            _ => &text,
        };
        m.store_made(v, 0, text)
    }),
    ("str_store_replace", |m, v| {
        let [text, old, new] = [1, 2, 3].map(|at| m.known_text(v, at));
        let Some(((text, old), new)) = text.zip(old).zip(new) else { return true };
        m.store_made(v, 0, replaced(&text, &old, &new).text())
    }),
    ("str_store_md5", |m, v| {
        // What ends a line in a text of a module does so here.
        let Some(text) = m.known_text(v, 1).map(|text| text.replace('^', "\n")) else {
            return true;
        };
        m.spend(text.len() * 4);
        m.store_made(v, 0, &md5(text.as_bytes()))
    }),
    ("str_store_substring", |m, v| {
        let Some(text) = m.known_text(v, 1) else { return true };
        let count = length(&text) as i64;
        let start = m.or(v, 2, 0);
        let length = m.or(v, 3, count.saturating_sub(start));
        if start < 0 || length < 0 || start.saturating_add(length) > count {
            m.wrong(say!(
                "a text with {count} letters has no {length} from letter {start} on",
                "文字有 {count} 个字，从第 {start} 个起取不出 {length} 个"
            ));
            return true;
        }
        let [from, to] = [start, start + length].map(|letter| place(&text, letter as usize));
        m.store_made(v, 0, &text[from..to])
    }),
    ("str_store_reverse", |m, v| change(m, v, |text| text.chars().rev().collect())),
    ("str_store_join", |m, v| {
        let Some(all) = registers(m, v, 1, m.get(v, 2)) else { return true };
        if all.is_empty() {
            return true;
        }
        // Without anything between them, they stand right behind each other.
        let sign = if v.count > 3 { m.known_text(v, 3) } else { None }.unwrap_or_default();
        let mut out = Growing::default();
        for (at, text) in m.state.strings[all].iter().enumerate() {
            if (at > 0 && !out.push(&sign)) || !out.push(text) {
                break;
            }
        }
        m.store_made(v, 0, out.text())
    }),
    ("str_store_replace_spaces_with_underscores", |m, v| change(m, v, |t| t.replace(' ', "_"))),
    ("str_store_replace_underscores_with_spaces", |m, v| change(m, v, |t| t.replace('_', " "))),
    ("str_store_multiplayer_profile_name", |m, v| {
        if m.get(v, 1) != 0 {
            return true;
        }
        let name = m.state.player_name.clone();
        m.store_made(v, 0, &name)
    }),
    ("str_store_module_setting", |m, v| {
        let (Some(name), Some(section)) = (m.known_text(v, 1), m.known_text(v, 2)) else {
            return true;
        };
        let place = [section, name].map(|own| within(&own, MOST_NAME).replace(' ', "_"));
        let found = m.data().sections.get(&place).cloned();
        m.store_made(v, 0, &found.unwrap_or_default())
    }),
    ("str_store_game_variable", |m, v| {
        let Some(name) = m.known_text(v, 1) else { return true };
        let name = within(&name, MOST_NAME).replace(' ', "_");
        let found = m.data().game_variables.get(&name).cloned();
        m.store_made(v, 0, &found.unwrap_or_default())
    }),
    ("str_store_skill_name", |m, v| skill(m, v).is_none_or(|[name, _]| m.store_made(v, 0, &name))),
    ("str_store_skill_desc", |m, v| skill(m, v).is_none_or(|[_, text]| m.store_made(v, 0, &text))),
    ("str_store_float", |m, v| {
        let digits = usize::try_from(m.or(v, 2, 5)).unwrap_or(5).min(100);
        m.float_text(v, 1, digits).is_none_or(|text| m.store_made(v, 0, &text))
    }),
    ("str_sanitize", |m, v| {
        let register = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
        let text = m.state.strings.get(register).cloned().unwrap_or_default();
        m.store_made(v, 0, &text.replace(['{', '}', '<', '>'], ""))
    }),
    ("str_store_item_id", |m, v| {
        let Some(item) = item(m, v) else { return true };
        let name = m.data().names.items[item].clone();
        m.store_made(v, 0, &name)
    }),
    ("str_store_item_mesh_name", |m, v| {
        let Some(item) = item(m, v) else { return true };
        let mesh = m.data().items[item].mesh.clone();
        m.store_made(v, 0, &mesh)
    }),
    ("str_is_integer", |m, v| {
        let Some(text) = m.known_text(v, 0) else { return true };
        let text = text.trim();
        let digits = text.strip_prefix('-').unwrap_or(text);
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    }),
    ("str_regex_match", |m, v| matches(m, v, true)),
    ("str_regex_search", |m, v| matches(m, v, false)),
    ("str_regex_get_matches", |m, v| {
        let Some((text, regex)) = expression(m, v, 1, false) else { return true };
        let Some(room) = registers(m, v, 0, limit(m.get(v, 3))) else { return true };
        for (register, found) in room.zip(regex.find_iter(&text)) {
            let Some(found) = searched(m, found) else { break };
            m.spend((text.len() - found.start()) * 4 + 4096);
            m.state.strings[register] = of_bytes(found.as_str());
        }
        true
    }),
    ("str_store_regex_replace", |m, v| {
        let Some((text, regex)) = expression(m, v, 1, false) else { return true };
        let Some(format) = m.known_text(v, 3).map(|text| by_bytes(&text)) else { return true };
        match replace_found(m, &text, &regex, &format) {
            Some(made) => m.store_made(v, 0, &of_bytes(made.text())),
            None => true,
        }
    }),
    ("str_decode_url", |m, v| change(m, v, crate::files::from_url)),
];
