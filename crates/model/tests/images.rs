//! What unpacking an image takes, in the kinds that need the most. The allowance is the same for
//! every format, 32 bytes for each texel and 8 MB on top, so a decoder that needs more, after a new
//! version or for a new format, fails here.

#[path = "support/memory.rs"]
mod memory;
mod support;

use image::ImageFormat;
use openwarband_model::{Image, ImageData, Pixels, Result, Room};
use std::{
    cell::RefCell,
    collections::HashSet,
    sync::{Mutex, MutexGuard},
};
use support::{Scratch, files, folder, run};

const SIDE: u32 = 2048;

/// The images that one test makes would count for another that measures at the same time.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn unpack(name: &str, bytes: &[u8], texels: usize) -> Result<Pixels> {
    let image = Image { name: name.into(), data: ImageData::Encoded(bytes.into()) };
    // Once for the graphics card, and once as plain texels.
    let (_, blocks, _) = memory::watched(|| image.decode(true, &Room::default()).map(drop));
    let (result, plain, _) = memory::watched(|| image.decode(false, &Room::default()));
    let most = blocks.max(plain);
    let error = result.as_ref().err().map_or(String::new(), |error| format!(": {error}"));
    println!(
        "{name}: {} bytes, {:.1} for each texel{error}",
        bytes.len(),
        most as f32 / texels as f32
    );
    assert!(most <= texels * 32 + (8 << 20), "{name} took {most} bytes for {texels} texels");
    result
}

fn image_of(name: &str, side: u32, bytes: &[u8]) {
    let pixels = unpack(name, bytes, (side * side) as usize);
    assert_eq!(pixels.unwrap_or_else(|error| panic!("{name}: {error}")).size, [side, side]);
}

fn refused(name: &str, side: u32, bytes: &[u8]) {
    assert!(unpack(name, bytes, (side * side) as usize).is_err(), "{name} was read");
}

/// Parts of a PNG or WebP file, with their names.
type Parts = Vec<(&'static [u8; 4], Vec<u8>)>;

/// Zeros in the form that zlib packs best with its fixed codes: one zero, and copies of it.
fn zlib_of_zeros(count: usize) -> Vec<u8> {
    let (mut out, mut held, mut bits) = (vec![0x78, 0x01], 0u32, 0);
    let mut put = |code: u32, length: u32| {
        // Codes start with their highest bit.
        for n in (0..length).rev() {
            held |= (code >> n & 1) << bits;
            bits += 1;
            if bits == 8 {
                out.push(held as u8);
                (held, bits) = (0, 0);
            }
        }
    };
    put(0b110, 3);
    let copies = count.saturating_sub(1) / 258;
    (0..count - copies * 258).for_each(|_| put(0b0011_0000, 8));
    (0..copies).for_each(|_| put(0b1_1000_1010_0000, 13));
    put(0, 7 + 7);
    let sum = (count % 65_521) as u32;
    out.extend((sum << 16 | 1).to_be_bytes());
    out
}

fn png(side: u32, depth: u8, color: u8, woven: bool, more: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let channels = [1, 0, 3, 1, 2, 0, 4][usize::from(color)];
    let row = |width: u32| (width * channels * u32::from(depth)).div_ceil(8) as usize + 1;
    // Seven pictures that get finer.
    let parts = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let count = if woven {
        let part = |(x, y, across, down): (u32, u32, u32, u32)| {
            let of = |from: u32, step: u32| (side.saturating_sub(from)).div_ceil(step);
            row(of(x, across)) * of(y, down) as usize
        };
        parts.map(part).iter().sum()
    } else {
        row(side) * side as usize
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(data);
        let mut sum = u32::MAX;
        for byte in &out[start..] {
            sum ^= u32::from(*byte);
            (0..8).for_each(|_| sum = sum >> 1 ^ if sum & 1 == 1 { 0xedb8_8320 } else { 0 });
        }
        out.extend((!sum).to_be_bytes());
    };
    let sides = [side.to_be_bytes(), side.to_be_bytes()].concat();
    chunk(b"IHDR", &[&sides[..], &[depth, color, 0, 0, u8::from(woven)]].concat());
    more.iter().for_each(|(kind, data)| chunk(kind, data));
    chunk(b"IDAT", &zlib_of_zeros(count));
    chunk(b"IEND", &[]);
    out
}

/// A picture of one colour, with every part of it in a scan of its own.
fn jpeg(side: u32, parts: u8, progressive: bool) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8];
    let mut mark = |kind: u8, data: &[u8]| {
        out.extend([0xff, kind]);
        out.extend((data.len() as u16 + 2).to_be_bytes());
        out.extend(data);
    };
    mark(0xdb, &[&[0u8][..], &[1; 64]].concat());
    let side_bytes = (side as u16).to_be_bytes();
    let mut frame = [&[8][..], &side_bytes, &side_bytes, &[parts]].concat();
    (1..=parts).for_each(|part| frame.extend([part, 0x11, 0]));
    mark(if progressive { 0xc2 } else { 0xc0 }, &frame);
    // One code of one bit each: no difference, and nothing more in this block.
    let code = [1u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    mark(0xc4, &[&[0x00][..], &code].concat());
    mark(0xc4, &[&[0x10][..], &code].concat());
    let blocks = (side.div_ceil(8) * side.div_ceil(8)) as usize;
    let scans: &[(u8, u8, usize)] =
        if progressive { &[(0, 0, 1), (1, 63, 1)] } else { &[(0, 63, 2)] };
    for (first, last, bits) in scans {
        for part in 1..=parts {
            out.extend([0xff, 0xda, 0, 8, 1, part, 0, *first, *last, 0]);
            out.resize(out.len() + (blocks * bits).div_ceil(8), 0);
        }
    }
    out.extend([0xff, 0xd9]);
    out
}

