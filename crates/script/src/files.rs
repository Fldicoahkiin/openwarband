//! Files in which scripts keep dictionaries and arrays from one game to the next.

use crate::{
    machine::{Given, Machine},
    objects::{Array, Element, Object, fitting},
    state::Position,
};
use openwarband_words::{Words, say};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Bytes of one file, and of all that one module may keep.
const MOST_FILE: u64 = 1 << 26;
const MOST_FOLDER: u64 = 1 << 30;

const DICTIONARY: i32 = 0x5753_4544;
const DICTIONARY_VERSION: i32 = 2;
const ARRAY: i32 = 0x5753_4541;
const ARRAY_VERSION: i32 = 1;

impl Machine {
    /// The file that a script means. It is given a name only, without a folder.
    pub(crate) fn file(&mut self, given: Given, at: usize, ending: &str) -> Option<PathBuf> {
        let text = self.short_text(given, at);
        let name = text.trim().trim_start_matches('.').trim();
        let is_name = |letter: char| !letter.is_control() && !"<>:\"/\\|?*".contains(letter);
        if name.is_empty() || !name.chars().all(is_name) {
            self.wrong(say!(
                "{text:?} is no name for a file; it is made without a folder and without any of <>:\"/\\|?*",
                "{text:?} 不能当文件名；只写名称，不写文件夹，也不能有 <>:\"/\\|?*"
            ));
            return None;
        }
        let Some(folder) = &self.storage else {
            self.wrong(say!("there is no folder for files here", "这里没有放文件的文件夹"));
            return None;
        };
        Some(folder.join(format!("{name}.{ending}")))
    }

    /// The contents of a file. One that is not there is only told where somebody has asked for it.
    pub(crate) fn read_file(&mut self, path: &Path) -> Option<Vec<u8>> {
        let length = fs::metadata(path).ok()?.len();
        if length > MOST_FILE {
            let (mb, most) = (length >> 20, MOST_FILE >> 20);
            self.wrong(say!(
                "the file has {mb} MB, and may have {most}",
                "文件有 {mb} MB，最多只能 {most} MB"
            ));
            return None;
        }
        self.spend(length as usize * 4);
        fs::read(path).ok()
    }

    pub(crate) fn write_file(&mut self, path: &Path, bytes: &[u8]) {
        self.spend(bytes.len() * 16 + 65536);
        if let Err(why) = write(path, bytes) {
            self.wrong(why);
        }
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), Words> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let failed =
        |error: std::io::Error| say!("the file cannot be written: {error}", "写不了文件：{error}");
    fs::create_dir_all(folder).map_err(failed)?;
    let used = fs::read_dir(folder).map_err(failed)?.flatten();
    let used: u64 = used.filter_map(|file| Some(file.metadata().ok()?.len().max(4096))).sum();
    if bytes.len() as u64 > MOST_FILE || used + bytes.len() as u64 > MOST_FOLDER {
        let (file, all) = (MOST_FILE >> 20, MOST_FOLDER >> 20);
        return Err(say!(
            "a file has {file} MB at most, and all files of a module {all} MB",
            "一个文件最多 {file} MB，一个模组的文件一共最多 {all} MB"
        ));
    }
    // Whatever goes wrong meanwhile, the file from before stays whole.
    let part = path.with_extension("part");
    let mut file = fs::File::create(&part).map_err(failed)?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(failed)?;
    drop(file);
    fs::rename(&part, path).map_err(failed)
}

/// Takes numbers and texts off the front of a file.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(self.number()?).ok()
    }

    fn text(&mut self, count: usize) -> Option<String> {
        self.take(count).map(|bytes| fitting(&String::from_utf8_lossy(bytes)))
    }
}

pub(crate) type Entries = BTreeMap<String, String>;

fn count(count: usize) -> [u8; 4] {
    i32::try_from(count).unwrap_or(i32::MAX).to_le_bytes()
}

pub(crate) fn dictionary_bytes(entries: &Entries) -> Vec<u8> {
    let mut out = [DICTIONARY, DICTIONARY_VERSION].map(i32::to_le_bytes).concat();
    out.extend(count(entries.len()));
    for (key, value) in entries {
        out.extend([count(key.len()), count(value.len())].concat());
        out.extend(key.bytes().chain(value.bytes()));
    }
    out
}

/// What a file has, or nothing if it is no dictionary. A damaged one gives what stands before the damage.
pub(crate) fn dictionary(file: &[u8]) -> Option<Entries> {
    let mut bytes = Bytes(file);
    let is_known = bytes.number()? == DICTIONARY && bytes.number()? <= DICTIONARY_VERSION;
    let count = bytes.count().filter(|_| is_known)?;
    let mut entries = Entries::new();
    for _ in 0..count {
        let entry = (|| {
            let (key, value) = (bytes.count()?, bytes.count()?);
            Some((bytes.text(key)?, bytes.text(value)?))
        })();
        let Some((key, value)) = entry else { break };
        entries.insert(key, value);
    }
    Some(entries)
}

