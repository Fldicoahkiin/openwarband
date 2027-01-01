//! Operations with dictionaries and arrays. Numbers in them have 32 bits.

use crate::{
    files::{self, Entries},
    machine::{Does, Given, Machine},
    objects::{
        Array, Element, Full, MOST_SIZES, Object, fitting, numbers, places, texts, with_array,
    },
    state::Position,
    text::MOST_TEXT,
};
use openwarband_words::{Words, say};
use std::{cmp::Ordering, ops::Bound};

fn no_dictionary(number: i64) -> Words {
    say!("{number} is no dictionary", "{number} 不是字典")
}

fn no_array(number: i64) -> Words {
    say!("{number} is no array", "{number} 不是数组")
}

/// Looks something up in the dictionary that a value names.
fn look<T>(m: &mut Machine, v: Given, at: usize, what: impl FnOnce(&Entries) -> T) -> Option<T> {
    let number = m.get(v, at);
    let found = m.state.objects.dictionary(number).map(what);
    if found.is_none() {
        m.wrong(no_dictionary(number));
    }
    found
}

/// Whether a value names a dictionary. Otherwise that is written down.
fn is_dictionary(m: &mut Machine, v: Given, at: usize) -> bool {
    look(m, v, at, |_| ()).is_some()
}

/// A number as it stands in dictionaries and arrays.
fn narrow(number: i64) -> i64 {
    (number as i32).into()
}

fn write(m: &mut Machine, v: Given, value: String) -> bool {
    let (number, Some(key)) = (m.get(v, 0), m.known_text(v, 1)) else { return true };
    match m.state.objects.write(number, key, value) {
        Ok(true) => true,
        Ok(false) => {
            m.wrong(no_dictionary(number));
            true
        }
        Err(Full) => m.full(),
    }
}

/// Claims room for a copy of an array or a dictionary, before anybody makes one.
fn claim_like(m: &mut Machine, number: i64) -> bool {
    let bytes = m.state.objects.get(number).map_or(0, Object::bytes);
    m.claim(&[bytes], 1).is_some()
}

/// How something that is loaded comes to what is there already.
fn load(m: &mut Machine, v: Given, mode: i64, found: Option<Entries>) -> bool {
    let number = m.get(v, 0);
    let done = m.state.objects.change(number, |object| {
        let Object::Dictionary(entries) = object else { return false };
        if mode == 0 {
            entries.clear();
        }
        for (key, value) in found.unwrap_or_default() {
            if matches!(mode, 0 | 1) || !entries.contains_key(&key) {
                entries.insert(key, value);
            }
        }
        true
    });
    match done {
        Some(Ok(true)) => true,
        Some(Err(Full)) => m.full(),
        _ => {
            m.wrong(no_dictionary(number));
            true
        }
    }
}

/// Reads a file, if there is one, and adds it to a dictionary.
fn load_file(m: &mut Machine, v: Given, ending: &str, read: fn(&[u8]) -> Option<Entries>) -> bool {
    if !is_dictionary(m, v, 0) {
        return true;
    }
    let Some(path) = m.file(v, 1, ending) else { return true };
    let found = m.read_file(&path).and_then(|bytes| read(&bytes));
    load(m, v, m.get(v, 2), found)
}

fn save_file(m: &mut Machine, v: Given, ending: &str, bytes: fn(&Entries) -> Vec<u8>) -> bool {
    if !is_dictionary(m, v, 0) {
        return true;
    }
    let Some(path) = m.file(v, 1, ending) else { return true };
    if !claim_like(m, m.get(v, 0)) {
        return false;
    }
    if let Some(bytes) = look(m, v, 0, bytes) {
        m.write_file(&path, &bytes);
    }
    true
}