/// Runs of the same texel, whose numbers in the palette have two bytes.
fn tga(side: u32, kind: u8, depth: u8, map: u16) -> Vec<u8> {
    let mut out = vec![0, u8::from(map > 0), kind, 0, 0];
    out.extend(map.to_le_bytes());
    out.extend([if map > 0 { 32 } else { 0 }, 0, 0, 0, 0]);
    out.extend([(side as u16).to_le_bytes(), (side as u16).to_le_bytes()].concat());
    out.extend([depth, 0]);
    out.resize(out.len() + usize::from(map) * 4, 9);
    let run = [vec![0xff], vec![0; usize::from(depth / 8)]].concat();
    out.extend(run.repeat((side * side).div_ceil(128) as usize));
    out
}

fn bmp(side: u32, depth: u16, packed: u32) -> Vec<u8> {
    let palette = if depth <= 8 { 4 << depth } else { 0 };
    let texels = if packed == 1 {
        let row =
            [[255u8, 1].repeat(side as usize / 255), vec![(side % 255) as u8, 1, 0, 0]].concat();
        [row.repeat(side as usize), vec![0, 1]].concat()
    } else {
        vec![0; ((side * u32::from(depth)).div_ceil(32) * 4 * side) as usize]
    };
    let start = 54 + palette as u32;
    let mut out = b"BM".to_vec();
    let whole = start + texels.len() as u32;
    out.extend([whole, 0, start, 40, side, side].map(u32::to_le_bytes).concat());
    out.extend([1u16.to_le_bytes(), depth.to_le_bytes()].concat());
    out.extend([packed, texels.len() as u32, 0, 0, 0, 0].map(u32::to_le_bytes).concat());
    out.resize(out.len() + palette, 7);
    out.extend(texels);
    out
}

/// A Zstandard frame of one byte, repeated. Four bytes stand for 128 KB.
fn zstandard(byte: u8, count: usize, window: Option<u8>) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd];
    match window {
        Some(window) => out.extend([0, window]),
        None => {
            out.push(0xa0);
            out.extend((count as u32).to_le_bytes());
        }
    }
    let mut left = count;
    loop {
        let part = left.min(128 << 10);
        left -= part;
        let head = u32::from(left == 0) | 1 << 1 | (part as u32) << 3;
        out.extend(&head.to_le_bytes()[..3]);
        out.push(byte);
        if left == 0 {
            return out;
        }
    }
}

