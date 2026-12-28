"""Collects sound files in every format that is read, and says what is in them.

    python3 sounds.py <new folder> <folder with sounds> ...

Files that are there already, such as those in `Sounds` and `music` of the game, are taken as they
are. The first WAV and AIFF files of each folder, such as /System/Library/Sounds or C:/Windows/Media,
are also encoded with ffmpeg in all formats.

ffmpeg then decodes every file: that is what `files.rs` compares with. How long an OGG file is, its
last page says, which ffmpeg leaves aside. ffmpeg does not encode OGG here: what its own encoder for
Vorbis writes, other decoders read differently. `index.txt` has a line for each
file: name, samples a second, channels, moments. `<name>.f32` holds the samples, all channels of a
moment after each other.
"""

import pathlib
import shutil
import struct
import subprocess
import sys

KINDS = {
    "16.wav": ["-c:a", "pcm_s16le"],
    "24.wav": ["-c:a", "pcm_s24le"],
    "8.wav": ["-c:a", "pcm_u8"],
    "float.wav": ["-c:a", "pcm_f32le"],
    "adpcm.wav": ["-c:a", "adpcm_ms"],
    "constant.mp3": ["-c:a", "libmp3lame", "-b:a", "128k"],
    "changing.mp3": ["-c:a", "libmp3lame", "-q:a", "2", "-ar", "48000"],
    "mono.mp3": ["-c:a", "libmp3lame", "-ac", "1", "-ar", "22050", "-b:a", "48k"],
    "16.flac": ["-c:a", "flac", "-sample_fmt", "s16"],
    "24.flac": ["-c:a", "flac", "-sample_fmt", "s32", "-ar", "96000"],
}


def run(*arguments):
    done = subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *arguments],
                          capture_output=True, timeout=120)
    return done.stdout if done.returncode == 0 else None


def probe(path):
    line = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries",
                           "stream=sample_rate,channels", "-of", "csv=p=0", path],
                          capture_output=True, text=True, timeout=60, check=True).stdout
    return [int(part) for part in line.strip().split(",")[:2]]


def last_page(file):
    """The moment at which the last page of an OGG file ends."""
    at = 0
    while file[at:at + 4] == b"OggS":
        moment, count = struct.unpack("<q", file[at + 6:at + 14])[0], file[at + 26]
        at += 27 + count + sum(file[at + 27:at + 27 + count])
    return moment


def describe(path):
    samples = run("-i", str(path), "-f", "f32le", "-c:a", "pcm_f32le", "-")
    if not samples:
        print("ffmpeg cannot read", path.name)
        path.unlink()
        return ""
    rate, channels = probe(str(path))
    path.with_name(path.name + ".f32").write_bytes(samples)
    frames = last_page(path.read_bytes()) if path.suffix == ".ogg" else len(samples) // (4 * channels)
    return f"{path.name} {rate} {channels} {frames}\n"


def main():
    out, *folders = map(pathlib.Path, sys.argv[1:])
    out.mkdir(parents=True)
    lines = []
    for folder in folders:
        files = sorted(folder.iterdir())
        for path in files:
            # Every kind of file, but not every file: music is long.
            if path.suffix.lower() in (".wav", ".ogg", ".mp3", ".flac") and path.stat().st_size < 3_000_000:
                name = f"{folder.name}_{path.name}".replace(" ", "_")
                shutil.copyfile(path, out / name)
                lines.append(describe(out / name))
        for path in [p for p in files if p.suffix.lower() in (".wav", ".aiff", ".aif")][:6]:
            for kind, options in KINDS.items():
                name = f"{path.stem.replace(' ', '_')}.{kind}"
                title = ["-map", "0:a:0", "-map_metadata", "-1", "-metadata", "title=地裂"]
                if run("-i", str(path), *title, *options, str(out / name)) is None:
                    print("ffmpeg cannot write", name)
                else:
                    lines.append(describe(out / name))
    (out / "index.txt").write_text("".join(lines))
    print(len(lines), "files")


main()
