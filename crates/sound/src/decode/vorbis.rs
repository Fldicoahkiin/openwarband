//! Counts what the codebooks of a Vorbis stream unpack to, before the decoder builds them.
//!
//! A codebook takes some 20 bytes in the file if it says the same of all of its entries. In memory it
//! has numbers for each entry, up to 16 MB of them, and tables in which a code is looked up eight bits
//! at a time. A code of more than eight bits leads from table to table, so two entries with codes of
//! 17 bits can have one to themselves: 131,072 of them take 134 MB. And there may be 256 codebooks.
//!
//! The layout is that of section 3.2.1 of the
//! [Vorbis I specification](https://xiph.org/vorbis/doc/Vorbis_I_spec.html). Whatever is not as it says
//! there is refused here. To leave that to the decoder would mean to trust that it stops at the same
//! place, and what it reads after that nobody would have counted.

use super::Budget;
use crate::{Error, Result};

/// Where the last header begins, behind the first.
const LAST: usize = 30;
/// No codebook of a real file has more than this, and the decoder takes no more either.
const MOST_ENTRIES: u32 = 128 * 1024;
const MOST_DIMENSIONS: u32 = 32;
/// Lists grow by doubling, and while one moves there are the old and the new one.
const GROWTH: u64 = 3;
/// Bytes for an entry: its length, its code, its number, and its place in a table that is being made.
const ENTRY: u64 = (1 + 4 + 4 + 8) * GROWTH;
/// Bits that a table takes at a time. The decoder takes fewer only if all codes are shorter.
const WIDE: usize = 8;
/// Bytes for a table: eight for each of its places, and what it is made from.
const TABLE: u64 = (8 << WIDE) * GROWTH + 512;

/// Moments in the longest packet, by the first header. Nothing if this is no such header.
fn longest(headers: &[u8]) -> Option<u64> {
    let sizes = *headers.strip_prefix(b"\x01vorbis")?.get(21)?;
    // Powers of two for the short packets and for the long ones.
    let (short, long) = (sizes & 15, sizes >> 4);
    (6 <= short && short <= long && long <= 13).then_some(1 << long)
}

/// The most tables that codes of these lengths can need. `lengths` has how many there are of each.
fn tables(lengths: &[u32; 33]) -> u64 {
    let mut tables = 1;
    for start in (WIDE..32).step_by(WIDE) {
        // There is one for each different beginning of so many bits.
        let codes: u64 = lengths[start + 1..].iter().map(|count| u64::from(*count)).sum();
        tables += codes.min(1 << start);
    }
    tables
}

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

/// The largest number that is at most `entries` when taken to the power of `dimensions`. Decoders work
/// it out with a root, which may come out as one less. What they read then is not what the file means.
fn root(entries: u32, dimensions: u32) -> Option<u32> {
    let fits = |n: u32| n.checked_pow(dimensions).is_some_and(|power| power <= entries);
    let mut root = f64::from(entries).powf(1.0 / f64::from(dimensions)) as u32;
    while fits(root + 1) {
        root += 1;
    }
    while root > 0 && !fits(root) {
        root -= 1;
    }
    let theirs = (entries as f32).powf(1.0 / dimensions as f32).floor() as u32;
    (root == theirs).then_some(root)
}

/// Goes past one codebook. The answer is how much memory it takes, or nothing if it is not as it has
/// to be.
fn codebook(bits: &mut Bits) -> Option<u64> {
    if bits.take(24)? != 0x56_4342 {
        return None;
    }
    let (dimensions, entries) = (bits.take(16)?, bits.take(24)?);
    if !(1..=MOST_DIMENSIONS).contains(&dimensions) || entries > MOST_ENTRIES {
        return None;
    }
    // How many codes there are of each length from 1 to 32.
    let mut lengths = [0u32; 33];
    if bits.take(1)? == 1 {
        // The file has these numbers, from a first length on.
        let mut length = bits.take(5)? as usize + 1;
        let mut done = 0;
        while done < entries {
            let count = bits.take(32 - (entries - done).leading_zeros())?;
            done += count;
            if done > entries {
                return None;
            }
            // Codes of more than 32 bits do not exist, not even none of them.
            *lengths.get_mut(length)? += count;
            length += 1;
        }
    } else {
        let sparse = bits.take(1)? == 1;
        for _ in 0..entries {
            if !sparse || bits.take(1)? == 1 {
                lengths[bits.take(5)? as usize + 1] += 1;
            }
        }
    }
    let mut bytes = u64::from(entries) * ENTRY + tables(&lengths) * TABLE;
    let kind = bits.take(4)?;
    if kind > 0 {
        bits.skip(64)?;
        let wide = bits.take(4)? + 1;
        bits.skip(1)?;
        let values = match kind {
            1 => root(entries, dimensions)?,
            2 => entries * dimensions,
            _ => return None,
        };
        bits.skip(u64::from(values) * u64::from(wide))?;
        // The numbers as they are in the file, and the vectors that are made of them.
        bytes += u64::from(values) * 2 * GROWTH + u64::from(entries * dimensions) * 4;
    }
    Some(bytes)
}

