//! Sets texts: which letter stands where, and where a line ends.
//!
//! The numbers here were measured in pictures of the running original, to a twentieth of a unit, with its
//! Chinese and with its Latin font.

use crate::{Flags, Font, Letter, Place};
use std::ops::Range;
use unicode_linebreak::{BreakOpportunity, linebreaks};

/// Where the lines of a text begin or end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Across {
    /// They begin at the place of the text.
    #[default]
    Left,
    /// Their middle is there.
    Center,
    /// They end there.
    Right,
}

/// Where a line may end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Breaks {
    /// At spaces alone, as in the original. A word that is wider than the room reaches beyond it. The
    /// Chinese texts of the game have a space behind every letter for this reason. The space at the end of a
    /// line belongs to it: it needs room, and counts in the width.
    #[default]
    Spaces,
    /// As Unicode has it: Chinese between any two letters, but never before a comma. A word that is wider
    /// than the room is broken where the room ends. Spaces at the end of a line do not count.
    Unicode,
}

/// A letter in its place. Lengths are points of the font's picture, before the text is scaled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub letter: Letter,
    /// From the beginning of an unindented line to the left edge of its area.
    pub x: f32,
    /// Counted from 0, the first.
    pub line: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub letters: Vec<Placed>,
    /// The width of each line.
    pub lines: Vec<f32>,
}

impl Setting {
    pub fn width(&self) -> f32 {
        self.lines.iter().copied().fold(0.0, f32::max)
    }
}

/// The letters of a line, and how wide they are.
struct Line {
    letters: Range<usize>,
    width: f32,
}

/// Sets a text in lines, which also end where it has `^`. `room` is how wide a line may be, in the same points as the letters.
pub fn set(font: &Font, text: &str, across: Across, breaks: Breaks, room: Option<f32>) -> Setting {
    let room = room.unwrap_or(f32::INFINITY);
    let text = &*text.replace('^', "\n");
    // A letter that the font does not have is not left out in silence.
    let known = |c: char| font.letter(c).or_else(|| font.letter('?')).copied();
    let letters: Vec<(usize, char, Option<Letter>)> = text
        .char_indices()
        .map(|(place, c)| (place, c, if c == '\n' { None } else { known(c) }))
        .collect();
    let blank = |n: usize| letters[n].1.is_whitespace();
    let step = |n: usize| letters[n].2.map_or(0.0, |letter| letter.before + letter.step);

    let mut lines: Vec<Line> = vec![];
    let mut end = |range: Range<usize>| {
        let seen = match breaks {
            Breaks::Spaces => range.end,
            Breaks::Unicode => {
                range.clone().rev().find(|n| !blank(*n)).map_or(range.start, |n| n + 1)
            }
        };
        lines.push(Line { width: (range.start..seen).map(step).sum(), letters: range.start..seen });
    };
    // The line so far, and the part of it that can stay if what follows does not fit.
    let (mut first, mut fits, mut width) = (0, 0, 0.0);
    let mut next = 0;
    for (place, forced) in ends(text, breaks) {
        while next < letters.len() && letters[next].0 < place {
            let counts = breaks == Breaks::Spaces || !blank(next);
            if counts && width + step(next) > room {
                let stop = match breaks {
                    _ if fits > first => Some(fits),
                    Breaks::Unicode if next > first => Some(next),
                    _ => None,
                };
                if let Some(stop) = stop {
                    end(first..stop);
                    first = stop;
                    width = (first..next).map(step).sum();
                }
            }
            width += step(next);
            next += 1;
        }
        fits = next;
        if forced {
            end(first..next);
            (first, width) = (next, 0.0);
        }
    }
    end(first..letters.len());

    let mut out = Setting { letters: Vec::with_capacity(letters.len()), lines: vec![] };
    for (number, line) in (0..).zip(&lines) {
        let mut x = match across {
            Across::Left => 0.0,
            Across::Center => -line.width / 2.0,
            Across::Right => -line.width,
        };
        for (_, _, letter) in &letters[line.letters.clone()] {
            let Some(letter) = letter else { continue };
            x += letter.before;
            if letter.area != [0.0; 4] {
                out.letters.push(Placed { letter: *letter, x, line: number });
            }
            x += letter.step;
        }
        out.lines.push(line.width);
    }
    out
}

