"""Leaves only the skeleton and its motion in a binary FBX file, as Mixamo's download `Without Skin`
has it.

python -I fbx_motion.py <file> <new file>
"""

import struct
import sys

LEFT_OUT = {"Geometry", "Material", "Deformer", "Pose", "Texture", "Video"}


def parse(data, at, end, wide):
    """Nodes as their name, the raw properties with their number, and their children."""
    size = 25 if wide else 13
    while at < end:
        after, count, length = struct.unpack_from("<QQQ" if wide else "<III", data, at)
        if after == 0:
            return
        letters = data[at + size - 1]
        start = at + size + letters
        name = data[at + size : start].decode()
        properties = data[start : start + length]
        yield [name, count, properties, list(parse(data, start + length, after, wide))]
        at = after


def write(node, at, wide):
    name, count, properties, children = node
    size = 25 if wide else 13
    start = at + size + len(name) + len(properties)
    inside = b""
    for child in children:
        inside += write(child, start + len(inside), wide)
    if children or name in ("AnimationStack", "AnimationLayer"):
        inside += bytes(size)
    head = struct.pack("<QQQB" if wide else "<IIIB", start + len(inside), count, len(properties), len(name))
    return head + name.encode() + properties + inside


def number(properties, n):
    """The n-th property, if all before it are 64-bit numbers or texts."""
    at = 0
    for _ in range(n):
        at += 9 if properties[at : at + 1] == b"L" else 5 + struct.unpack_from("<I", properties, at + 1)[0]
    return struct.unpack_from("<q", properties, at + 1)[0]


def main():
    data = open(sys.argv[1], "rb").read()
    wide = struct.unpack_from("<I", data, 23)[0] >= 7500
    top = list(parse(data, 27, len(data), wide))
    out = data[:27]
    for node in top:
        if node[0] == "Objects":
            gone = lambda n: n[0] in LEFT_OUT or (n[0] == "Model" and n[2].endswith(b"Mesh"))
            lost = {number(n[2], 0) for n in node[3] if gone(n)}
            node[3] = [n for n in node[3] if not gone(n)]
    for node in top:
        if node[0] == "Connections":
            ends = lambda n: {number(n[2], 1), number(n[2], 2)}
            node[3] = [n for n in node[3] if not ends(n) & lost]
        out += write(node, len(out), wide)
    open(sys.argv[2], "wb").write(out + bytes(25 if wide else 13) + bytes(160))


main()