/// The entries of a JSON object whose values are texts, numbers, or true and false.
pub(crate) fn from_json(text: &str) -> Option<Entries> {
    use serde_json::Value;
    let Value::Object(object) = serde_json::from_str(text).ok()? else { return None };
    let entries = object.into_iter().filter_map(|(key, value)| {
        let value = match value {
            Value::String(text) => fitting(&text),
            Value::Null => String::new(),
            Value::Array(_) | Value::Object(_) => return None,
            other => other.to_string(),
        };
        Some((fitting(&key), value))
    });
    Some(entries.collect())
}

/// Lines of `key = value`. Remarks and headings mean nothing.
pub(crate) fn from_lines(text: &str) -> Entries {
    let lines = text.lines().filter(|line| !line.trim_start().starts_with([';', '#', '[']));
    let entries = lines.filter_map(|line| line.split_once('='));
    entries.map(|(key, value)| (fitting(key.trim()), fitting(value.trim()))).collect()
}

pub(crate) fn lines(entries: &Entries) -> String {
    entries.iter().map(|(key, value)| format!("{key} = {value}\n")).collect()
}

/// Something that a file of an array can hold.
pub(crate) trait Stored: Element {
    const KIND: i32;
    fn store(&self) -> Vec<u8>;
    fn read(bytes: &[u8]) -> Self;
}

impl Stored for i64 {
    const KIND: i32 = 0;

    /// WSE has four bytes for a number. Only one that does not fit takes eight.
    fn store(&self) -> Vec<u8> {
        i32::try_from(*self)
            .map_or(self.to_le_bytes().to_vec(), |small| small.to_le_bytes().to_vec())
    }

    fn read(bytes: &[u8]) -> Self {
        let small = bytes.try_into().map(|bytes| i32::from_le_bytes(bytes).into());
        small.or_else(|_| bytes.try_into().map(i64::from_le_bytes)).unwrap_or(0)
    }
}

impl Stored for String {
    const KIND: i32 = 1;

    fn store(&self) -> Vec<u8> {
        self.clone().into_bytes()
    }

    fn read(bytes: &[u8]) -> Self {
        fitting(&String::from_utf8_lossy(bytes))
    }
}

impl Stored for Position {
    const KIND: i32 = 2;

    fn store(&self) -> Vec<u8> {
        self.nine().iter().flat_map(|number| number.to_le_bytes()).collect()
    }

    fn read(bytes: &[u8]) -> Self {
        let mut numbers = [0.0; 9];
        for (number, bytes) in numbers.iter_mut().zip(bytes.as_chunks().0) {
            *number = f32::from_le_bytes(*bytes);
        }
        Self::of_nine(numbers)
    }
}

fn stored<T: Stored>(array: &Array<T>) -> Vec<u8> {
    let mut out = [ARRAY, ARRAY_VERSION, T::KIND].map(i32::to_le_bytes).concat();
    out.extend(count(array.sizes.len()));
    array.sizes.iter().for_each(|size| out.extend(count(*size)));
    for element in &array.elements {
        let bytes = element.store();
        out.extend(count(bytes.len()));
        out.extend(bytes);
    }
    out
}

pub(crate) fn array_bytes(object: &Object) -> Option<Vec<u8>> {
    match object {
        Object::Numbers(array) => Some(stored(array)),
        Object::Texts(array) => Some(stored(array)),
        Object::Places(array) => Some(stored(array)),
        Object::Dictionary(_) => None,
    }
}

fn elements<T: Stored>(sizes: Vec<usize>, mut bytes: Bytes) -> Option<Array<T>> {
    // Every element has four bytes at least, so a small file does not ask for much.
    let wanted = sizes.iter().try_fold(1usize, |all, size| all.checked_mul(*size))?;
    if wanted > bytes.0.len() / 4 {
        return None;
    }
    let mut array = Array::<T>::new(sizes)?;
    for element in &mut array.elements {
        let count = bytes.count()?;
        *element = T::read(bytes.take(count)?);
    }
    Some(array)
}

pub(crate) fn array(file: &[u8]) -> Option<Object> {
    let mut bytes = Bytes(file);
    let is_known = bytes.number()? == ARRAY && bytes.number()? <= ARRAY_VERSION;
    let kind = bytes.number().filter(|_| is_known)?;
    let count = bytes.count().filter(|count| *count <= crate::objects::MOST_SIZES)?;
    let sizes = (0..count).map(|_| bytes.count()).collect::<Option<Vec<_>>>()?;
    match kind {
        0 => elements(sizes, bytes).map(Object::Numbers),
        1 => elements(sizes, bytes).map(Object::Texts),
        2 => elements(sizes, bytes).map(Object::Places),
        _ => None,
    }
}

/// Decodes `%41` and its like. What is no such sign stays.
pub(crate) fn from_url(text: &str) -> String {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        match (bytes[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Everything but letters and digits as `%41`.
pub(crate) fn to_url(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte.is_ascii_alphanumeric() {
            true => out.push(byte.into()),
            false => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
