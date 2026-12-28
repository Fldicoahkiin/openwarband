//! Counts what the codebooks of a Vorbis stream unpack to, before the decoder builds them.
//!
//! A codebook takes some 20 bytes in the file if it says the same of all of its entries, and up to
//! 16 MB in memory, and there may be 256. The layout is that of section 3.2.1 of the
//! [Vorbis I specification](https://xiph.org/vorbis/doc/Vorbis_I_spec.html).

use super::Budget;
use crate::Result;

/// The first header, then the kind of the last one and its name.
const BEFORE: usize = 30 + 7;
/// Codebooks beyond this are refused by the decoder.
const MOST_ENTRIES: u32 = 128 * 1024;
const MOST_DIMENSIONS: u32 = 32;
/// Bytes for an entry: its length, its code, its number, and its share of the tree.
const ENTRY: u64 = 64;

/// Bits of a packet, the lowest of each byte first.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// Up to 32 bits, or nothing at the end.
    fn take(&mut self, count: u32) -> Option<u32> {
        let mut out = 0u64;
        for n in 0..count as usize {
            let at = self.at + n;
            let bit = self.bytes.get(at / 8)? >> (at % 8) & 1;
            out |= u64::from(bit) << n;
        }
        self.at += count as usize;
        Some(out as u32)
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        self.at = self.at.checked_add(usize::try_from(count).ok()?)?;
        (self.at <= self.bytes.len() * 8).then_some(())
    }
}

/// The largest number that is at most `entries` when taken to the power of `dimensions`.
fn root(entries: u32, dimensions: u32) -> u32 {
    let fits = |n: u32| n.checked_pow(dimensions).is_some_and(|power| power <= entries);
    let mut root = f64::from(entries).powf(1.0 / f64::from(dimensions)) as u32;
    while fits(root + 1) {
        root += 1;
    }
    while root > 0 && !fits(root) {
        root -= 1;
    }
    root
}

/// Goes past one codebook. The answer is how much memory it takes, or nothing if the decoder will
/// refuse it.
fn codebook(bits: &mut Bits) -> Option<u64> {
    if bits.take(24)? != 0x56_4342 {
        return None;
    }
    let (dimensions, entries) = (bits.take(16)?, bits.take(24)?);
    if !(1..=MOST_DIMENSIONS).contains(&dimensions) || entries > MOST_ENTRIES {
        return None;
    }
    if bits.take(1)? == 1 {
        // How many entries have each length.
        bits.take(5)?;
        let mut done = 0;
        while done < entries {
            done += bits.take(32 - (entries - done).leading_zeros())?;
        }
        if done > entries {
            return None;
        }
    } else if bits.take(1)? == 1 {
        for _ in 0..entries {
            if bits.take(1)? == 1 {
                bits.take(5)?;
            }
        }
    } else {
        bits.skip(u64::from(entries) * 5)?;
    }
    let mut bytes = u64::from(entries) * ENTRY;
    let kind = bits.take(4)?;
    if kind > 0 {
        bits.skip(64)?;
        let wide = bits.take(4)? + 1;
        bits.skip(1)?;
        let values = match kind {
            1 => root(entries, dimensions),
            2 => entries * dimensions,
            _ => return None,
        };
        bits.skip(u64::from(values) * u64::from(wide))?;
        bytes += u64::from(entries * dimensions) * 4;
    }
    Some(bytes)
}

/// `headers` are the first and the last header of the stream, as the reader keeps them.
pub fn check(headers: &[u8], budget: &mut Budget) -> Result<()> {
    let mut bits = Bits { bytes: headers.get(BEFORE..).unwrap_or_default(), at: 0 };
    let count = bits.take(8).map_or(0, |count| count + 1);
    for _ in 0..count {
        // The decoder stops at the same place, and says why.
        let Some(bytes) = codebook(&mut bits) else { break };
        budget.spend(bytes, "its codebooks")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn roots_are_exact() {
        for (entries, dimensions, expected) in [
            (125, 3, 5),
            (124, 3, 4),
            (6561, 8, 3),
            (6560, 8, 2),
            (81, 4, 3),
            (0, 2, 0),
            (1, 32, 1),
            (131_072, 1, 131_072),
        ] {
            assert_eq!(root(entries, dimensions), expected, "{entries} {dimensions}");
        }
    }

    /// Writes numbers as [`Bits`] reads them.
    fn pack(numbers: &[(u32, u32)]) -> Vec<u8> {
        let bits =
            numbers.iter().flat_map(|&(value, count)| (0..count).map(move |n| value >> n & 1));
        let bits: Vec<u32> = bits.collect();
        bits.chunks(8).map(|b| b.iter().enumerate().map(|(n, b)| (b << n) as u8).sum()).collect()
    }

    #[test]
    fn codebooks_that_unpack_to_gigabytes_are_refused() {
        // 131,072 entries of 32 numbers, all of the same length and the same value.
        let one = [
            (0x56_4342, 24),
            (32, 16),
            (MOST_ENTRIES, 24),
            (1, 1),
            (16, 5),
            (MOST_ENTRIES, 18),
            (1, 4),
            (0, 32),
            (0, 32),
            (0, 4),
            (0, 1),
            (0, 1),
        ];
        let mut numbers = vec![(255, 8)];
        (0..256).for_each(|_| numbers.extend(one));
        let mut headers = vec![0; BEFORE];
        headers.extend(pack(&numbers));
        assert!(headers.len() < 8000);
        let mut budget = Budget { name: "bomb.ogg", left: 100 << 20 };
        let error = check(&headers, &mut budget).unwrap_err();
        assert!(matches!(error, Error::TooLarge { .. }), "{error}");
        // Four of them fit.
        assert_eq!(budget.left, (100 << 20) - 4 * (131_072 * (64 + 32 * 4)));
    }
}