/// Places in a text behind which a line can end, and whether it has to.
fn ends(text: &str, breaks: Breaks) -> Vec<(usize, bool)> {
    match breaks {
        Breaks::Spaces => {
            let after = |(place, c): (usize, char)| match c {
                '\n' => Some((place + 1, true)),
                ' ' => Some((place + 1, false)),
                _ => None,
            };
            text.char_indices().filter_map(after).chain([(text.len(), false)]).collect()
        }
        // Unicode ends every text with an end that has to be. Only a new line is one here.
        Breaks::Unicode => linebreaks(text)
            .map(|(place, kind)| {
                (place, kind == BreakOpportunity::Mandatory && text[..place].ends_with('\n'))
            })
            .collect(),
    }
}

/// How high the letters of a font are meant to be on the screen, and from one line to the next.
const HEIGHT: f32 = 20.0;
const LINE: f32 = 18.0;
/// With `tf_double_space`, times the usual.
const DOUBLE: f32 = 1.2;
/// From the place of a text to its first letter, whatever its size, and as much is added to its width.
pub(crate) const MARGIN: f32 = 5.0;
/// With a rim, this much more for each part of the size, at the beginning and in the width.
const RIM_MARGIN: f32 = 5.0;
const RIM_WIDTH: f32 = 20.0;
/// The line that letters stand on lies above the lower edge of the text by a part of a line and one unit.
const BASE: f32 = 0.3;
const RAISED: f32 = 1.0;
/// `tf_vertical_align_center` moves a text down by this much for each line and once more by a half,
/// whatever its size. So only texts of the usual size are in the middle.
const MIDDLE: f32 = 10.8;
/// Below the upper edge of what scrolls, the first line hangs a little higher than its height says.
const HANGS: f32 = 0.6;
/// How wide a text gets without a room of its own, and what a line leaves free of any room.
const ROOM: f32 = 900.0;
const FREE: f32 = 5.0;

/// What a text needs to know about itself to be laid out.
#[derive(Clone, Copy, Debug)]
pub struct Label<'t> {
    pub text: &'t str,
    pub flags: Flags,
    pub at: Place,
    pub scale: Place,
    /// The room of what scrolls.
    pub size: Option<Place>,
    pub breaks: Breaks,
}

/// A text on the screen. Lengths are units of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    /// Each letter, and where the left upper corner of its area lies.
    pub letters: Vec<(Letter, Place)>,
    /// Units for a point of the font's picture, across and up.
    pub point: Place,
    /// Where the first letter of the line begins that reaches furthest to the left.
    pub begins: f32,
    /// Left, lower, right and upper edge of what the text takes. For what scrolls that may be more than its
    /// room.
    pub area: [f32; 4],
}

