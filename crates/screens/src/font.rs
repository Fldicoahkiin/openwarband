//! The fonts of the game: a picture with all letters, and a file that says where each of them lies.

use openwarband_table::{Problem, say};
use std::collections::HashMap;

/// A letter in the picture of its font. Lengths are points of that picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    /// `u`, `v`, `w` and `h` of the file: left, top, right and bottom. The ink begins at the first two. How the
    /// last two lie to its end depends on the program that made the font.
    pub area: [f32; 4],
    /// From where the letter begins to the left edge of its area.
    pub before: f32,
    /// How far the ink reaches above the line that letters stand on.
    pub above: f32,
    /// From that edge to where the next letter begins.
    pub step: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// Width and height of the picture that the numbers belong to. The picture itself may be larger.
    pub picture: [f32; 2],
    /// Empty points between letters in the picture.
    pub padding: f32,
    /// How high its letters are meant to be, in points of the picture.
    pub size: f32,
    /// Its letters come out so much larger, from 1.
    pub scale: f32,
    /// Between two lines, as a share of the usual.
    pub spacing: f32,
    letters: HashMap<char, Letter>,
    /// Areas are smaller than the ink, by the padding on each side.
    inset: bool,
}

/// The original makes a space wider than its number, by so many points of the picture in any font.
const SPACE: f32 = 4.0;

/// The attributes of a tag: names, and numbers in quotation marks.
fn attributes(tag: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = tag;
    std::iter::from_fn(move || {
        let (name, after) = rest.split_once('=')?;
        let (value, after) = after.trim_start().strip_prefix('"')?.split_once('"')?;
        rest = after;
        Some((name.split_whitespace().next_back()?, value))
    })
}

impl Font {
    /// Reads `font_data.xml`. A letter without ink, such as a space, only has a step.
    pub fn read(text: &str) -> Result<Self, Problem> {
        let line = |place: usize| text[..place].matches('\n').count() as u32 + 1;
        let mut font: Option<Self> = None;
        let mut place = 0;
        while let Some(start) = text[place..].find('<').map(|start| place + start) {
            let end = text[start + 1..].find(['<', '>']).map(|end| end + 1);
            let Some(length) = end.filter(|end| text[start + end..].starts_with('>')) else {
                return Err(Problem::new(
                    line(start),
                    say!("a tag has no end", "有一个标签没有结束"),
                ));
            };
            let tag = &text[start + 1..start + length];
            place = start + length + 1;
            let (kind, tag) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            if !matches!(kind, "FontData" | "character") {
                continue;
            }
            let mut numbers = HashMap::new();
            for (name, value) in attributes(tag) {
                let number: f32 =
                    value.parse().ok().filter(|n: &f32| n.is_finite()).ok_or_else(|| {
                        let value: String = value.chars().take(20).collect();
                        let what = say!("{name} is no number: {value}", "{name} 不是数字：{value}");
                        Problem::new(line(start), what)
                    })?;
                numbers.insert(name, number);
            }
            let get = |name: &str| numbers.get(name).copied();
            let needs = |name: &str| {
                get(name).ok_or_else(|| {
                    Problem::new(line(start), say!("{name} is missing here", "这里缺少 {name}"))
                })
            };
            match (kind, &mut font) {
                ("FontData", None) => {
                    font = Some(Self {
                        picture: [needs("width")?, needs("height")?],
                        padding: get("padding").unwrap_or(0.0),
                        size: needs("font_size")?,
                        scale: get("font_scale").unwrap_or(100.0) / 100.0,
                        spacing: get("line_spacing").unwrap_or(100.0) / 100.0,
                        letters: HashMap::new(),
                        inset: false,
                    });
                }
                ("character", Some(font)) => {
                    let Some(letter) = char::from_u32(needs("code")? as u32) else { continue };
                    let area = match [get("u"), get("v"), get("w"), get("h")] {
                        [Some(u), Some(v), Some(w), Some(h)] => [u, v, w, h],
                        _ => [0.0; 4],
                    };
                    let known = Letter {
                        area,
                        before: get("preshift").unwrap_or(0.0),
                        above: get("yadjust").unwrap_or(0.0),
                        step: needs("postshift")? + if area == [0.0; 4] { SPACE } else { 0.0 },
                    };
                    // Only then can thin letters end before they begin.
                    let [left, top, right, bottom] = area;
                    font.inset |= right < left || bottom < top;
                    font.letters.insert(letter, known);
                }
                _ => {
                    let what =
                        say!("this belongs into <FontData>", "这一项应该写在 <FontData> 里面");
                    return Err(Problem::new(line(start), what));
                }
            }
        }
        font.ok_or_else(|| Problem::new(1, say!("there is no <FontData>", "没有 <FontData>")))
    }

