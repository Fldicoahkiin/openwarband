//! Operations that take texts apart and put them together, by the source of WSE 4.8.5.

use crate::{
    floats::leading,
    machine::{Does, Given, Machine},
    md5::md5,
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

/// Two texts, in small letters if case does not matter.
fn pair(m: &mut Machine, v: Given, case: usize) -> (String, String) {
    let (one, other) = (m.text(v, case - 2), m.text(v, case - 1));
    if m.get(v, case) == 0 {
        return (one, other);
    }
    m.spend((one.len() + other.len()) * 4);
    (one.to_lowercase(), other.to_lowercase())
}

fn no_letter(index: i64, count: usize) -> Words {
    say!(
        "there is no letter {index} in a text with {count}",
        "文字有 {count} 个字，没有第 {index} 个"
    )
}

/// The letter with this number, counted from 0.
fn letter(m: &mut Machine, text: &str, index: i64) -> Option<char> {
    let found = usize::try_from(index).ok().and_then(|at| text.chars().nth(at));
    if found.is_none() {
        m.wrong(no_letter(index, text.chars().count()));
    }
    found
}

/// Whether one letter is of a kind, or all are.
fn is_of(m: &mut Machine, v: Given, kind: fn(char) -> bool) -> bool {
    let text = m.text(v, 0);
    match m.or(v, 1, -1) {
        -1 => text.chars().all(kind),
        index => letter(m, &text, index).is_some_and(kind),
    }
}

/// Where a text begins within another one for the first or the last time, as a number of letters. It has to
/// begin between the two letters that are given.
fn found(m: &mut Machine, v: Given, last: bool) -> bool {
    let (text, wanted) = (m.text(v, 1), m.text(v, 2));
    let count = text.chars().count() as i64;
    let (start, end) = (m.or(v, 3, 0), m.or(v, 4, count - 1));
    let mut at = -1;
    if (0..count).contains(&start) && (start..count).contains(&end) {
        let place = |letter: i64| text.char_indices().nth(letter as usize).map_or(0, |(at, _)| at);
        let (from, to) = (place(start), place(end));
        // So much of the text that one beginning at the last letter still fits.
        let limit = text.floor_char_boundary(to + wanted.len().max(1));
        let part = &text[from..limit.max(from)];
        let found = if last { part.rfind(&wanted) } else { part.find(&wanted) };
        let found = found.filter(|place| from + place <= to);
        at = found.map_or(-1, |place| start + part[..place].chars().count() as i64);
    }
    m.put(v, 0, at);
    true
}

/// Replaces one text by another one for as long as there is room.
fn replaced(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(old) {
        if out.len() > MOST_TEXT {
            return out;
        }
        out.push_str(before);
        out.push_str(new);
        rest = after;
    }
    out + rest
}

fn change(m: &mut Machine, v: Given, how: fn(&str) -> String) -> bool {
    let text = m.text(v, 1);
    m.store_made(v, 0, &how(&text))
}

/// Reads a text and the regular expression for it.
fn expression(m: &mut Machine, v: Given, at: usize, whole: bool) -> Option<(String, Regex)> {
    let (text, mut pattern) = (m.text(v, at), m.short_text(v, at + 1));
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

fn matches(m: &mut Machine, v: Given, whole: bool) -> bool {
    let Some((text, regex)) = expression(m, v, 0, whole) else { return false };
    let answer = regex.is_match(&text);
    searched(m, answer).unwrap_or(false)
}

/// Fills in `$1`, `$&` and so on.
fn fill(format: &str, captures: &Captures<str>, text: &str, out: &mut String) {
    let whole = captures.get(0).map_or(0..0, |found| found.range());
    let mut rest = format;
    while let Some((before, after)) = rest.split_once('$') {
        out.push_str(before);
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
        out.push_str(part);
        rest = &after[length..];
    }
    out.push_str(rest);
}

fn replace_found(m: &mut Machine, text: &str, regex: &Regex, format: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut end = 0;
    for captures in regex.captures_iter(text) {
        let captures = searched(m, captures)?;
        let place = captures.get(0)?.range();
        m.spend((text.len() - place.start) * 4 + 4096);
        out.push_str(&text[end..place.start]);
        fill(format, &captures, text, &mut out);
        end = place.end;
        if out.len() > MOST_TEXT {
            return Some(out);
        }
    }
    Some(out + &text[end..])
}

/// Name and text of a skill, or nothing if there is none with this number.
fn skill(m: &mut Machine, v: Given) -> Option<[String; 2]> {
    let number = m.get(v, 1);
    let found = usize::try_from(number).ok().and_then(|at| m.data().skills.get(at));
    let texts = found.map(|skill| [skill.name.clone(), skill.text.clone()]);
    if texts.is_none() {
        m.wrong(say!("there is no skill {number}", "没有编号是 {number} 的技能"));
    }
    texts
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
    ("str_equals", |m, v| {
        let (one, other) = pair(m, v, 2);
        one == other
    }),
    ("str_contains", |m, v| {
        let (text, part) = pair(m, v, 2);
        text.contains(&part)
    }),
    ("str_starts_with", |m, v| {
        let (text, part) = pair(m, v, 2);
        text.starts_with(&part)
    }),
    ("str_ends_with", |m, v| {
        let (text, part) = pair(m, v, 2);
        text.ends_with(&part)
    }),
    ("str_is_alpha", |m, v| is_of(m, v, char::is_alphabetic)),
    ("str_is_digit", |m, v| is_of(m, v, |letter| letter.is_ascii_digit())),
    ("str_is_whitespace", |m, v| is_of(m, v, char::is_whitespace)),
    ("str_length", |m, v| {
        let count = m.text(v, 1).chars().count();
        m.put(v, 0, count as i64);
        true
    }),
    ("str_index_of", |m, v| found(m, v, false)),
    ("str_last_index_of", |m, v| found(m, v, true)),
    ("str_get_char", |m, v| {
        let text = m.text(v, 1);
        if let Some(letter) = letter(m, &text, m.get(v, 2)) {
            m.put(v, 0, u32::from(letter).into());
        }
        true
    }),
    ("str_to_num", |m, v| {
        let value = leading(&m.text(v, 1));
        let unit = if m.get(v, 2) != 0 { m.state.multiplier as f64 } else { 1.0 };
        m.put(v, 0, (value * unit) as i64);
        true
    }),
    ("str_compare", |m, v| {
        let (one, other) = pair(m, v, 3);
        m.put(v, 0, one.cmp(&other) as i64);
        true
    }),
    ("str_split", |m, v| {
        let (text, sign) = (m.text(v, 2), m.text(v, 3));
        let (first, skips) = (m.get(v, 1), m.get(v, 4) != 0);
        let most = usize::try_from(m.get(v, 5)).ok().filter(|most| *most > 0);
        let room = usize::try_from(first).ok().and_then(|at| m.state.strings.len().checked_sub(at));
        let Some(room) = room.filter(|_| !sign.is_empty()) else {
            m.wrong(say!(
                "a text is split at another one that is not empty, into registers from s0 to s127",
                "拆分文字要给出不为空的分隔符，结果放进 s0 到 s127"
            ));
            return true;
        };
        let parts = text.split(&sign).filter(|part| !(skips && part.is_empty()));
        let mut count = 0;
        for part in parts.take(most.unwrap_or(room).min(room)) {
            m.spend(part.len());
            m.state.strings[first as usize + count] = part.to_owned();
            count += 1;
        }
        m.put(v, 0, count as i64);
        true
    }),
    ("str_sort", |m, v| {
        let (first, count) = (m.get(v, 0), m.or(v, 1, 128));
        let (any_case, is_down) = (m.get(v, 2) != 0, m.get(v, 3) != 0);
        let strings = &mut m.state.strings;
        let start = usize::try_from(first).unwrap_or(usize::MAX).min(strings.len());
        let end = strings.len().min(start.saturating_add(usize::try_from(count).unwrap_or(0)));
        let list = &mut strings[start..end];
        let bytes: usize = list.iter().map(String::len).sum();
        list.sort_by_cached_key(|text| if any_case { text.to_lowercase() } else { text.clone() });
        if is_down {
            list.reverse();
        }
        m.spend(bytes * 8);
        true
    }),
    ("str_store_lower", |m, v| change(m, v, str::to_lowercase)),
    ("str_store_upper", |m, v| change(m, v, str::to_uppercase)),
    ("str_store_trim", |m, v| {
        let text = m.text(v, 1);
        let text = match m.get(v, 2) {
            0 => text.trim(),
            1 => text.trim_start(),
            2 => text.trim_end(),
            _ => &text,
        };
        m.store_made(v, 0, text)
    }),
    ("str_store_replace", |m, v| {
        let (text, old, new) = (m.text(v, 1), m.text(v, 2), m.text(v, 3));
        m.store_made(v, 0, &replaced(&text, &old, &new))
    }),
    ("str_store_md5", |m, v| {
        let text = m.text(v, 1);
        m.spend(text.len() * 4);
        m.store_made(v, 0, &md5(text.as_bytes()))
    }),
    ("str_store_substring", |m, v| {
        let text = m.text(v, 1);
        let count = text.chars().count() as i64;
        let start = m.or(v, 2, 0);
        let length = m.or(v, 3, count.saturating_sub(start));
        if start < 0 || length < 0 || start.saturating_add(length) > count {
            m.wrong(say!(
                "a text with {count} letters has no {length} from letter {start} on",
                "文字有 {count} 个字，从第 {start} 个起取不出 {length} 个"
            ));
            return true;
        }
        let part: String = text.chars().skip(start as usize).take(length as usize).collect();
        m.store_made(v, 0, &part)
    }),
    ("str_store_reverse", |m, v| change(m, v, |text| text.chars().rev().collect())),
    ("str_store_join", |m, v| {
        let (first, count, sign) = (m.get(v, 1), m.get(v, 2), m.text(v, 3));
        let start = usize::try_from(first).unwrap_or(usize::MAX);
        let count = usize::try_from(count).unwrap_or(0);
        let mut out = String::new();
        for (at, text) in m.state.strings.iter().skip(start).take(count).enumerate() {
            if at > 0 {
                out += &sign;
            }
            out += text;
            if out.len() > MOST_TEXT {
                break;
            }
        }
        m.store_made(v, 0, &out)
    }),
    ("str_store_replace_spaces_with_underscores", |m, v| change(m, v, |t| t.replace(' ', "_"))),
    ("str_store_replace_underscores_with_spaces", |m, v| change(m, v, |t| t.replace('_', " "))),
    ("str_store_multiplayer_profile_name", |m, v| {
        let number = m.get(v, 1);
        if number != 0 {
            m.wrong(say!("there is no profile {number}", "没有编号是 {number} 的多人角色"));
            return true;
        }
        let name = m.state.player_name.clone();
        m.store_made(v, 0, &name)
    }),
    ("str_store_module_setting", |m, v| {
        // With a section, the file with the options of WSE2 is meant.
        let name = m.short_text(v, 1).replace(' ', "_");
        let found = m.data().settings.get(&name).filter(|_| v.count < 3).cloned();
        m.store_made(v, 0, &found.unwrap_or_default())
    }),
    ("str_store_game_variable", |m, v| {
        let name = m.short_text(v, 1).replace(' ', "_");
        let found = m.data().game_variables.get(&name).cloned();
        m.store_made(v, 0, &found.unwrap_or_default())
    }),
    ("str_store_skill_name", |m, v| skill(m, v).is_none_or(|[name, _]| m.store_made(v, 0, &name))),
    ("str_store_skill_desc", |m, v| skill(m, v).is_none_or(|[_, text]| m.store_made(v, 0, &text))),
    ("str_store_float", |m, v| {
        let digits = usize::try_from(m.or(v, 2, 5)).unwrap_or(5).min(100);
        let text = m.float_text(v, 1, digits);
        m.store_made(v, 0, &text)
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
        let text = m.text(v, 0);
        let text = text.trim();
        text.strip_prefix('-').unwrap_or(text).bytes().all(|byte| byte.is_ascii_digit())
    }),
    ("str_regex_match", |m, v| matches(m, v, true)),
    ("str_regex_search", |m, v| matches(m, v, false)),
    ("str_regex_get_matches", |m, v| {
        let Some((text, regex)) = expression(m, v, 2, false) else { return true };
        let most = usize::try_from(m.get(v, 4)).ok().filter(|most| *most > 0);
        let first = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
        let room = m.state.strings.len().saturating_sub(first);
        let mut count = 0;
        for found in regex.find_iter(&text).take(most.unwrap_or(room).min(room)) {
            let Some(found) = searched(m, found) else { break };
            m.spend((text.len() - found.start()) * 4 + 4096);
            m.state.strings[first + count] = found.as_str().to_owned();
            count += 1;
        }
        m.put(v, 0, count as i64);
        true
    }),
    ("str_store_regex_replace", |m, v| {
        let Some((text, regex)) = expression(m, v, 1, false) else { return true };
        let format = m.text(v, 3);
        match replace_found(m, &text, &regex, &format) {
            Some(made) => m.store_made(v, 0, &made),
            None => true,
        }
    }),
    ("str_decode_url", |m, v| change(m, v, crate::files::from_url)),
];