struct Ktx2 {
    format: u32,
    /// The colour model in the description of the data, and the kind of compression.
    model: u32,
    packed: u32,
    side: u32,
    layers: u32,
    faces: u32,
    byte: u8,
    window: Option<u8>,
    /// How many times as much a level has as its size makes of it.
    grows: usize,
    /// What a level says to have, of what it has.
    says: fn(u64) -> u64,
}

const UASTC: Ktx2 = Ktx2 {
    format: 0,
    model: 166,
    packed: 2,
    side: SIDE,
    layers: 0,
    faces: 1,
    byte: 0,
    window: None,
    grows: 1,
    says: |n| n,
};

/// Not every byte, repeated, is a block of UASTC. This one is.
fn byte_of_a_block() -> u8 {
    let read = |byte: &u8| {
        let bytes = Ktx2 { side: 4, byte: *byte, ..UASTC }.bytes();
        let image = Image { name: String::new(), data: ImageData::Encoded(bytes.into()) };
        image.decode(false, &Room::default()).is_ok()
    };
    (0..=255).find(read).expect("a byte that makes a block")
}

impl Ktx2 {
    /// With every smaller level.
    fn bytes(&self) -> Vec<u8> {
        let count = self.side.ilog2() + 1;
        let mut out = b"\xabKTX 20\xbb\r\n\x1a\n".to_vec();
        let start = 80 + count * 24;
        let head =
            [self.format, 1, self.side, self.side, 0, self.layers, self.faces, count, self.packed];
        out.extend(head.map(u32::to_le_bytes).concat());
        out.extend([start, 44, 0, 0, 0, 0, 0, 0].map(u32::to_le_bytes).concat());
        let mut place = u64::from(start) + 44;
        let mut data = Vec::new();
        for level in 0..count {
            let side = (self.side >> level).max(1);
            let whole = match self.format {
                0 => side.div_ceil(4).pow(2) * 16,
                _ => side * side * 4,
            };
            let whole = whole as usize * self.grows;
            let packed = zstandard(self.byte, whole, self.window);
            let says = (self.says)(whole as u64);
            out.extend([place, packed.len() as u64, says].map(u64::to_le_bytes).concat());
            place += packed.len() as u64;
            data.extend(packed);
        }
        // UASTC, linear, blocks of 4 x 4, red, green, blue and alpha.
        let kind =
            [44, 0, 40 << 16 | 2, self.model | 1 << 8 | 1 << 16, 0x0303, 16, 0, 3 << 24, 0, 0, 0];
        out.extend(kind.map(u32::to_le_bytes).concat());
        out.extend(data);
        out
    }
}

fn riff(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut inside = b"WEBP".to_vec();
    for (kind, data) in chunks {
        inside.extend(*kind);
        inside.extend((data.len() as u32).to_le_bytes());
        inside.extend(data);
        inside.resize(inside.len().next_multiple_of(2), 0);
    }
    [&b"RIFF"[..], &(inside.len() as u32).to_le_bytes(), &inside].concat()
}

/// The chunk with the image in a file of one colour.
fn lossless(side: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([1, 2, 3, 4]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::WebP).unwrap();
    let out = out.into_inner();
    assert_eq!(&out[12..16], b"VP8L");
    out[20..].to_vec()
}

/// Flags, and the size of the canvas.
fn envelope(flags: u8, side: u32) -> Vec<u8> {
    let three = |n: u32| n.to_le_bytes()[..3].to_vec();
    [vec![flags, 0, 0, 0], three(side - 1), three(side - 1)].concat()
}

