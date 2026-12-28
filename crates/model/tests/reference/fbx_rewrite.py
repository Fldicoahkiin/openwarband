"""Writes a binary FBX file again. `motion` leaves only the skeleton and its motion, as Mixamo's
download `Without Skin` has it. `plain` leaves everything, with no list compressed.

python -I fbx_rewrite.py <motion|plain> <file> <new file>
"""

import struct
import sys
import zlib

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


def unpacked(properties):
    """The properties with the content of the lists as it is."""
    out, at = b"", 0
    while at < len(properties):
        kind = chr(properties[at])
        head = properties[at : at + 13]
        if kind in "SR":
            size = 5 + struct.unpack_from("<I", head, 1)[0]
        elif kind in "fdilb":
            count, packed, length = struct.unpack_from("<III", head, 1)
            size = 13 + length
            if packed:
                content = zlib.decompress(properties[at + 13 : at + size])
                out += head[:1] + struct.pack("<III", count, 0, len(content)) + content
                at += size
                continue
        else:
            size = 1 + {"Y": 2, "C": 1, "I": 4, "F": 4, "D": 8, "L": 8}[kind]
        out += properties[at : at + size]
        at += size
    return out


def unpack(node):
    node[2] = unpacked(node[2])
    for child in node[3]:
        unpack(child)


def main():
    mode, source, target = sys.argv[1:]
    data = open(source, "rb").read()
    wide = struct.unpack_from("<I", data, 23)[0] >= 7500
    top = list(parse(data, 27, len(data), wide))
    out = data[:27]
    for node in top:
        if mode == "plain":
            unpack(node)
        elif node[0] == "Objects":
            gone = lambda n: n[0] in LEFT_OUT or (n[0] == "Model" and n[2].endswith(b"Mesh"))
            lost = {number(n[2], 0) for n in node[3] if gone(n)}
            node[3] = [n for n in node[3] if not gone(n)]
    for node in top:
        if mode == "motion" and node[0] == "Connections":
            ends = lambda n: {number(n[2], 1), number(n[2], 2)}
            node[3] = [n for n in node[3] if not ends(n) & lost]
        out += write(node, len(out), wide)
    open(target, "wb").write(out + bytes(25 if wide else 13) + bytes(160))


main()