impl Label<'_> {
    pub fn lay(&self, font: &Font) -> Laid {
        let Self { text, flags, at, scale, .. } = *self;
        let point = scale.map(|scale| scale * HEIGHT / font.size * font.scale);
        let usual = LINE * scale[1] * font.spacing;
        let line = if flags.has(Flags::DOUBLE_SPACE) { usual * DOUBLE } else { usual };
        // From the lower edge of a line to where its letters stand.
        let base = BASE * usual + line - usual;
        let (margin, wider) = if flags.has(Flags::RIM) {
            (MARGIN + RIM_MARGIN * scale[0], MARGIN + RIM_WIDTH * scale[0])
        } else {
            (MARGIN, MARGIN)
        };
        let size = self.size.filter(|_| flags.scrolls() || flags.has(Flags::HANGS));
        let room = (size.map_or(ROOM, |size| size[0]) - FREE) / point[0];
        let room = (!flags.has(Flags::SINGLE_LINE)).then_some(room);
        // On a single line the original does not count spaces at the end.
        let text = if room.is_none() { text.trim_end_matches(' ') } else { text };
        let setting = set(font, text, Across::Left, self.breaks, room);

        // Where a line of this width begins, from the place of the text to its first letter.
        let begins = |width: f32| match () {
            () if flags.has(Flags::CENTER) => margin - (width + wider) / 2.0,
            () if flags.has(Flags::RIGHT) => margin - (width + wider),
            () => margin,
        };
        let count = setting.lines.len() as f32;
        // The last line stands at the bottom, and more of them grow upwards. What scrolls hangs from the top.
        let last = match size {
            Some(size) => at[1] + size[1] + HANGS - count * line + base,
            None if flags.has(Flags::MIDDLE) => at[1] + base + RAISED - MIDDLE * count - 0.5,
            None => at[1] + base + RAISED,
        };
        let place = |placed: &Placed| {
            let (width, lower) =
                (setting.lines[placed.line as usize] * point[0], placed.line as f32);
            let stands = last + (count - 1.0 - lower) * line;
            [at[0] + begins(width) + placed.x * point[0], stands + placed.letter.above * point[1]]
        };
        let widest = setting.width() * point[0];
        let left = at[0] + begins(widest) - margin;
        let lower = last - base;
        Laid {
            letters: setting.letters.iter().map(|placed| (placed.letter, place(placed))).collect(),
            point,
            begins: left + margin,
            area: [left, lower, left + widest + wider, lower + count * line],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter is ten points wide, `i` four, and a space five.
    fn font() -> Font {
        let wide = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghjklmnopqrstuvwxyz,.?|国口一，。大路上来了队商人他们说";
        let letter = |c: char, step: u32| {
            let code = c as u32;
            format!(
                "<character code=\"{code}\" u=\"1\" v=\"1\" w=\"9\" h=\"9\" postshift=\"{step}\" />"
            )
        };
        let letters: String = wide.chars().map(|c| letter(c, 10)).collect();
        let head = "<FontData width=\"64\" height=\"64\" font_size=\"20\">";
        let space = "<character code=\"32\" postshift=\"1\" />";
        Font::read(&[head, &letters, &letter('i', 4), space].concat()).unwrap()
    }

    fn lines(text: &str, room: f32) -> Vec<String> {
        broken(text, Breaks::Unicode, room)
    }

    /// The words of each line, found by how many letters it has.
    fn broken(text: &str, breaks: Breaks, room: f32) -> Vec<String> {
        let setting = set(&font(), text, Across::Left, breaks, Some(room));
        let mut seen = text.chars().filter(|c| !c.is_whitespace() && *c != '^');
        (0..setting.lines.len() as u32)
            .map(|line| {
                let count = setting.letters.iter().filter(|l| l.line == line).count();
                seen.by_ref().take(count).collect()
            })
            .collect()
    }

    /// Where the first letters of the first two lines begin.
    fn begins(across: Across) -> [f32; 2] {
        let letters = set(&font(), "ABC\nA", across, Breaks::Unicode, None).letters;
        [0, 1].map(|line| letters.iter().find(|letter| letter.line == line).unwrap().x)
    }

    #[test]
    fn letters_follow_each_other_by_their_steps() {
        let setting = set(&font(), "Ai B", Across::Left, Breaks::Unicode, None);
        let places: Vec<f32> = setting.letters.iter().map(|letter| letter.x).collect();
        assert_eq!((places, setting.lines), (vec![0.0, 10.0, 19.0], vec![29.0]));
    }

    #[test]
    fn lines_end_between_words_and_a_long_word_where_the_room_ends() {
        assert_eq!(lines("the lazy dog", 100.0), ["thelazy", "dog"]);
        // The space after a word does not count, and neither does it begin the next line.
        assert_eq!(lines("the lazy dog", 75.0), ["thelazy", "dog"]);
        assert_eq!(lines("the lazy dog", 74.0), ["the", "lazy", "dog"]);
        assert_eq!(lines("abcdefgh jk", 35.0), ["abc", "def", "gh", "jk"]);
        assert_eq!(lines("abcdefgh jk", 1.0).len(), 10);
        assert_eq!(lines("a\nb\n\nc\n", 1000.0), ["a", "b", "", "c", ""]);
        assert_eq!(lines("a^^b", 1000.0), ["a", "", "b"]);
        assert_eq!(lines("", 10.0), [""]);
    }

    #[test]
    fn chinese_breaks_between_letters_and_never_before_a_comma() {
        assert_eq!(lines("大路上来了一队商人", 40.0), ["大路上来", "了一队商", "人"]);
        assert_eq!(lines("大路上来，了一队", 40.0), ["大路上", "来，了一", "队"]);
        assert_eq!(lines("大路ab cd上来", 40.0), ["大路ab", "cd上来"]);
    }

    #[test]
    fn the_original_breaks_at_spaces_alone() {
        let broken = |text, room| broken(text, Breaks::Spaces, room);
        assert_eq!(broken("the lazy dog", 74.0), ["the", "lazy", "dog"]);
        // A word that is too wide goes on.
        assert_eq!(broken("a abcdefgh jk", 35.0), ["a", "abcdefgh", "jk"]);
        assert_eq!(broken("大路上来了 一队商人", 40.0), ["大路上来了", "一队商人"]);
        assert_eq!(broken("a\nb\n\nc\n", 1000.0), ["a", "b", "", "c", ""]);
        assert_eq!(broken("", 10.0), [""]);
    }

    #[test]
    fn a_text_stands_to_the_left_around_or_to_the_right_of_its_place() {
        assert_eq!(begins(Across::Left), [0.0, 0.0]);
        assert_eq!(begins(Across::Center), [-15.0, -5.0]);
        assert_eq!(begins(Across::Right), [-30.0, -10.0]);
    }

    #[test]
    fn a_letter_that_is_not_in_the_font_is_seen() {
        assert_eq!(set(&font(), "Aю", Across::Left, Breaks::Unicode, None).lines, [20.0]);
    }

    /// Texts of the measuring pages: where the first letter begins and what it stands on, from the place of
    /// the text, as they were read from pictures of the running original.
    #[test]
    #[ignore = "needs OPENWARBAND_GAME"]
    fn texts_lie_where_the_original_puts_them() {
        let game = std::path::PathBuf::from(std::env::var_os("OPENWARBAND_GAME").unwrap());
        let font = |file| Font::read(&std::fs::read_to_string(game.join(file)).unwrap()).unwrap();
        let chinese = font("Data/languages/cns/font_data.xml");
        let latin = font("Data/font_data.xml");
        let words = "Flags of text Hxg";
        let long = "The quick brown fox jumps over the lazy dog, and does it again";
        let area = Some([400.0, 200.0]);
        for (font, text, flags, scale, size, measured) in [
            (&chinese, words, 0, 1.0, None, [5.0, 6.4]),
            (&chinese, words, 0x8, 1.0, None, [-169.4, 6.4]),
            (&chinese, words, 0x10, 1.0, None, [-82.2, 6.4]),
            (&chinese, words, 0x800, 1.0, None, [5.0, 10.0]),
            (&chinese, "HxgjpM", 0, 3.0, None, [5.0, 17.2]),
            (&chinese, "HxgjpM", 0, 0.5, None, [5.0, 3.7]),
            (&latin, "HxgjpM", 0, 3.0, None, [5.0, 17.2]),
            (&latin, "HxgjpM", 0, 2.0, None, [5.0, 11.8]),
            // With a rim, at the left and in the middle.
            (&chinese, "Hxg", 0x1_0000, 1.0, None, [10.0, 6.3]),
            (&chinese, "Hxg", 0x1_0000, 2.0, None, [15.0, 11.8]),
            (&chinese, "Hxg", 0x1_0010, 1.0, None, [-18.1, 6.3]),
            (&chinese, "Hxg", 0x1_0010, 2.0, None, [-38.6, 11.8]),
            // Centred up and down, with one line and with two.
            (&chinese, "Hxg", 0x1000, 0.5, None, [5.0, -7.6]),
            (&chinese, "Hxg", 0x1000, 3.0, None, [5.0, 5.9]),
            (&chinese, "Hxg\nHxg", 0x1000, 1.0, None, [5.0, 2.2]),
            (&chinese, "Hxg\nHxg", 0x1000, 3.0, None, [5.0, 49.1]),
            // Two lines stand on the place, and what scrolls hangs from the top.
            (&chinese, "over;\nAfter", 0, 1.0, None, [5.0, 24.4]),
            (&chinese, long, 0x2000, 1.0, area, [4.7, 188.0]),
            (&chinese, long, 0x2000, 0.75, area, [4.8, 191.1]),
        ] {
            let (at, scale) = ([0.0; 2], [scale; 2]);
            let label =
                Label { text, flags: Flags(flags), at, scale, size, breaks: Breaks::Spaces };
            let Laid { letters, point, .. } = label.lay(font);
            let (letter, [x, y]) = letters[0];
            let found = [x - letter.before * point[0], y - letter.above * point[1]];
            let near = found.iter().zip(measured).all(|(a, b)| (a - b).abs() < 0.35);
            assert!(near, "{text:?} {flags:x} {scale:?}: {found:?} and not {measured:?}");
        }
    }
}