#[test]
fn no_kind_of_image_takes_more_than_the_allowance() {
    let _alone = alone();
    let covered = RefCell::new(HashSet::new());
    let good = |kind: ImageFormat, name: &str, side: u32, bytes: Vec<u8>| {
        covered.borrow_mut().insert(kind);
        image_of(name, side, &bytes);
    };
    use ImageFormat::{Bmp, Jpeg, Png, Tga, WebP};
    for (name, depth, color) in [
        ("PNG, 16 bits, RGBA", 16, 6),
        ("PNG, 16 bits, RGB", 16, 2),
        ("PNG, 16 bits, grey and alpha", 16, 4),
        ("PNG, 1 bit, grey", 1, 0),
    ] {
        good(Png, name, SIDE, png(SIDE, depth, color, false, &[]));
        good(Png, &format!("{name}, woven"), SIDE, png(SIDE, depth, color, true, &[]));
    }
    let palette = [(b"PLTE", vec![5; 768]), (b"tRNS", vec![9; 256])];
    good(Png, "PNG with a palette", SIDE, png(SIDE, 8, 3, true, &palette));
    let one = 1u32.to_be_bytes();
    let whole = [[0; 4], SIDE.to_be_bytes(), SIDE.to_be_bytes(), [0; 4], [0; 4]].concat();
    let moving =
        [(b"acTL", [one, [0; 4]].concat()), (b"fcTL", [whole, vec![0, 1, 0, 1, 0, 0]].concat())];
    good(Png, "PNG that moves", SIDE, png(SIDE, 16, 6, false, &moving));

    for parts in [1, 3, 4] {
        good(Jpeg, &format!("JPEG, {parts} scans"), SIDE, jpeg(SIDE, parts, false));
        good(Jpeg, &format!("JPEG, {parts} parts, progressive"), SIDE, jpeg(SIDE, parts, true));
    }

    good(Tga, "TGA with a palette", SIDE, tga(SIDE, 9, 16, 65_535));
    good(Tga, "TGA with a palette of bytes", SIDE, tga(SIDE, 9, 8, 256));
    good(Tga, "TGA, runs of RGBA", SIDE, tga(SIDE, 10, 32, 0));
    good(Tga, "TGA, runs of RGB", SIDE, tga(SIDE, 10, 24, 0));

    good(Bmp, "BMP, runs", SIDE, bmp(SIDE, 8, 1));
    good(Bmp, "BMP, 1 bit", SIDE, bmp(SIDE, 1, 0));
    good(Bmp, "BMP, 16 bits", SIDE, bmp(SIDE, 16, 0));
    good(Bmp, "BMP, 32 bits", SIDE, bmp(SIDE, 32, 0));

    let image = lossless(SIDE);
    good(WebP, "WebP without loss", SIDE, riff(&[(b"VP8L", image.clone())]));
    good(
        WebP,
        "WebP in an envelope",
        SIDE,
        riff(&[(b"VP8X", envelope(0x10, SIDE)), (b"VP8L", image.clone())]),
    );

    // Whatever the decoders read has to have its worst kinds above.
    let read: HashSet<_> = ImageFormat::all().filter(ImageFormat::reading_enabled).collect();
    assert_eq!(read, covered.into_inner());

    let byte = byte_of_a_block();
    image_of("KTX2, Basis Universal, all levels", SIDE, &Ktx2 { byte, ..UASTC }.bytes());
    image_of("KTX2, RGBA, all levels", SIDE, &Ktx2 { format: 37, ..UASTC }.bytes());
}

#[test]
fn what_a_file_says_twice_has_to_be_the_same() {
    let _alone = alone();
    let image = lossless(SIDE);
    let inside = |side: u32| riff(&[(b"VP8X", envelope(0x10, side)), (b"VP8L", image.clone())]);
    refused("WebP, 16 x 16 outside", 16, &inside(16));
    let small = Ktx2 { side: 16, format: 37, ..UASTC };
    image_of("KTX2, 16 x 16", 16, &small.bytes());
    refused("KTX2, long levels", 16, &Ktx2 { says: |n| n * 1000, ..small }.bytes());
    refused("KTX2, long levels", 16, &Ktx2 { says: |n| n << 24, side: 16, ..UASTC }.bytes());
    // 512 MB in 16 KB.
    let long = Ktx2 { grows: 2 << 20, side: 16, byte: byte_of_a_block(), ..UASTC };
    refused("KTX2, long levels that are there", 16, &long.bytes());
    refused("KTX2, layers", 16, &Ktx2 { layers: 2000, ..small }.bytes());
    refused("KTX2, faces", 16, &Ktx2 { faces: 6, ..small }.bytes());
    refused("KTX2, short levels", 16, &Ktx2 { says: |n| n / 2, ..small }.bytes());
    // 128 MB.
    refused("KTX2, a window", 16, &Ktx2 { window: Some(17 << 3), ..small }.bytes());
    refused("KTX2, a window", 16, &Ktx2 { window: Some(17 << 3), side: 16, ..UASTC }.bytes());
}