fn delete_file(m: &mut Machine, v: Given, ending: &str) -> bool {
    if let Some(path) = m.file(v, 0, ending) {
        // One that is not there is as good as deleted.
        _ = std::fs::remove_file(path);
    }
    true
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn json(entries: &Entries) -> String {
    serde_json::to_string(entries).expect("texts always become JSON")
}

/// The whole number at the beginning of a text, as `strtol` reads it: `0x10` is 16, and `010` is 8.
fn leading_whole(text: &str) -> i64 {
    let text = text.trim_start();
    let (is_below, digits) = match text.strip_prefix(['-', '+']) {
        Some(rest) => (text.starts_with('-'), rest),
        None => (false, text),
    };
    let (base, digits) = match digits.strip_prefix("0x").or(digits.strip_prefix("0X")) {
        Some(rest) => (16, rest),
        None if digits.starts_with('0') => (8, digits),
        None => (10, digits),
    };
    let number = digits
        .chars()
        .map_while(|digit| digit.to_digit(base))
        .fold(0i64, |all, digit| all.saturating_mul(base.into()).saturating_add(digit.into()));
    if is_below { -number } else { number }
}

/// Goes from key to key, in the order of the alphabet. Entries that come or go meanwhile are heeded.
pub(crate) fn next_key(m: &mut Machine, v: Given, last: Option<i64>) -> Option<i64> {
    let depth = m.loops.len();
    m.known_register(v, 0)?;
    // Loops that were left before their end have their keys here still.
    while m.keys_before.last().is_some_and(|(at, _)| *at > depth || last.is_none() && *at == depth)
    {
        m.keys_before.pop();
    }
    let before = m.keys_before.pop_if(|(at, _)| *at == depth).map(|(_, key)| key);
    let next = look(m, v, 1, |entries| {
        let from = before.map_or(Bound::Unbounded, Bound::Excluded);
        entries.range((from, Bound::Unbounded)).next().map(|(key, _)| key.clone())
    })??;
    m.spend(next.len() * 2);
    m.put_text(v, 0, next.clone());
    m.keys_before.push((depth, next));
    Some(0)
}

/// The indices behind the other values.
fn indices(m: &Machine, v: Given, from: usize) -> Vec<i64> {
    (from..v.count).map(|at| m.get(v, at)).collect()
}

fn shown(indices: &[i64]) -> String {
    indices.iter().map(|index| format!("[{index}]")).collect()
}

fn outside(number: i64, indices: &[i64]) -> Words {
    let place = shown(indices);
    say!("array {number} has no element {place}", "数组 {number} 没有 {place} 这个元素")
}

/// What came of changing an array that has to have this place.
fn done(m: &mut Machine, number: i64, indices: &[i64], what: Result<bool, Full>) -> bool {
    match what {
        Ok(true) => true,
        Ok(false) => {
            m.wrong(outside(number, indices));
            true
        }
        Err(Full) => m.full(),
    }
}

/// The kind of an array, by the number that scripts have for it.
fn kind(m: &mut Machine, number: i64) -> Option<i64> {
    let kind = m.state.objects.get(number).map(Object::kind).filter(|kind| *kind >= 0);
    if kind.is_none() {
        m.wrong(no_array(number));
    }
    kind
}

fn element<T: Element>(array: &Array<T>, indices: &[i64]) -> Option<T> {
    array.place(indices).map(|place| array.elements[place].clone())
}

/// How an element of an array compares with a value of the same kind, or nothing if that cannot be told.
fn ordering(m: &mut Machine, v: Given) -> Option<Ordering> {
    let (number, indices) = (m.get(v, 0), indices(m, v, 2));
    let ordering = match m.state.objects.get(number) {
        Some(Object::Numbers(array)) => {
            element(array, &indices).map(|element| element.cmp(&narrow(m.get(v, 1))))
        }
        Some(Object::Texts(_)) => {
            let text = m.known_text(v, 1)?;
            let Some(Object::Texts(array)) = m.state.objects.get(number) else { return None };
            array.place(&indices).map(|place| array.elements[place].cmp(&text))
        }
        _ => {
            if kind(m, number).is_some() {
                m.wrong(say!(
                    "positions are the same or not; there is no larger one",
                    "位置只能比较是否相同，不能比较大小"
                ));
            }
            return None;
        }
    };
    if ordering.is_none() {
        m.wrong(outside(number, &indices));
    }
    ordering
}

/// Whether an element is the same as a value, or nothing if it cannot be told.
fn same(m: &mut Machine, v: Given) -> Option<bool> {
    let number = m.get(v, 0);
    let Some(Object::Places(array)) = m.state.objects.get(number) else {
        return ordering(m, v).map(Ordering::is_eq);
    };
    let indices = indices(m, v, 2);
    let found = element(array, &indices);
    if found.is_none() {
        m.wrong(outside(number, &indices));
    }
    let [other] = m.known_positions(v, [1])?;
    Some(Position::of_nine(found?.nine()) == Position::of_nine(other.nine()))
}

/// Where the elements stand that are sorted: for each index of the first dimension, the one with these
/// indices in the others.
fn column(m: &mut Machine, v: Given) -> Option<Vec<usize>> {
    let (number, rest) = (m.get(v, 0), indices(m, v, 2));
    kind(m, number)?;
    let object = m.state.objects.get(number)?;
    let whole: Vec<_> = [0].into_iter().chain(rest.iter().copied()).collect();
    let (count, stride, first) = with_array!(object, array => {
        (array.sizes[0], array.stride(), array.place(&whole))
    }, _ => return None);
    // There is nothing to sort.
    if count < 2 {
        return None;
    }
    let Some(first) = first else {
        m.wrong(outside(number, &whole));
        return None;
    };
    Some((0..count).map(|index| index * stride + first).collect())
}

/// Takes the elements in these places out for sorting, has them sorted, and puts them back.
fn sorted<T: Element>(
    m: &mut Machine,
    number: i64,
    of: fn(&mut Object) -> Option<&mut Array<T>>,
    places: &[usize],
    sort: impl FnOnce(&mut Machine, Vec<T>) -> Option<Vec<T>>,
) -> bool {
    let take = |object: &mut Object| {
        of(object).map(|array| places.iter().map(|at| array.elements[*at].clone()).collect())
    };
    let Some(Ok(Some(elements))) = m.state.objects.change(number, take) else { return true };
    // It takes about as long as sixteen copies.
    if m.claim(&[places.len(), 16], size_of::<T>()).is_none() {
        return false;
    }
    let Some(elements) = sort(m, elements) else { return true };
    // Its own script may have changed the array.
    let back = |object: &mut Object| {
        let Some(array) = of(object) else { return };
        for (place, element) in places.iter().zip(elements) {
            if let Some(old) = array.elements.get_mut(*place) {
                *old = element;
            }
        }
    };
    _ = m.state.objects.change(number, back);
    true
}

/// Merges sorted halves. `before` says whether the first one may stay in front of the second one, and nothing
/// if there is no more use in asking.
fn merged<T: Clone>(
    list: Vec<(usize, T)>,
    before: &mut impl FnMut(&(usize, T), &(usize, T)) -> Option<bool>,
) -> Option<Vec<(usize, T)>> {
    if list.len() < 2 {
        return Some(list);
    }
    let mut first = list;
    let second = first.split_off(first.len() / 2);
    let first = merged(first, before)?;
    let second = merged(second, before)?;
    let mut out = Vec::with_capacity(first.len() + second.len());
    let (mut first, mut second) = (first.into_iter().peekable(), second.into_iter().peekable());
    while let (Some(one), Some(other)) = (first.peek(), second.peek()) {
        out.extend(if before(one, other)? { first.next() } else { second.next() });
    }
    out.extend(first.chain(second));
    Some(out)
}

/// Sorts by a script. It gets the two values in the registers 0 and 1, where they were as its parameters, and
/// returns something else than 0 if they may stay in this order.
fn by_script<T: Element>(
    m: &mut Machine,
    elements: Vec<T>,
    script: crate::program::Part,
    show: fn(&mut Machine, usize, T),
) -> Option<Vec<T>> {
    let list = elements.into_iter().enumerate().collect();
    let sorted = merged(list, &mut |one, other| {
        show(m, 0, one.1.clone());
        show(m, 1, other.1.clone());
        m.state.returned.clear();
        m.run(script, &[one.0 as i64, other.0 as i64]);
        m.stopped().is_none().then(|| matches!(m.state.returned[..], [value] if value != 0))
    })?;
    Some(sorted.into_iter().map(|(_, element)| element).collect())
}

fn sort(m: &mut Machine, v: Given) -> bool {
    let (number, mode) = (m.get(v, 0), m.get(v, 1));
    let Some(kind) = kind(m, number) else { return true };
    if !(0..=[1, 3, -1][kind as usize]).contains(&mode) {
        m.wrong(say!(
            "an array of this kind cannot be sorted by mode {mode}",
            "这种数组不能按方式 {mode} 排序"
        ));
        return true;
    }
    let Some(places) = column(m, v) else { return true };
    let (is_down, any_case) = (mode & 1 != 0, mode & 2 != 0);
    if kind == 0 {
        return sorted(m, number, numbers, &places, |_, mut list| {
            if is_down {
                list.sort_by(|a, b| b.cmp(a))
            } else {
                list.sort()
            }
            Some(list)
        });
    }
    sorted(m, number, texts, &places, |m, mut list| {
        m.spend(list.iter().map(String::len).sum::<usize>() * 16);
        let key = |text: &String| if any_case { text.to_ascii_lowercase() } else { text.clone() };
        if is_down {
            list.sort_by_cached_key(|text| std::cmp::Reverse(key(text)));
        } else {
            list.sort_by_cached_key(key);
        }
        Some(list)
    })
}

fn sort_custom(m: &mut Machine, v: Given) -> bool {
    let (number, script) = (m.get(v, 0), m.get(v, 1));
    let part = usize::try_from(script).ok().and_then(|script| m.program().script(script));
    let Some(part) = part else {
        m.wrong(say!("there is no script {script}", "没有编号是 {script} 的脚本"));
        return true;
    };
    let Some(columns) = column(m, v) else { return true };
    match kind(m, number) {
        Some(0) => sorted(m, number, numbers, &columns, |m, list| {
            by_script(m, list, part, |m, at, value| m.state.registers[at] = value)
        }),
        Some(1) => sorted(m, number, texts, &columns, |m, list| {
            by_script(m, list, part, |m, at, text| {
                m.spend(text.len());
                m.state.strings[at] = text;
            })
        }),
        _ => sorted(m, number, places, &columns, |m, list| {
            by_script(m, list, part, |m, at, place| m.state.positions[at] = place)
        }),
    }
}

fn create(m: &mut Machine, v: Given) -> bool {
    let (kind, sizes) = (m.get(v, 1), indices(m, v, 2));
    let wanted: Option<Vec<_>> = sizes.iter().map(|size| usize::try_from(*size).ok()).collect();
    let each = [size_of::<i64>(), size_of::<String>(), size_of::<Position>()];
    let each = usize::try_from(kind).ok().and_then(|kind| each.get(kind));
    if let (Some(sizes), Some(each)) = (&wanted, each)
        && m.claim(sizes, *each).is_none()
    {
        return false;
    }
    let array = wanted.filter(|sizes| !sizes.is_empty()).and_then(|sizes| match kind {
        0 => Array::new(sizes).map(Object::Numbers),
        1 => Array::new(sizes).map(Object::Texts),
        2 => Array::new(sizes).map(Object::Places),
        _ => None,
    });
    if let Some(array) = array {
        return m.keep(v, array);
    }
    // Sizes that are too small are not told.
    if each.is_none() || !(1..=MOST_SIZES).contains(&sizes.len()) {
        let sizes = shown(&sizes);
        m.wrong(say!(
            "there can be no array of kind {kind} with the sizes {sizes}",
            "建不了种类 {kind}、大小 {sizes} 的数组"
        ));
    }
    m.put(v, 0, 0);
    true
}

/// Whether a value names a register for an element of this kind, if there are registers for it. Otherwise that is
/// written down.
fn takes(m: &mut Machine, v: Given, at: usize, kind: i64) -> bool {
    match kind {
        0 => true,
        1 => m.known_register(v, at).is_some(),
        _ => m.known_positions(v, [at]).is_some(),
    }
}

/// Takes an array with one dimension less, or a single value, off the end.
fn pop(m: &mut Machine, v: Given) -> bool {
    let number = m.get(v, 1);
    let Some(kind) = kind(m, number) else { return true };
    let sizes = m.state.objects.get(number).map_or(vec![], |object| object.sizes().to_vec());
    if sizes[0] == 0 {
        m.wrong(say!("array {number} is empty", "数组 {number} 是空的"));
        return true;
    }
    if let [_, rest @ ..] = &sizes[..]
        && !rest.is_empty()
    {
        fn off<T: Element>(array: &mut Array<T>, sizes: Vec<usize>) -> Array<T> {
            let left = array.elements.len() - array.stride();
            array.sizes[0] -= 1;
            Array { sizes, elements: array.elements.split_off(left) }
        }
        let taken = m.state.objects.change(number, |object| match object {
            Object::Numbers(array) => Some(Object::Numbers(off(array, rest.to_vec()))),
            Object::Texts(array) => Some(Object::Texts(off(array, rest.to_vec()))),
            Object::Places(array) => Some(Object::Places(off(array, rest.to_vec()))),
            Object::Dictionary(_) => None,
        });
        return match taken {
            Some(Ok(Some(array))) => m.keep(v, array),
            _ => true,
        };
    }
    if !takes(m, v, 0, kind) {
        return true;
    }
    match kind {
        0 => {
            let value = m.state.objects.pop(number, numbers).unwrap_or(0);
            m.put(v, 0, value);
        }
        1 => {
            let text = m.state.objects.pop(number, texts).unwrap_or_default();
            m.put_text(v, 0, text);
        }
        _ => {
            let place = m.state.objects.pop(number, places).unwrap_or_default();
            m.put_position(v, 0, place);
        }
    }
    true
}

fn push(m: &mut Machine, v: Given) -> bool {
    let number = m.get(v, 0);
    let Some(kind) = kind(m, number) else { return true };
    let sizes = m.state.objects.get(number).map_or(vec![], |object| object.sizes().to_vec());
    if sizes.len() == 1 {
        let pushed = match kind {
            0 => m.state.objects.push(number, numbers, narrow(m.get(v, 1))),
            1 => {
                let Some(text) = m.known_text(v, 1) else { return true };
                m.state.objects.push(number, texts, text)
            }
            _ => {
                let Some([place]) = m.known_positions(v, [1]) else { return true };
                m.state.objects.push(number, places, place)
            }
        };
        return done(m, number, &[], pushed);
    }
    let other = m.get(v, 1);
    if !claim_like(m, other) {
        return false;
    }
    let fits = |object: &&Object| object.kind() == kind && *object.sizes() == sizes[1..];
    let Some(more) = m.state.objects.get(other).filter(fits).cloned() else {
        let wanted = shown(&sizes[1..].iter().map(|size| *size as i64).collect::<Vec<_>>());
        m.wrong(say!(
            "only an array of the same kind with the sizes {wanted} can be added to array {number}, and {other} is none",
            "数组 {number} 只能加入同种、大小 {wanted} 的数组，{other} 不是"
        ));
        return true;
    };
    let pushed = m.state.objects.change(number, |object| {
        match (object, more) {
            (Object::Numbers(array), Object::Numbers(more)) => {
                array.sizes[0] += 1;
                array.elements.extend(more.elements);
            }
            (Object::Texts(array), Object::Texts(more)) => {
                array.sizes[0] += 1;
                array.elements.extend(more.elements);
            }
            (Object::Places(array), Object::Places(more)) => {
                array.sizes[0] += 1;
                array.elements.extend(more.elements);
            }
            _ => {}
        };
    });
    match pushed {
        Some(Err(Full)) => m.full(),
        _ => true,
    }
}

fn set_all(m: &mut Machine, v: Given) -> bool {
    let number = m.get(v, 0);
    let Some(kind) = kind(m, number) else { return true };
    let (value, place) = (narrow(m.get(v, 1)), m.position(v, 1));
    let text = if kind == 1 { m.known_text(v, 1) } else { Some(String::new()) };
    let Some(text) = text.filter(|_| kind != 2 || m.known_positions(v, [1]).is_some()) else {
        return true;
    };
    let count = m.state.objects.get(number).map_or(0, |object| object.sizes().iter().product());
    if m.claim(&[count], size_of::<Position>().max(text.len())).is_none() {
        return false;
    }
    let changed = m.state.objects.change(number, |object| match object {
        Object::Numbers(array) => array.elements.fill(value),
        Object::Texts(array) => array.elements.fill(text),
        Object::Places(array) => array.elements.fill(place),
        Object::Dictionary(_) => {}
    });
    match changed {
        Some(Err(Full)) => m.full(),
        _ => true,
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("dict_create", |m, v| m.keep(v, Object::Dictionary(Entries::new()))),
    ("dict_free", |m, v| {
        let number = m.get(v, 0);
        if is_dictionary(m, v, 0) {
            m.state.objects.remove(number);
        }
        true
    }),
    ("dict_load_file", |m, v| match m.get(v, 3) {
        1 => load_file(m, v, "ini", |bytes| Some(files::from_lines(&text_of(bytes)))),
        _ => load_file(m, v, "wsedict", files::dictionary),
    }),
    ("dict_load_dict", |m, v| {
        let mode = m.get(v, 2);
        if !is_dictionary(m, v, 0) || !is_dictionary(m, v, 1) || !matches!(mode, 1 | 2) {
            return true;
        }
        if !claim_like(m, m.get(v, 1)) {
            return false;
        }
        let found = look(m, v, 1, Clone::clone);
        load(m, v, mode, found)
    }),
    ("dict_save", |m, v| match m.get(v, 2) {
        1 => save_file(m, v, "ini", |entries| files::lines(entries).into_bytes()),
        _ => save_file(m, v, "wsedict", files::dictionary_bytes),
    }),
    ("dict_clear", |m, v| load(m, v, 0, None)),
    ("dict_is_empty", |m, v| look(m, v, 0, Entries::is_empty).unwrap_or(true)),
    ("dict_has_key", |m, v| {
        let Some(key) = m.known_text(v, 1) else { return true };
        look(m, v, 0, |entries| entries.contains_key(&key)).unwrap_or(false)
    }),
    ("dict_get_size", |m, v| {
        let count = look(m, v, 1, Entries::len).unwrap_or(0);
        m.put(v, 0, count as i64);
        true
    }),
    ("dict_delete_file", |m, v| {
        delete_file(m, v, if m.get(v, 1) == 1 { "ini" } else { "wsedict" })
    }),
    ("dict_get_str", |m, v| {
        let otherwise = if v.count > 3 { m.known_text(v, 3) } else { Some(String::new()) };
        let (Some(key), Some(otherwise)) = (m.known_text(v, 2), otherwise) else { return true };
        if let Some(found) = look(m, v, 1, |entries| entries.get(&key).cloned()) {
            let text = found.unwrap_or(otherwise);
            m.spend(text.len());
            m.put_text(v, 0, text);
        }
        true
    }),
    ("dict_get_int", |m, v| {
        let (Some(key), otherwise) = (m.known_text(v, 2), m.get(v, 3)) else { return true };
        let found = look(m, v, 1, |entries| entries.get(&key).map(|text| leading_whole(text)));
        let near = |number: i64| number.clamp(i32::MIN.into(), i32::MAX.into());
        m.put(v, 0, found.map_or(0, |found| found.map_or(otherwise, near)));
        true
    }),
    ("dict_set_str", |m, v| m.known_text(v, 2).is_none_or(|value| write(m, v, value))),
    ("dict_set_int", |m, v| write(m, v, narrow(m.get(v, 2)).to_string())),
    ("dict_get_key_by_iterator", |m, v| {
        // One below 0 is the first one.
        let index = m.get(v, 2).max(0) as usize;
        // It has to be counted off.
        let count = look(m, v, 1, Entries::len).unwrap_or(0);
        m.spend(index.min(count) * 64);
        if let Some(key) = look(m, v, 1, |entries| entries.keys().nth(index).cloned()) {
            m.put_text(v, 0, key.unwrap_or_default());
        }
        true
    }),
    ("dict_get_pos", |m, v| {
        let otherwise = match v.count > 3 {
            true => m.known_positions(v, [3]),
            false => Some([Position::default()]),
        };
        let (Some(key), Some([otherwise])) = (m.known_text(v, 2), otherwise) else { return true };
        match look(m, v, 1, |entries| entries.get(&key).map(|text| Position::read(text))) {
            Some(found) => m.put_position(v, 0, found.flatten().unwrap_or(otherwise)),
            None => true,
        }
    }),
    ("dict_set_pos", |m, v| {
        m.known_positions(v, [2]).is_none_or(|[place]| write(m, v, place.written()))
    }),
    ("dict_load_file_json", |m, v| {
        load_file(m, v, "json", |bytes| files::from_json(&text_of(bytes)))
    }),
    ("dict_save_json", |m, v| {
        save_file(m, v, "json", |entries| {
            serde_json::to_vec_pretty(entries).expect("texts always become JSON")
        })
    }),
    ("dict_from_url_encoded_json", |m, v| {
        let Some(text) = m.known_text(v, 1).map(|text| text.replace('+', " ")) else {
            return true;
        };
        m.spend(text.len() * 8);
        let found = files::from_json(&files::from_url(&text));
        load(m, v, m.get(v, 2), found)
    }),
    ("dict_to_url_encoded_json", |m, v| {
        let number = m.get(v, 1);
        let bytes = m.state.objects.get(number).map_or(0, Object::bytes);
        if bytes > MOST_TEXT {
            m.wrong(say!(
                "dictionary {number} is too long for a text",
                "字典 {number} 太长，放不进一段文字"
            ));
            return true;
        }
        m.spend(bytes * 4);
        // What WSE writes ends with the end of a line.
        if let Some(text) = look(m, v, 1, |entries| files::to_url(&(json(entries) + "\n"))) {
            m.put_text(v, 0, fitting(&text));
        }
        true
    }),
    ("dict_erase", |m, v| {
        let (number, Some(key)) = (m.get(v, 0), m.known_text(v, 1)) else { return true };
        if is_dictionary(m, v, 0) {
            m.state.objects.erase(number, &key);
        }
        true
    }),
    ("dict_delete_file_json", |m, v| delete_file(m, v, "json")),
    ("array_create", create),
    ("array_free", |m, v| {
        let number = m.get(v, 0);
        if kind(m, number).is_some() {
            m.state.objects.remove(number);
        }
        true
    }),
    ("array_copy", |m, v| {
        let number = m.get(v, 1);
        if kind(m, number).is_none() {
            return true;
        }
        if !claim_like(m, number) {
            return false;
        }
        let Some(array) = m.state.objects.get(number).cloned() else { return true };
        m.keep(v, array)
    }),
    ("array_save_file", |m, v| {
        let number = m.get(v, 0);
        if kind(m, number).is_none() {
            return true;
        }
        let Some(path) = m.file(v, 1, "wsearray") else { return true };
        if !claim_like(m, number) {
            return false;
        }
        if let Some(bytes) = m.state.objects.get(number).and_then(files::array_bytes) {
            m.write_file(&path, &bytes);
        }
        true
    }),
    ("array_load_file", |m, v| {
        let Some(path) = m.file(v, 1, "wsearray") else { return true };
        match m.read_file(&path).and_then(|bytes| files::array(&bytes)) {
            Some(array) => m.keep(v, array),
            None => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                m.wrong(say!("there is no file {name} with an array", "没有存着数组的文件 {name}"));
                m.put(v, 0, 0);
                true
            }
        }
    }),
    ("array_delete_file", |m, v| delete_file(m, v, "wsearray")),
    ("array_set_val", |m, v| {
        let (number, indices) = (m.get(v, 0), indices(m, v, 2));
        let written = match kind(m, number) {
            None => return true,
            Some(0) => m.state.objects.put(number, numbers, &indices, narrow(m.get(v, 1))),
            Some(1) => {
                let Some(text) = m.known_text(v, 1) else { return true };
                m.state.objects.put(number, texts, &indices, text)
            }
            Some(_) => {
                let Some([place]) = m.known_positions(v, [1]) else { return true };
                m.state.objects.put(number, places, &indices, place)
            }
        };
        done(m, number, &indices, written)
    }),
    ("array_set_val_all", set_all),
    ("array_get_val", |m, v| {
        let (number, indices) = (m.get(v, 1), indices(m, v, 2));
        match m.state.objects.get(number) {
            Some(Object::Numbers(array)) => {
                if let Some(value) = element(array, &indices) {
                    m.put(v, 0, value);
                    return true;
                }
            }
            Some(Object::Texts(array)) => {
                if let Some(text) = element(array, &indices) {
                    m.spend(text.len());
                    m.put_text(v, 0, text);
                    return true;
                }
            }
            Some(Object::Places(array)) => {
                if let Some(place) = element(array, &indices) {
                    return m.put_position(v, 0, place);
                }
            }
            _ => {}
        }
        if kind(m, number).is_some() {
            m.wrong(outside(number, &indices));
        }
        true
    }),
    ("array_push", push),
    ("array_pop", pop),
    ("array_resize_dim", |m, v| {
        let (number, which, size) = (m.get(v, 0), m.get(v, 1), m.get(v, 2));
        if kind(m, number).is_none() {
            return true;
        }
        let Some(array) = m.state.objects.get(number) else { return true };
        let (mut sizes, each) = (array.sizes().to_vec(), array.each());
        let place = usize::try_from(which).ok().filter(|which| *which < sizes.len());
        let (Some(place), Ok(new @ 1..)) = (place, usize::try_from(size)) else {
            m.wrong(say!(
                "dimension {which} of array {number} cannot have the size {size}",
                "数组 {number} 的第 {which} 维不能改成 {size}"
            ));
            return true;
        };
        // All of it is made anew, however little is left of it.
        let old = sizes[place];
        sizes[place] = new.max(old);
        if m.claim(&sizes, each).is_none() {
            return false;
        }
        match m.state.objects.resize(number, place, new) {
            Ok(()) => true,
            Err(Full) => m.full(),
        }
    }),
    ("array_get_dim_size", |m, v| {
        let (number, which) = (m.get(v, 1), usize::try_from(m.get(v, 2)).unwrap_or(usize::MAX));
        if kind(m, number).is_some() {
            let size = m.state.objects.get(number).and_then(|object| object.sizes().get(which));
            m.put(v, 0, size.map_or(-1, |size| *size as i64));
        }
        true
    }),
    ("array_get_dim_count", |m, v| {
        let number = m.get(v, 1);
        if kind(m, number).is_some() {
            let count = m.state.objects.get(number).map_or(0, |object| object.sizes().len());
            m.put(v, 0, count as i64);
        }
        true
    }),
    ("array_get_type_id", |m, v| {
        let number = m.get(v, 1);
        if let Some(kind) = kind(m, number) {
            m.put(v, 0, kind);
        }
        true
    }),
    ("array_sort", sort),
    ("array_sort_custom", sort_custom),
    ("array_eq", |m, v| same(m, v) == Some(true)),
    ("array_neq", |m, v| same(m, v) == Some(false)),
    ("array_gt", |m, v| ordering(m, v).is_some_and(Ordering::is_gt)),
    ("array_ge", |m, v| ordering(m, v).is_some_and(Ordering::is_ge)),
    ("array_lt", |m, v| ordering(m, v).is_some_and(Ordering::is_lt)),
    ("array_le", |m, v| ordering(m, v).is_some_and(Ordering::is_le)),
];
