//! Names in files: their length, and the encodings that MMD uses.

use encoding_rs::{Encoding, GB18030, SHIFT_JIS};
use std::{collections::HashMap, fmt};

/// The longest name that is kept, in bytes. Names are copied to everything that belongs to a thing.
pub const LONGEST: usize = 256;

/// The start of a text, up to the longest that is kept. Nothing behind it is copied or worked out.
pub fn short(text: impl fmt::Display) -> String {
    struct Start(String);
    impl fmt::Write for Start {
        fn write_str(&mut self, more: &str) -> fmt::Result {
            let left = LONGEST - self.0.len();
            self.0.push_str(&more[..more.floor_char_boundary(left)]);
            if more.len() > left { Err(fmt::Error) } else { Ok(()) }
        }
    }
    let mut start = Start(String::new());
    // An error says that the text goes on.
    let _ = fmt::write(&mut start, format_args!("{text}"));
    start.0
}

pub fn shorten(name: &mut String) {
    if name.len() > LONGEST {
        name.truncate(name.floor_char_boundary(LONGEST));
        name.shrink_to_fit();
    }
}

/// How many bytes a motion file keeps of a name.
const KEPT: usize = 15;

/// Text in a field of fixed size, which ends at the first zero. The second name is the same bytes
/// read as Chinese, if that makes sense: programs in China write them that way.
pub fn decode(field: &[u8]) -> (String, String) {
    let bytes = field.split(|b| *b == 0).next().unwrap_or_default();
    let japanese = whole(bytes, SHIFT_JIS);
    let chinese = whole(bytes, GB18030).unwrap_or_default();
    match japanese {
        Some(name) if name == chinese => (name, String::new()),
        Some(name) => (name, chinese),
        None if !chinese.is_empty() => (chinese, String::new()),
        None => (SHIFT_JIS.decode_without_bom_handling(bytes).0.into_owned(), String::new()),
    }
}

/// The text, if all of it makes sense. A cut may have gone through the middle of a character.
fn whole(bytes: &[u8], encoding: &'static Encoding) -> Option<String> {
    let read = |bytes| encoding.decode_without_bom_handling_and_without_replacement(bytes);
    let cut = || read(&bytes[..bytes.len() - 1]);
    read(bytes).or_else(|| (bytes.len() + 1 >= KEPT).then(cut).flatten()).map(|t| t.into_owned())
}

/// Finds a name among many, also if it was cut.
pub struct Index<'a> {
    whole: HashMap<&'a str, usize>,
    cut: HashMap<Vec<u8>, usize>,
}

fn encode(name: &str) -> Option<Vec<u8>> {
    let (bytes, _, unknown) = SHIFT_JIS.encode(name);
    (!unknown).then(|| bytes.into_owned())
}

impl<'a> Index<'a> {
    pub fn new(names: impl Iterator<Item = &'a str>) -> Self {
        let mut index = Self { whole: HashMap::new(), cut: HashMap::new() };
        for (n, name) in names.enumerate() {
            index.whole.entry(name).or_insert(n);
            for bytes in
                [encode(name), Some(GB18030.encode(name).0.into_owned())].into_iter().flatten()
            {
                // Both what fits, and what is left when half a character is dropped.
                if bytes.len() >= KEPT {
                    index.cut.entry(bytes[..KEPT].to_vec()).or_insert(n);
                    index.cut.entry(bytes[..KEPT - 1].to_vec()).or_insert(n);
                }
            }
        }
        index
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.whole.get(name).copied().or_else(|| {
            let bytes = [encode(name), Some(GB18030.encode(name).0.into_owned())];
            bytes.into_iter().flatten().find_map(|b| self.cut.get(&b).copied())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cut_in_the_middle_of_a_character_is_found() {
        // 18 bytes in Shift JIS; the cut leaves seven characters and a half.
        let long = "左スカート前中央下";
        let (bytes, _, _) = SHIFT_JIS.encode(long);
        let (name, _) = decode(&bytes[..15]);
        assert_eq!(name, "左スカート前中");
        assert_eq!(Index::new(["頭", long].into_iter()).find(&name), Some(1));
    }

    #[test]
    fn a_name_written_in_chinese_is_found_by_its_second_reading() {
        let (bytes, _, _) = GB18030.encode("脚本");
        let (name, other) = decode(&bytes);
        let index = Index::new(["脚本"].into_iter());
        assert_eq!(index.find(&name).or_else(|| index.find(&other)), Some(0));
    }

    #[test]
    fn a_short_name_does_not_match_a_longer_one() {
        assert_eq!(Index::new(["左足首"].into_iter()).find("左足"), None);
    }
}