#[test]
fn tables_and_profiles_have_a_limit_of_their_own() {
    let _alone = alone();
    let profile = [b"a\0\0".to_vec(), zlib_of_zeros(200 << 20)].concat();
    // The profile is left out, since nothing here needs it.
    let more = [(b"iCCP", profile)];
    image_of("PNG with a profile of 200 MB", 1, &png(1, 8, 6, false, &more));
    image_of("PNG with a profile of 200 MB, 16 bits", SIDE, &png(SIDE, 16, 6, false, &more));
    image_of("TGA with a large palette", 1, &tga(1, 9, 16, 65_535));
}

#[test]
fn large_images_need_large_files() {
    let _alone = alone();
    let size = |side: u32| (side * side) as usize;
    image_of("PNG, 4096 x 4096", 4096, &png(4096, 8, 6, false, &[]));
    let small = png(4100, 1, 0, false, &[]);
    assert!(small.len() < size(4100) / 16);
    refused("PNG, 4100 x 4100 in a small file", 4100, &small);
    let mut large = png(4100, 1, 0, false, &[]);
    large.resize(size(4100) / 16 + 1, 0);
    image_of("PNG, 4100 x 4100 in a larger file", 4100, &large);
    let mut huge = png(8193, 1, 0, false, &[]);
    huge.resize(size(8193) / 8, 0);
    refused("PNG, 8193 x 8193", 8193, &huge);
}

/// Programs give their threads as little as 1 MB. An image that takes more ends the whole program, and
/// nothing can catch that.
#[test]
fn no_image_needs_much_of_the_stack() {
    let _alone = alone();
    const STACK: usize = 256 << 10;
    let side = 512;
    let byte = byte_of_a_block();
    let palette = [(b"PLTE", vec![5; 768]), (b"tRNS", vec![9; 256])];
    let mut kinds = vec![
        ("PNG, 16 bits, woven", png(side, 16, 6, true, &[])),
        ("PNG with a palette", png(side, 8, 3, true, &palette)),
        ("JPEG", jpeg(side, 3, false)),
        ("JPEG, progressive", jpeg(side, 4, true)),
        ("TGA with a palette", tga(side, 9, 16, 65_535)),
        ("TGA, runs", tga(side, 10, 32, 0)),
        ("BMP, runs", bmp(side, 8, 1)),
        ("WebP", riff(&[(b"VP8L", lossless(side))])),
        ("KTX2, Basis Universal", Ktx2 { side, byte, ..UASTC }.bytes()),
        ("KTX2, RGBA", Ktx2 { side, format: 37, ..UASTC }.bytes()),
    ];
    // Each of them broken off, with a wrong byte in every place of its first 600, and with nothing but
    // zeros behind its header.
    let broken: Vec<_> = kinds
        .iter()
        .flat_map(|(name, bytes)| {
            let wrong = |at: usize| {
                let mut bytes = bytes.clone();
                bytes[at] ^= 0xff;
                (*name, bytes)
            };
            let half = (*name, bytes[..bytes.len() / 2].to_vec());
            let mut empty = bytes[..bytes.len().min(64)].to_vec();
            empty.resize(1 << 20, 0);
            (0..bytes.len().min(600)).step_by(7).map(wrong).chain([half, (*name, empty)])
        })
        .collect();
    let good = kinds.len();
    kinds.extend(broken);
    let count = kinds.len();
    let unpack = move || {
        let read = |(name, bytes): &(&str, Vec<u8>)| {
            let image = Image { name: (*name).into(), data: ImageData::Encoded(bytes[..].into()) };
            image.decode(false, &Room::default()).is_ok()
        };
        assert!(kinds[..good].iter().all(read));
        kinds[good..].iter().filter(|kind| read(kind)).count()
    };
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(unpack).unwrap();
    println!("{} of {} broken ones are read all the same", thread.join().unwrap(), count - good);
}

