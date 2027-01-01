//! What the window does for the scripts of a module on the computer of the player. What may be done is settled before, in
//! `openwarband_play`.

use anyhow::{Context, Result};
use openwarband_play::Pictured;
use std::{fs, path::Path, process::Command, thread};

/// Opens an address with the program that the player has for it.
pub(crate) fn open_address(address: &str) -> Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/open");
        // It is an address, and not the name of a file.
        command.arg("-u");
        command
    } else if cfg!(windows) {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    let mut child = command.arg(address).spawn().with_context(|| address.to_owned())?;
    // Somebody has to ask how it ended, or it stays in the list of processes.
    thread::spawn(move || _ = child.wait());
    Ok(())
}

/// Writes a picture, whose pixels have blue first, in place of what is there.
pub(crate) fn keep_picture(
    path: &Path,
    how: Pictured,
    pixels: Vec<u8>,
    size: [u32; 2],
) -> Result<()> {
    let bytes = match how {
        Pictured::Png => crate::session::png(pixels, size)?,
        Pictured::Bmp => bmp(&pixels, size),
        Pictured::Tga => tga(&pixels, size),
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
    }
    fs::write(path, bytes).with_context(|| path.display().to_string())
}

/// Blue, green and red of each pixel, row by row from the lowest one up. Each row ends at a multiple of so many bytes.
fn rows(pixels: &[u8], [width, _]: [u32; 2], ends_at: usize) -> Vec<u8> {
    let mut out = vec![];
    for row in pixels.chunks_exact(width as usize * 4).rev() {
        out.extend(row.as_chunks::<4>().0.iter().flat_map(|pixel| &pixel[..3]));
        out.resize(out.len().next_multiple_of(ends_at), 0);
    }
    out
}

/// A file of Windows with 24 bits for each pixel.
fn bmp(pixels: &[u8], size: [u32; 2]) -> Vec<u8> {
    const HEAD: u32 = 14 + 40;
    let rows = rows(pixels, size, 4);
    let length = rows.len() as u32;
    let mut out = b"BM".to_vec();
    for number in [HEAD + length, 0, HEAD, 40, size[0], size[1], 24 << 16 | 1, 0, length] {
        out.extend(number.to_le_bytes());
    }
    // Pixels for each metre and how many colours there are, which nobody needs to know.
    out.extend([0; 16]);
    out.extend(rows);
    out
}

/// A Targa file with 24 bits for each pixel and nothing packed.
fn tga(pixels: &[u8], size: [u32; 2]) -> Vec<u8> {
    let mut out = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    size.iter().for_each(|edge| out.extend((*edge as u16).to_le_bytes()));
    out.extend([24, 0]);
    out.extend(rows(pixels, size, 1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red and green above, blue and white below, each with blue first.
    const PIXELS: [u8; 16] = [0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255];

    #[test]
    fn pictures_are_written_as_others_read_them() {
        let bmp = bmp(&PIXELS, [2, 2]);
        // The size of the file, where the pixels begin, and width, height, planes and bits.
        assert_eq!(
            (&bmp[..2], &bmp[2..6], &bmp[10..14]),
            (&b"BM"[..], &[70, 0, 0, 0][..], &[54, 0, 0, 0][..])
        );
        assert_eq!(bmp[18..30], [2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0]);
        // The lowest row comes first, and each ends at a multiple of four bytes.
        assert_eq!(bmp[54..], [255, 0, 0, 255, 255, 255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0]);
        let tga = tga(&PIXELS, [2, 2]);
        assert_eq!((tga[2], &tga[12..18]), (2, &[2, 0, 2, 0, 24, 0][..]));
        assert_eq!(tga[18..], [255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 255, 0]);
    }
}
