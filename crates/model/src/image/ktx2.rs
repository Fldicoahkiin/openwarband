//! What a KTX2 file says about its sizes. Each number is compared with the others before anything is
//! unpacked: <https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html>.

use super::PixelsFormat;

pub const MAGIC: &[u8] = b"\xabKTX 20\xbb\r\n\x1a\n";

pub struct Header {
    /// A number of `VkFormat`, or 0 for Basis Universal.
    pub format: u32,
    pub size: [u32; 2],
    pub packed: u32,
    pub levels: Vec<Level>,
}

pub struct Level {
    pub start: usize,
    pub length: usize,
    /// Bytes once it is unpacked, or 0 if the file does not say.
    pub whole: u64,
}

/// Zstandard, among the ways that levels may be packed in.
pub const ZSTANDARD: u32 = 2;

impl Header {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let field = |at: usize| bytes.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes);
        let wide = |at: usize| bytes.get(at..at + 8)?.try_into().ok().map(u64::from_le_bytes);
        let short = || "the file ends too early".to_owned();
        let one = |at: usize| field(at).ok_or_else(short);
        let (size, depth) = ([one(20)?, one(24)?], one(28)?);
        let (layers, faces, count) = (one(32)?, one(36)?, one(40)?.max(1));
        if depth > 1 || layers > 1 || faces != 1 {
            return Err(format!(
                "{depth} slices, {layers} layers and {faces} faces, not one image"
            ));
        }
        let longest = size[0].max(size[1]).max(1);
        if count > longest.ilog2() + 1 {
            return Err(format!("{count} levels of {} x {} texels", size[0], size[1]));
        }
        let level = |n: usize| {
            let at = 80 + n * 24;
            Some(Level {
                start: usize::try_from(wide(at)?).ok()?,
                length: usize::try_from(wide(at + 8)?).ok()?,
                whole: wide(at + 16)?,
            })
        };
        let levels = (0..count as usize).map(level).collect::<Option<_>>().ok_or_else(short)?;
        Ok(Self { format: one(12)?, size, packed: one(44)?, levels })
    }

    pub fn size(&self, level: usize) -> [u32; 2] {
        self.size.map(|side| (side >> level).max(1))
    }

    /// Compares every level with what the size of the image makes of it.
    pub fn check(&self, bytes: &[u8]) -> Result<(), String> {
        for (n, level) in self.levels.iter().enumerate() {
            let [width, height] = self.size(n);
            // What Basis Universal unpacks to first has 16 bytes for a block, whatever its kind.
            let wanted = match PixelsFormat::vulkan(self.format) {
                Some(format) => format.bytes(width, height),
                None => PixelsFormat::Bc7.bytes(width, height),
            };
            if level.whole > wanted {
                let whole = level.whole;
                return Err(format!("level {n} has {whole} bytes, and {wanted} fit into its size"));
            }
            let data = level.start.checked_add(level.length).and_then(|end| {
                // Behind the header.
                bytes.get(level.start..end).filter(|_| level.start >= 80)
            });
            let data = data.ok_or_else(|| format!("level {n} is not in the file"))?;
            if self.packed == ZSTANDARD {
                let window = window(data).ok_or_else(|| format!("level {n} is no Zstandard"))?;
                // A decoder keeps that much of what it has unpacked. Encoders round up.
                if window > (wanted * 2).max(1 << 20) {
                    return Err(format!("level {n} looks back {window} bytes for {wanted}"));
                }
            }
        }
        Ok(())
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