/// Whoever has less room says so, and nothing is unpacked for an answer.
#[test]
fn an_image_that_does_not_fit_is_refused_by_its_header() {
    let _alone = alone();
    let texels = u64::from(SIDE * SIDE) * 4;
    // Every level of a KTX2 file is unpacked, down to a single texel.
    let levels = (0..=SIDE.ilog2()).map(|n| u64::from(SIDE >> n).pow(2) * 4).sum();
    let byte = byte_of_a_block();
    for (name, bytes, whole) in [
        ("PNG", png(SIDE, 8, 6, false, &[]), texels),
        ("JPEG", jpeg(SIDE, 3, false), texels),
        ("WebP", riff(&[(b"VP8L", lossless(SIDE))]), texels),
        ("KTX2, Basis Universal", Ktx2 { byte, ..UASTC }.bytes(), levels),
        ("KTX2, RGBA", Ktx2 { format: 37, ..UASTC }.bytes(), levels),
    ] {
        let size = bytes.len();
        let image = Image { name: name.into(), data: ImageData::Encoded(bytes.into()) };
        let decode = |side, bytes| {
            let room = Room { side, bytes };
            let (result, most, _) = memory::watched(|| image.decode(false, &room).map(drop));
            (result.map_err(|error| error.to_string()), most)
        };
        assert_eq!(decode(SIDE, whole).0, Ok(()), "{name}");
        for (side, bytes, says) in
            [(SIDE - 1, whole, "along a side"), (SIDE, whole - 1, "room for")]
        {
            let (result, most) = decode(side, bytes);
            let error = result.unwrap_err();
            println!("{name}, {size} bytes: {most} bytes for: {error}");
            assert!(error.contains(says), "{name}: {error}");
            // The parts of a file that decoders look at first, and never its texels.
            assert!(most < 1 << 20, "{name} took {most} bytes");
        }
    }
}

/// Pillow writes what is too much work to write by hand, and models bring images as they are used.
#[test]
#[ignore = "needs OPENWARBAND_MODELS, OPENWARBAND_MMD and Python with Pillow"]
fn images_of_other_programs_take_no_more_than_the_allowance() {
    let _alone = alone();
    let scratch = Scratch::new("images");
    run("images.py", &[scratch.text(), &SIDE.to_string()]);
    let made = files(&scratch.0, &["jpg", "webp", "png", "tga", "bmp"]);
    assert_eq!(made.len(), 11);
    for path in made {
        let bytes = std::fs::read(&path).unwrap();
        image_of(&path.file_name().unwrap().to_string_lossy(), SIDE, &bytes);
    }
    let mut models = files(&folder("OPENWARBAND_MODELS"), &["glb", "fbx"]);
    models.extend(files(&folder("OPENWARBAND_MMD"), &["pmx"]));
    let (mut compressed, mut others) = (0, 0);
    for path in models {
        for image in support::open(&path).images {
            let ImageData::Encoded(bytes) = &image.data else { continue };
            if image.dds().is_some() {
                continue;
            }
            let [width, height] =
                image.decode(false, &Room::default()).unwrap_or_else(|e| panic!("{e}")).size;
            unpack(&image.name, bytes, (width * height) as usize).unwrap();
            let packed = bytes.starts_with(b"\xabKTX");
            *(if packed { &mut compressed } else { &mut others }) += 1;
        }
    }
    println!("{compressed} KTX2 images and {others} others from models");
    assert!(compressed > 0 && others > 80);
}

