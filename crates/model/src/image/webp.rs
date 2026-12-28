//! A WebP file says how large it is in its envelope, and again in every image inside. They have to
//! be the same: <https://developers.google.com/speed/webp/docs/riff_container>.

/// `size` is what the decoder takes the file for.
pub fn check(bytes: &[u8], size: [u32; 2]) -> Result<(), String> {
    let inside = bytes.get(12..).ok_or("the file ends too early")?;
    chunks(inside, |kind, data| {
        if kind != b"ANMF" {
            return image(kind, data, size);
        }
        let three = |at: usize| {
            let field = data.get(at..at + 3).ok_or("a picture of an animation ends too early")?;
            Ok::<_, String>(u32::from_le_bytes([field[0], field[1], field[2], 0]))
        };
        let (place, part) = ([three(0)? * 2, three(3)? * 2], [three(6)? + 1, three(9)? + 1]);
        if (0..2).any(|n| place[n] + part[n] > size[n]) {
            return Err(format!("a picture of {part:?} texels at {place:?}, in one of {size:?}"));
        }
        chunks(&data[16.min(data.len())..], |kind, data| image(kind, data, part))
    })
}

fn image(kind: &[u8; 4], data: &[u8], size: [u32; 2]) -> Result<(), String> {
    let found = match (kind, data) {
        // A frame with everything in it, 14 bits for each side, and two that ask to enlarge it.
        (b"VP8 ", [_, _, _, 0x9d, 0x01, 0x2a, a, b, c, d, ..]) => {
            [[*a, *b], [*c, *d]].map(|side| u32::from(u16::from_le_bytes(side) & 0x3fff))
        }
        (b"VP8L", [0x2f, a, b, c, d, ..]) => {
            let sides = u32::from_le_bytes([*a, *b, *c, *d]);
            [sides & 0x3fff, sides >> 14 & 0x3fff].map(|side| side + 1)
        }
        (b"VP8 " | b"VP8L", _) => return Err("an image inside does not say its size".into()),
        _ => return Ok(()),
    };
    if found == size {
        return Ok(());
    }
    Err(format!("an image of {found:?} texels, in one that says {size:?}"))
}

/// Four letters, a length, and that many bytes, to an even place.
fn chunks(
    mut data: &[u8],
    mut each: impl FnMut(&[u8; 4], &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    while let Some((kind, rest)) = data.split_first_chunk::<4>() {
        let (length, rest) = rest.split_first_chunk::<4>().ok_or("the file ends too early")?;
        let length = u32::from_le_bytes(*length) as usize;
        // Decoders read what there is of the last one.
        let (content, after) = rest.split_at(length.min(rest.len()));
        each(kind, content)?;
        data = after.get(length % 2..).unwrap_or_default();
    }
    Ok(())
}
