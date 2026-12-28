//! What a KTX2 file says about its sizes. Each number is compared with the others before anything is
//! unpacked: <https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html>.

use super::PixelsFormat;

pub const MAGIC: &[u8] = b"\xabKTX 20\xbb\r\n\x1a\n";

/// The kinds that are read. Any other combination in a file is refused by name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Content {
    /// Texels or blocks that a graphics card reads as they are.
    Plain(PixelsFormat),
    /// The two kinds of Basis Universal for ordinary colours.
    Etc1s,
    Uastc,
}

pub struct Header {
    pub content: Content,
    pub size: [u32; 2],
    /// Levels are packed with Zstandard.
    pub packed: bool,
    pub levels: Vec<Level>,
    /// What else the header points at: where it is and how long.
    others: [(&'static str, u64, u64); 3],
}

pub struct Level {
    pub start: usize,
    pub length: usize,
    /// Bytes once it is unpacked.
    whole: u64,
}

impl Header {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let field = |at: usize| bytes.get(at..)?.first_chunk().map(|b| u32::from_le_bytes(*b));
        let wide = |at: usize| bytes.get(at..)?.first_chunk().map(|b| u64::from_le_bytes(*b));
        let one = |at: usize| field(at).ok_or_else(|| "the file ends too early".to_owned());
        let (size, depth) = ([one(20)?, one(24)?], one(28)?);
        let (layers, faces, count) = (one(32)?, one(36)?, one(40)?.max(1));
        if depth != 0 || layers > 1 || faces != 1 {
            return Err(format!("depth {depth}, {layers} layers and {faces} faces, not one image"));
        }
        let longest = size[0].max(size[1]).max(1);
        if count > longest.ilog2() + 1 {
            return Err(format!("{count} levels of {} x {} texels", size[0], size[1]));
        }
        let (number, packed) = (one(12)?, one(44)?);
        // Basis Universal has no number of its own, and says in the description what it is.
        let model = match number {
            0 => (one(48)? as usize).checked_add(12).and_then(field).map(|word| word & 0xff),
            _ => None,
        };
        let content = match (number, model, packed) {
            (0, Some(163), 1) => Content::Etc1s,
            (0, Some(166), 0 | 2) => Content::Uastc,
            (0, model, packed) => {
                let model = model.map_or("none".into(), |model| model.to_string());
                return Err(format!(
                    "colour model {model} with compression {packed}; of those without a Vulkan \
                     format, only ETC1S and UASTC are read"
                ));
            }
            (number, _, 0 | 2) => match PixelsFormat::vulkan(number) {
                Some(format) => Content::Plain(format),
                None => return Err(format!("the Vulkan format {number}, which is not read")),
            },
            (number, _, packed) => {
                return Err(format!("the Vulkan format {number} with compression {packed}"));
            }
        };
        let level = |n: usize| {
            let at = 80 + n * 24;
            Some(Level {
                start: usize::try_from(wide(at)?).ok()?,
                length: usize::try_from(wide(at + 8)?).ok()?,
                whole: wide(at + 16)?,
            })
        };
        let levels = (0..count as usize).map(level).collect::<Option<_>>();
        let levels = levels.ok_or("the list of levels ends too early")?;
        let tables = |at: usize| wide(at).ok_or("the file ends too early");
        let others = [
            ("the description", one(48)?.into(), one(52)?.into()),
            ("the list of remarks", one(56)?.into(), one(60)?.into()),
            ("the common tables", tables(64)?, tables(72)?),
        ];
        Ok(Self { content, size, packed: packed == 2, levels, others })
    }

    pub fn size(&self, level: usize) -> [u32; 2] {
        self.size.map(|side| (side >> level).max(1))
    }

    /// Compares every level with what the size of the image makes of it. Gives the part of the file
    /// that the header describes, which is all that a decoder may see.
    pub fn checked<'a>(&self, bytes: &'a [u8]) -> Result<&'a [u8], String> {
        let mut end = 0;
        for (what, start, length) in self.others {
            let last = start.checked_add(length).filter(|last| *last <= bytes.len() as u64);
            let last = last.ok_or_else(|| format!("{what} goes beyond the end of the file"))?;
            end = end.max(last as usize);
        }
        for (n, level) in self.levels.iter().enumerate() {
            let [width, height] = self.size(n);
            let wanted = match self.content {
                Content::Plain(format) => format.bytes(width, height),
                // 16 bytes for each block, as in BC7.
                Content::Uastc => PixelsFormat::Bc7.bytes(width, height),
                // Its levels are packed together, and none of them has a length of its own.
                Content::Etc1s => 0,
            };
            if level.whole != wanted {
                let whole = level.whole;
                return Err(format!("level {n} says {whole} bytes, and its size makes {wanted}"));
            }
            let last = level.start.saturating_add(level.length);
            // Behind the header.
            let data = bytes.get(level.start..last).filter(|_| level.start >= 80);
            let data = data.ok_or_else(|| format!("level {n} is not in the file"))?;
            end = end.max(last);
            if self.packed {
                let window = window(data).ok_or_else(|| format!("level {n} is no Zstandard"))?;
                // A decoder keeps that much of what it has unpacked. Encoders round up.
                if window > (wanted * 2).max(1 << 20) {
                    return Err(format!("level {n} looks back {window} bytes for {wanted}"));
                }
            } else if self.content != Content::Etc1s && data.len() as u64 != wanted {
                return Err(format!("level {n} has {} bytes instead of {wanted}", data.len()));
            }
        }
        Ok(&bytes[..end])
    }
}

/// How far a Zstandard frame may look back: RFC 8878, 3.1.1.1.
fn window(data: &[u8]) -> Option<u64> {
    let (magic, rest) = data.split_first_chunk::<4>()?;
    let (kind, rest) = rest.split_first()?;
    if *magic != [0x28, 0xb5, 0x2f, 0xfd] {
        return None;
    }
    if kind & 0x20 == 0 {
        let field = u64::from(*rest.first()?);
        let base = 1u64 << (10 + (field >> 3));
        return Some(base + base / 8 * (field & 7));
    }
    // Without a window, it is the whole content.
    let rest = rest.get([0, 1, 2, 4][usize::from(kind & 3)]..)?;
    let length = [1, 2, 4, 8][usize::from(kind >> 6)];
    let mut whole = [0; 8];
    whole[..length].copy_from_slice(rest.get(..length)?);
    Some(u64::from_le_bytes(whole) + if length == 2 { 256 } else { 0 })
}
