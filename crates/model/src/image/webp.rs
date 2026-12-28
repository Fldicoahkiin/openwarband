//! A WebP file says how large it is in its envelope, and again in every image inside. They have to
//! be the same. Only the arrangements of the specification are let through:
//! <https://developers.google.com/speed/webp/docs/riff_container>.

type Chunk<'a> = (&'a [u8; 4], &'a [u8]);

/// `size` is what the decoder takes the file for.
pub fn check(bytes: &[u8], size: [u32; 2]) -> Result<(), String> {
    let (head, inside) = bytes.split_at_checked(12).ok_or("the file ends too early")?;
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    // What comes after the envelope belongs to nobody.
    let inside = &inside[..length.saturating_sub(4).min(inside.len())];
    let chunks = chunks(inside)?;
    let Some(((b"VP8X", envelope), rest)) = chunks.split_first() else {
        return image(&chunks, size);
    };
    let moves = envelope.first().is_some_and(|flags| flags & 2 != 0);
    let mut images = Vec::new();
    for (kind, data) in rest {
        match (*kind, moves) {
            (b"ICCP" | b"EXIF" | b"XMP ", _) | (b"ANIM", true) => {}
            (b"ALPH" | b"VP8 " | b"VP8L", false) => images.push((*kind, *data)),
            (b"ANMF", true) => picture(data, size)?,
            (kind, _) => return Err(unknown(kind)),
        }
    }
    if moves { Ok(()) } else { image(&images, size) }
}

/// One picture of an animation: its place and size, then the image.
fn picture(data: &[u8], size: [u32; 2]) -> Result<(), String> {
    let (head, inside) =
        data.split_at_checked(16).ok_or("a picture of an animation ends too early")?;
    let three = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], 0]);
    let (place, part) = ([three(0) * 2, three(3) * 2], [three(6) + 1, three(9) + 1]);
    if (0..2).any(|n| place[n] + part[n] > size[n]) {
        return Err(format!("a picture of {part:?} texels at {place:?}, in one of {size:?}"));
    }
    image(&chunks(inside)?, part)
}

/// Exactly one image, with its transparency in front if that is apart.
fn image(chunks: &[Chunk], size: [u32; 2]) -> Result<(), String> {
    let found = match chunks {
        [(b"VP8 ", data)] | [(b"ALPH", _), (b"VP8 ", data)] => lossy(data),
        [(b"VP8L", data)] => lossless(data),
        [] => return Err("there is no image".into()),
        _ => {
            let kinds = chunks.iter().take(4).map(|(kind, _)| unknown(*kind)).collect::<Vec<_>>();
            return Err(format!("these parts do not make one image: {}", kinds.join(", ")));
        }
    };
    match found {
        Some(found) if found == size => Ok(()),
        Some(found) => Err(format!("an image of {found:?} texels, in one that says {size:?}")),
        None => Err("an image inside does not say its size".into()),
    }
}

/// 14 bits for each side, below two that ask to enlarge it.
fn lossy(data: &[u8]) -> Option<[u32; 2]> {
    let [_, _, _, 0x9d, 0x01, 0x2a, a, b, c, d, ..] = data else { return None };
    Some([[*a, *b], [*c, *d]].map(|side| u32::from(u16::from_le_bytes(side) & 0x3fff)))
}

fn lossless(data: &[u8]) -> Option<[u32; 2]> {
    let [0x2f, a, b, c, d, ..] = data else { return None };
    let sides = u32::from_le_bytes([*a, *b, *c, *d]);
    Some([sides & 0x3fff, sides >> 14 & 0x3fff].map(|side| side + 1))
}

fn unknown(kind: &[u8]) -> String {
    format!("the part `{}` in this place", kind.escape_ascii())
}

/// Four letters, a length, and that many bytes, to an even place.
fn chunks(mut data: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let mut out = Vec::new();
    while let Some((kind, rest)) = data.split_first_chunk::<4>() {
        let (length, rest) = rest.split_first_chunk::<4>().ok_or("the file ends too early")?;
        let length = u32::from_le_bytes(*length) as usize;
        let (content, after) = rest
            .split_at_checked(length)
            .ok_or_else(|| format!("{} goes beyond the end of the file", unknown(kind)))?;
        if out.len() >= MOST {
            return Err(format!("more than {MOST} parts"));
        }
        out.push((kind, content));
        data = after.get(length % 2..).unwrap_or_default();
    }
    Ok(out)
}

/// Pictures of a long animation, and more. A file of eight bytes for each would otherwise make a
/// list that is larger than the file.
const MOST: usize = 100_000;