/// Pays for the codebooks. `headers` are the first and the last header of the stream, one after the
/// other. The answer is how many moments the longest packet has.
pub fn check(headers: &[u8], budget: &mut Budget) -> Result<u64> {
    let damaged = |what: &str| Error::Damaged { name: budget.name.into(), what: what.into() };
    let longest = longest(headers).ok_or_else(|| damaged("its first header is none of Vorbis"));
    let longest = longest?;
    let last = headers.get(LAST..).and_then(|last| last.strip_prefix(b"\x05vorbis"));
    let mut bits = Bits { bytes: last.ok_or_else(|| damaged("it has no codebooks"))?, at: 0 };
    let wrong = "its codebooks are not as they have to be";
    let count = bits.take(8).ok_or_else(|| damaged(wrong))? + 1;
    for _ in 0..count {
        let Some(bytes) = codebook(&mut bits) else {
            return Err(Error::Damaged { name: budget.name.into(), what: wrong.into() });
        };
        budget.spend(bytes, "its codebooks")?;
    }
    Ok(longest)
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
            let root = root(entries, dimensions);
            assert_eq!(root, Some(expected), "{entries} {dimensions}");
        }
    }

    /// The first header, and the start of the last.
    fn before() -> Vec<u8> {
        let mut start = b"\x01vorbis".to_vec();
        start.resize(LAST, 0xdd);
        [start, b"\x05vorbis".to_vec()].concat()
    }

    /// Writes numbers as [`Bits`] reads them.
    fn pack(numbers: &[(u32, u32)]) -> Vec<u8> {
        let bits =
            numbers.iter().flat_map(|&(value, count)| (0..count).map(move |n| value >> n & 1));
        let bits: Vec<u32> = bits.collect();
        bits.chunks(8).map(|b| b.iter().enumerate().map(|(n, b)| (b << n) as u8).sum()).collect()
    }

    /// A stream with a codebook of 131,072 entries, `count` times.
    fn headers(count: u32, codebook: &[(u32, u32)]) -> Vec<u8> {
        let start = [(0x56_4342, 24), (1, 16), (MOST_ENTRIES, 24)];
        let mut numbers = vec![(count - 1, 8)];
        (0..count).for_each(|_| numbers.extend(start.iter().chain(codebook)));
        [before(), pack(&numbers)].concat()
    }

    fn left(headers: &[u8]) -> u64 {
        let mut budget = Budget { name: "bomb.ogg", left: 1 << 40 };
        check(headers, &mut budget).unwrap();
        (1 << 40) - budget.left
    }

    #[test]
    fn long_codes_are_paid_for_with_their_tables() {
        // Codes of 17 bits lead through 256 tables to 65,536 others, of 2 KB each.
        let needed = (1 + 256 + 65_536) * 2048;
        // In order of their length: the first length less 1, and how many have it. Then no numbers.
        let ordered = headers(1, &[(1, 1), (16, 5), (MOST_ENTRIES, 18), (0, 4)]);
        assert!(ordered.len() < 60);
        assert!(left(&ordered) > needed);
        // One after the other, and those that exist after a mark.
        let each = |entry: &[(u32, u32)]| {
            let entries = (0..MOST_ENTRIES).flat_map(|_| entry.iter().copied());
            [(0, 1), (entry.len() as u32 - 1, 1)].into_iter().chain(entries).collect::<Vec<_>>()
        };
        assert_eq!(left(&headers(1, &each(&[(16, 5)]))), left(&ordered));
        assert_eq!(left(&headers(1, &each(&[(1, 1), (16, 5)]))), left(&ordered));
        // What a file may use at most by default is less than that.
        let mut budget = Budget { name: "bomb.ogg", left: 256 << 20 };
        assert!(matches!(check(&ordered, &mut budget), Err(Error::TooLarge { .. })));
    }

    #[test]
    fn numbers_for_each_entry_are_paid_for() {
        // 32 for each of 131,072 entries, all of the same value.
        let start = [(0x56_4342, 24), (32, 16), (MOST_ENTRIES, 24)];
        let rest =
            [(1, 1), (16, 5), (MOST_ENTRIES, 18), (1, 4), (0, 32), (0, 32), (0, 4), (0, 1), (0, 1)];
        let numbers: Vec<_> = [(0, 8)].into_iter().chain(start).chain(rest).collect();
        let few = headers(1, &[(1, 1), (16, 5), (MOST_ENTRIES, 18), (0, 4)]);
        let many = [before(), pack(&numbers)].concat();
        // The one number of the file counts too.
        assert_eq!(left(&many) - left(&few), (16 << 20) + 6);
    }
}
