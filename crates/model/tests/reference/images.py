"""Writes images that are large and pack well, in the kinds that need the most memory, by Pillow.

python -I images.py <folder>
"""

import sys

from PIL import Image

for side in (1000, 2300, 3300, 4096, 7000):
    start = f"{sys.argv[1]}/{side}"
    plain = Image.new("RGB", (side, side), (200, 30, 40))
    plain.save(f"{start}-progressive.jpg", progressive=True, subsampling=0)
    plain.save(f"{start}-baseline.jpg")
    plain.convert("CMYK").save(f"{start}-cmyk.jpg", progressive=True)
    plain.save(f"{start}-lossy.webp")
    plain.save(f"{start}-lossless.webp", lossless=True)
    clear = Image.new("RGBA", (side, side), (200, 30, 40, 90))
    clear.save(f"{start}-alpha.webp")
    frames = [Image.new("RGBA", (side, side), (n, 30, 40, 90)) for n in range(3)]
    frames[0].save(f"{start}-moving.webp", save_all=True, append_images=frames[1:])
    plain.save(f"{start}-rgb.png")
    plain.convert("P").save(f"{start}-palette.png")
    clear.save(f"{start}-rgba.png")
    plain.save(f"{start}-runs.tga", compression="tga_rle")
    plain.convert("P").save(f"{start}-palette.bmp")
