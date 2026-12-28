"""Writes images of one colour, in the kinds that need the most memory, by Pillow.

python -I images.py <folder> <side>
"""

import sys

from PIL import Image

folder, side = sys.argv[1], int(sys.argv[2])
plain = Image.new("RGB", (side, side), (200, 30, 40))
plain.save(f"{folder}/progressive.jpg", progressive=True, subsampling=0)
plain.save(f"{folder}/baseline.jpg")
plain.convert("CMYK").save(f"{folder}/cmyk.jpg", progressive=True)
plain.save(f"{folder}/lossy.webp")
plain.save(f"{folder}/lossless.webp", lossless=True)
clear = Image.new("RGBA", (side, side), (200, 30, 40, 90))
clear.save(f"{folder}/alpha.webp")
frames = [Image.new("RGBA", (side, side), (n * 9, 30, 40, 90)) for n in range(3)]
frames[0].save(f"{folder}/moving.webp", save_all=True, append_images=frames[1:])
plain.save(f"{folder}/rgb.png")
plain.convert("P").save(f"{folder}/palette.png")
clear.save(f"{folder}/rgba.png")
plain.save(f"{folder}/runs.tga", compression="tga_rle")
plain.convert("P").save(f"{folder}/palette.bmp")
