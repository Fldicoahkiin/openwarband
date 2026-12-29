//! Letters of five by seven dots, for numbers and names on pictures.

/// Letters are the same in capitals and small ones. What is missing is a gap.
const LETTERS: [(char, [&str; 7]); 45] = [
    ('0', [" ### ", "#   #", "#  ##", "# # #", "##  #", "#   #", " ### "]),
    ('1', ["  #  ", " ##  ", "  #  ", "  #  ", "  #  ", "  #  ", " ### "]),
    ('2', [" ### ", "#   #", "    #", "   # ", "  #  ", " #   ", "#####"]),
    ('3', ["#####", "   # ", "  #  ", "   # ", "    #", "#   #", " ### "]),
    ('4', ["   # ", "  ## ", " # # ", "#  # ", "#####", "   # ", "   # "]),
    ('5', ["#####", "#    ", "#### ", "    #", "    #", "#   #", " ### "]),
    ('6', ["  ## ", " #   ", "#    ", "#### ", "#   #", "#   #", " ### "]),
    ('7', ["#####", "    #", "   # ", "  #  ", " #   ", " #   ", " #   "]),
    ('8', [" ### ", "#   #", "#   #", " ### ", "#   #", "#   #", " ### "]),
    ('9', [" ### ", "#   #", "#   #", " ####", "    #", "   # ", " ##  "]),
    ('a', [" ### ", "#   #", "#   #", "#####", "#   #", "#   #", "#   #"]),
    ('b', ["#### ", "#   #", "#   #", "#### ", "#   #", "#   #", "#### "]),
    ('c', [" ### ", "#   #", "#    ", "#    ", "#    ", "#   #", " ### "]),
    ('d', ["#### ", "#   #", "#   #", "#   #", "#   #", "#   #", "#### "]),
    ('e', ["#####", "#    ", "#    ", "#### ", "#    ", "#    ", "#####"]),
    ('f', ["#####", "#    ", "#    ", "#### ", "#    ", "#    ", "#    "]),
    ('g', [" ### ", "#   #", "#    ", "# ###", "#   #", "#   #", " ### "]),
    ('h', ["#   #", "#   #", "#   #", "#####", "#   #", "#   #", "#   #"]),
    ('i', [" ### ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", " ### "]),
    ('j', ["  ###", "   # ", "   # ", "   # ", "   # ", "#  # ", " ##  "]),
    ('k', ["#   #", "#  # ", "# #  ", "##   ", "# #  ", "#  # ", "#   #"]),
    ('l', ["#    ", "#    ", "#    ", "#    ", "#    ", "#    ", "#####"]),
    ('m', ["#   #", "## ##", "# # #", "# # #", "#   #", "#   #", "#   #"]),
    ('n', ["#   #", "##  #", "# # #", "#  ##", "#   #", "#   #", "#   #"]),
    ('o', [" ### ", "#   #", "#   #", "#   #", "#   #", "#   #", " ### "]),
    ('p', ["#### ", "#   #", "#   #", "#### ", "#    ", "#    ", "#    "]),
    ('q', [" ### ", "#   #", "#   #", "#   #", "# # #", "#  # ", " ## #"]),
    ('r', ["#### ", "#   #", "#   #", "#### ", "# #  ", "#  # ", "#   #"]),
    ('s', [" ####", "#    ", "#    ", " ### ", "    #", "    #", "#### "]),
    ('t', ["#####", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  "]),
    ('u', ["#   #", "#   #", "#   #", "#   #", "#   #", "#   #", " ### "]),
    ('v', ["#   #", "#   #", "#   #", "#   #", "#   #", " # # ", "  #  "]),
    ('w', ["#   #", "#   #", "#   #", "# # #", "# # #", "## ##", "#   #"]),
    ('x', ["#   #", "#   #", " # # ", "  #  ", " # # ", "#   #", "#   #"]),
    ('y', ["#   #", "#   #", " # # ", "  #  ", "  #  ", "  #  ", "  #  "]),
    ('z', ["#####", "    #", "   # ", "  #  ", " #   ", "#    ", "#####"]),
    ('#', [" # # ", " # # ", "#####", " # # ", "#####", " # # ", " # # "]),
    ('_', ["     ", "     ", "     ", "     ", "     ", "     ", "#####"]),
    ('-', ["     ", "     ", "     ", "#####", "     ", "     ", "     "]),
    ('+', ["     ", "  #  ", "  #  ", "#####", "  #  ", "  #  ", "     "]),
    ('.', ["     ", "     ", "     ", "     ", "     ", " ##  ", " ##  "]),
    (',', ["     ", "     ", "     ", "     ", " ##  ", "  #  ", " #   "]),
    (':', ["     ", " ##  ", " ##  ", "     ", " ##  ", " ##  ", "     "]),
    ('/', ["    #", "    #", "   # ", "  #  ", " #   ", "#    ", "#    "]),
    ('>', ["#    ", " #   ", "  #  ", "   # ", "  #  ", " #   ", "#    "]),
];

/// Dots from one letter to the next, and from a line to the next.
pub const STEP: [i32; 2] = [6, 9];

/// The dots of a text, from its upper left corner to the right and down.
pub fn dots(text: &str) -> impl Iterator<Item = [i32; 2]> {
    text.chars().enumerate().flat_map(|(at, letter)| {
        let letter = letter.to_ascii_lowercase();
        let rows = LETTERS.iter().find(|(known, _)| *known == letter).map(|(_, rows)| rows);
        let rows = rows.into_iter().flat_map(|rows| rows.iter().enumerate());
        rows.flat_map(move |(y, row)| {
            let filled = row.bytes().enumerate().filter(|(_, dot)| *dot == b'#');
            filled.map(move |(x, _)| [at as i32 * STEP[0] + x as i32, y as i32])
        })
    })
}

/// Dots that a text is wide, with the field behind it.
pub fn width(text: &str) -> i32 {
    text.chars().count() as i32 * STEP[0] + 1
}

/// Writes on a picture of four bytes a pixel, with a dark field behind it. `middle` is where the middle of
/// the text goes. `scale` is how many pixels a dot is wide.
pub fn write(
    pixels: &mut [u8],
    [width, height]: [u32; 2],
    middle: [i32; 2],
    text: &str,
    scale: i32,
) {
    let count = text.chars().count() as i32;
    let size = [count * STEP[0] - 1, 7].map(|v| v * scale);
    let corner = [middle[0] - size[0] / 2, middle[1] - size[1] / 2];
    let mut put = |[x, y]: [i32; 2], color: [u8; 3]| {
        if (0..width as i32).contains(&x) && (0..height as i32).contains(&y) {
            let at = (y as usize * width as usize + x as usize) * 4;
            pixels[at..at + 3].copy_from_slice(&color);
        }
    };
    for y in -scale..size[1] + scale {
        for x in -scale..size[0] + scale {
            put([corner[0] + x, corner[1] + y], [20, 20, 20]);
        }
    }
    for [x, y] in dots(text) {
        for dy in 0..scale {
            for dx in 0..scale {
                put([corner[0] + x * scale + dx, corner[1] + y * scale + dy], [255; 3]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_on_the_picture_and_nothing_beside_it() {
        let size = [40, 20];
        let mut pixels = vec![100u8; 40 * 20 * 4];
        write(&mut pixels, size, [20, 10], "#12", 1);
        let at = |x: usize, y: usize| pixels[(y * 40 + x) * 4];
        // The foot of the 1, the gap before it and a corner of the picture.
        assert_eq!((at(20, 13), at(16, 13), at(0, 0)), (255, 20, 100));
        // One that reaches beyond the edge is cut off.
        write(&mut pixels, size, [0, 0], "#1234567", 2);
        write(&mut pixels, size, [-500, 9000], "far", 2);
    }

    #[test]
    fn every_letter_is_five_wide_and_there_once() {
        for (i, (letter, rows)) in LETTERS.iter().enumerate() {
            assert!(rows.iter().all(|row| row.len() == 5), "{letter}");
            assert!(LETTERS[..i].iter().all(|(other, others)| other != letter && others != rows));
        }
        assert_eq!(dots("A?a").count(), 2 * dots("a").count());
    }
}