#[test]
fn only_arrangements_that_are_known_are_let_through() {
    let _alone = alone();
    let basis = Ktx2 { side: 16, ..UASTC };
    // ETC1S, UASTC HDR, its form with blocks of 6 x 6, and XUASTC, each with every compression.
    for model in [162, 163, 167, 168, 169, 0, 255] {
        for packed in 0..=5 {
            for says in [|n| n, |_| 0] as [fn(u64) -> u64; 2] {
                let file = Ktx2 { model, packed, says, ..basis };
                refused(&format!("KTX2, model {model}, compression {packed}"), 16, &file.bytes());
            }
        }
    }
    for packed in [1, 3, 4, 5] {
        refused(
            &format!("KTX2, UASTC, compression {packed}"),
            16,
            &Ktx2 { packed, ..basis }.bytes(),
        );
        let plain = Ktx2 { format: 37, packed, ..basis };
        refused(&format!("KTX2, RGBA, compression {packed}"), 16, &plain.bytes());
    }
    // Blocks of ASTC, with and without a wide range, and an unknown number.
    for format in [157, 184, 1_000_066_000, 1_000_066_004, 9] {
        refused(&format!("KTX2, format {format}"), 16, &Ktx2 { format, ..basis }.bytes());
    }

    let image = lossless(16);
    let still = |parts: &[(&[u8; 4], Vec<u8>)]| {
        riff(&[&[(b"VP8X", envelope(0x10, 16))][..], parts].concat())
    };
    let alpha = || (b"ALPH", vec![0; 257]);
    image_of(
        "WebP, with a profile",
        16,
        &still(&[(b"ICCP", vec![1; 9]), (b"VP8L", image.clone())]),
    );
    let renamed: [(&str, Parts); 6] = [
        ("nothing", vec![]),
        ("only transparency", vec![alpha()]),
        ("transparency before an unknown part", vec![alpha(), (b"VP8Z", image.clone())]),
        ("transparency before an image that has its own", vec![alpha(), (b"VP8L", image.clone())]),
        ("two images", vec![(b"VP8L", image.clone()), (b"VP8L", lossless(16))]),
        ("an unknown part in front", vec![(b"ABCD", vec![1]), (b"VP8L", image.clone())]),
    ];
    for (name, parts) in renamed {
        refused(&format!("WebP, {name}"), 16, &still(&parts));
    }
    // A picture of an animation, as large as the largest image, in front, behind and outside.
    let head =
        [&[0; 6][..], &2047u32.to_le_bytes()[..3], &2047u32.to_le_bytes()[..3], &[9; 4]].concat();
    let picture = (b"ANMF", [head, riff(&[(b"VP8L", lossless(SIDE))])[12..].to_vec()].concat());
    let good = (b"VP8L", image.clone());
    let moves = |flags: u8, parts: &[(&[u8; 4], Vec<u8>)]| {
        riff(&[&[(b"VP8X", envelope(flags, 16))][..], parts].concat())
    };
    for (name, bytes) in [
        ("a picture", moves(0x12, &[(b"ANIM", vec![0; 6]), picture.clone()])),
        ("a picture without the mark", moves(0x10, std::slice::from_ref(&picture))),
        ("a picture behind an image", moves(0x10, &[good.clone(), picture.clone()])),
        ("the mark and no picture", moves(0x12, std::slice::from_ref(&good))),
        ("the mark and nothing else", moves(0x12, &[])),
    ] {
        let error = unpack(&format!("WebP, {name}"), &bytes, 256).unwrap_err().to_string();
        assert!(error.contains("a WebP file that moves cannot be a texture"), "{error}");
    }
    // Behind the envelope, a decoder does not see it.
    for flags in [0x10, 0x12] {
        let outside = riff(std::slice::from_ref(&picture))[12..].to_vec();
        let bytes = [moves(flags, std::slice::from_ref(&good)), outside].concat();
        let read = unpack(&format!("WebP, a picture outside, flags {flags:#x}"), &bytes, 256);
        assert_eq!(read.is_ok(), flags == 0x10);
    }
    let mut short = riff(&[(b"VP8L", image)]);
    short.truncate(short.len() - 9);
    refused("WebP, cut off", 16, &short);
    refused("something else", 16, b"this is no image at all, but some text");
}

#[test]
fn two_strips_do_not_make_a_square() {
    let _alone = alone();
    let strip = |width: u32, height: u32| {
        let mut out = std::io::Cursor::new(vec![]);
        let grey = image::GrayImage::from_pixel(width, height, image::Luma([90]));
        grey.write_to(&mut out, ImageFormat::Png).unwrap();
        let data = ImageData::Encoded(out.into_inner().into());
        Some(std::sync::Arc::new(Image { name: String::new(), data }))
    };
    let data = ImageData::Joined([strip(4096, 1), strip(2, 1024)]);
    let image = Image { name: "strips".into(), data };
    let (pixels, most, _) = memory::watched(|| image.decode(false, &Room::default()));
    assert_eq!(pixels.unwrap().size, [4096, 1]);
    assert!(most < 1 << 20, "it took {most} bytes");
}
