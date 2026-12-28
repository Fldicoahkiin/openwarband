//! A WebP file says how large it is in its envelope, and again in the image inside. They have to be
//! the same. Only still images in the arrangements of the specification are let through:
//! <https://developers.google.com/speed/webp/docs/riff_container>.

type Chunk<'a> = (&'a [u8; 4], &'a [u8]);

/// The part of the file that has been compared, which is all that a decoder may see.
pub fn checked(bytes: &[u8]) -> Result<&[u8], String> {
    let (head, inside) = bytes.split_at_checked(12).ok_or("the file ends too early")?;
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    // The letters `WEBP` count as well. What comes after the envelope belongs to nobody.
    let length = length.checked_sub(4).ok_or("the envelope is too short")?;
    let inside = inside.get(..length).ok_or("the envelope goes beyond the end of the file")?;
    let chunks = chunks(inside)?;
    if let Some(((b"VP8X", envelope), rest)) = chunks.split_first() {
        let [flags, _, _, _, w0, w1, w2, h0, h1, h2] = envelope else {
            return Err("the envelope does not say its size".into());
        };
        if flags & 2 != 0 {
            return Err(MOVES.into());
        }
        let outside = [[*w0, *w1, *w2, 0], [*h0, *h1, *h2, 0]].map(|n| u32::from_le_bytes(n) + 1);
        let mut parts = Vec::new();
        for (kind, data) in rest {
            match *kind {
                b"ICCP" | b"EXIF" | b"XMP " => {}
                b"ALPH" | b"VP8 " | b"VP8L" => parts.push((*kind, *data)),
                b"ANIM" | b"ANMF" => return Err(MOVES.into()),
                kind => return Err(unknown(kind)),
            }
        }
        let inside = image(&parts)?;
        if inside != outside {
            return Err(format!("an image of {inside:?} texels, in one that says {outside:?}"));
        }
    } else {
        image(&chunks)?;
    }
    Ok(&bytes[..12 + length])
}

const MOVES: &str = "a WebP file that moves cannot be a texture. Save one picture of it";

/// The size of exactly one image, with its transparency in front if that is apart.
fn image(chunks: &[Chunk]) -> Result<[u32; 2], String> {
    let found = match chunks {
        [(b"VP8 ", data)] | [(b"ALPH", _), (b"VP8 ", data)] => lossy(data),
        [(b"VP8L", data)] => lossless(data),
        [] => return Err("there is no image".into()),
        _ => {
            let kinds = chunks.iter().take(4).map(|(kind, _)| unknown(*kind)).collect::<Vec<_>>();
            return Err(format!("these parts do not make one image: {}", kinds.join(", ")));
        }
    };
    found.ok_or_else(|| "the image inside does not say its size".into())
}

/// 14 bits for each side, below two that ask to enlarge it.
fn lossy(data: &[u8]) -> Option<[u32; 2]> {
    let [_, _, _, 0x9d, 0x01, 0x2a, a, b, c, d, ..] = data else { return None };
    Some([[*a, *b], [*c, *d]].map(|side| u32::from(u16::from_le_bytes(side) & 0x3fff)))
}

fn lossless(data: &[u8]) -> Option<[u32; 2]> {
    let [0x2f, a, b, c, d, ..] = data else { return None };
    let sides = u32::from_le_bytes([*a, *b, *c, *d]);
    Some([sides & 0x3fff, (sides >> 14) & 0x3fff].map(|side| side + 1))
}

fn unknown(kind: &[u8]) -> String {
    format!("the part `{}` in this place", kind.escape_ascii())
}

/// Four letters, a length, and that many bytes, to an even place.
fn chunks(mut data: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let short = || "the file ends in the head of a part".to_owned();
        let (kind, rest) = data.split_first_chunk::<4>().ok_or_else(short)?;
        let (length, rest) = rest.split_first_chunk::<4>().ok_or_else(short)?;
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

/// A still image has at most six kinds of parts, and each once.
const MOST: usize = 16;