    /// How far a letter goes beyond its area, on the left, at the top, on the right and at the bottom, with
    /// a rim of so many points. The Latin font has the empty points on the right and below in the area. The
    /// Chinese ones leave out the padding on all sides, and with it the edge of the ink.
    pub fn reach(&self, rim: f32) -> [f32; 4] {
        match self.inset {
            true => [self.padding + 1.0; 4],
            false => [rim, rim, 0.0, 0.0],
        }
    }

    pub fn letter(&self, letter: char) -> Option<&Letter> {
        self.letters.get(&letter)
    }

    pub fn letters(&self) -> impl Iterator<Item = (char, &Letter)> {
        self.letters.iter().map(|(letter, known)| (*letter, known))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the file of the game begins, with letters of our own.
    const FONT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\r\n\
        <FontData width=\"64\" height=\"32\" padding=\"2\" font_size=\"20\" font_scale=\"100\" line_spacing=\"100\">\r\n\
        <FontDetails>\r\n\
        \x20   <character code=\"32\" postshift=\"6\" />\r\n\
        \x20   <character code=\"65\" page=\"0\" u=\"4\" v=\"5\" w=\"13\" h=\"18\" preshift=\"-1\" yadjust=\"14\" postshift=\"11\" />\r\n\
        </FontDetails>\r\n</FontData>\r\n";

    #[test]
    fn a_letter_has_its_ink_and_its_step() {
        let font = Font::read(FONT).unwrap();
        assert_eq!((font.picture, font.padding, font.size), ([64.0, 32.0], 2.0, 20.0));
        let a = Letter { area: [4.0, 5.0, 13.0, 18.0], before: -1.0, above: 14.0, step: 11.0 };
        assert_eq!(font.letter('A'), Some(&a));
        let space = font.letter(' ').unwrap();
        assert_eq!((space.area, space.step), ([0.0; 4], 10.0));
        assert_eq!(font.letter('B'), None);
    }

    #[test]
    fn mistakes_name_their_line() {
        let line = |from: &str, to: &str| Font::read(&FONT.replace(from, to)).unwrap_err().line;
        assert_eq!(line("postshift=\"11\"", "postshift=\"wide\""), 5);
        assert_eq!(line(" postshift=\"6\"", ""), 4);
        assert_eq!(line("<FontData ", "<Fonts "), 4);
        assert_eq!(line("postshift=\"11\" />\r\n", "postshift=\"11\" "), 5);
    }

    #[test]
    #[ignore = "needs OPENWARBAND_GAME"]
    fn fonts_of_the_game_lie_within_their_pictures() {
        let game = std::path::PathBuf::from(std::env::var_os("OPENWARBAND_GAME").unwrap());
        for (file, count) in [
            ("Data/font_data.xml", 755),
            ("Data/languages/cns/font_data.xml", 6991),
            ("Data/languages/cnt/font_data.xml", 13404),
        ] {
            let font = Font::read(&std::fs::read_to_string(game.join(file)).unwrap()).unwrap();
            assert_eq!(font.letters().count(), count, "{file}");
            let [width, height] = font.picture;
            let odd =
                font.letters().filter(|(_, Letter { area: [left, top, right, bottom], .. })| {
                    // Chinese fonts leave twice the padding out of the ink, so a space ends before it begins.
                    let room = 2.0 * font.padding + 1.0;
                    let whole = left - right <= room && top - bottom <= room;
                    !(whole && *left >= 0.0 && *top >= 0.0 && *right <= width && *bottom <= height)
                });
            assert_eq!(odd.count(), 0, "{file}");
        }
    }
}
