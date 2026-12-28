#!/usr/bin/env python3
"""Works out poses and outlines from the game's files, without using any of this repository's code.

The archive layout comes from the published template
https://github.com/Swyter/mab-tools/blob/master/mab_brf_file.bt. Everything is computed in double
precision, rotations by turning vectors with quaternions instead of by multiplying matrices.

    reference.py joints  GAME < [{"action": ..., "variant": ..., "progress": ...}, ...]
    reference.py outline GAME < {"size": ..., "eye": ..., "target": ..., "fov": ..., "near": ...,
                                 "action": ..., "variant": ..., "progress": ...,
                                 "parts": [{"mesh": ..., "bone": ..., "mirror": ...}, ...],
                                 "pictures": [PNG, ...], "background": [r, g, b]}

Both read JSON from standard input and write JSON to standard output.
"""

import json
import sys
from pathlib import Path

import numpy as np

SKELETON = "skel_human"
TANGENTS = 0x10000


class Reader:
    def __init__(self, data):
        self.data, self.at = data, 0

    def array(self, kind, count):
        out = np.frombuffer(self.data, kind, count, self.at)
        self.at += out.nbytes
        return out

    def uint(self):
        return int(self.array("<u4", 1)[0])

    def tag(self):
        return self.array("u1", self.uint()).tobytes().decode("cp1252")

    def skip(self, count):
        self.at += count


def body(r):
    kind = r.tag()
    if kind == "composite":
        for _ in range(r.uint()):
            body(r)
    elif kind == "sphere":
        r.skip(20)
    elif kind == "capsule":
        r.skip(32)
    elif kind == "face":
        r.skip(12 * r.uint() + 4)
    elif kind == "manifold":
        r.skip(12 * r.uint())
        for _ in range(r.uint()):
            r.skip(8)
            r.skip(4 * r.uint())
    else:
        raise ValueError(kind)


def mesh(r, warband):
    flags, _material = r.uint(), r.tag()
    out = {"points": r.array("<f4", 3 * r.uint()).reshape(-1, 3).astype(float), "weights": {}}
    for _ in range(r.uint()):
        bone = r.uint()
        table = r.array([("point", "<u4"), ("weight", "<f4")], r.uint())
        out["weights"][bone] = (table["point"], table["weight"].astype(float))
    for _ in range(r.uint()):
        r.skip(4)
        r.skip(12 * r.uint())
        r.skip(12 * r.uint())
    stride = 36 if not warband else 41 if flags & TANGENTS else 28
    count = r.uint()
    vertices = r.array("u1", stride * count).reshape(count, stride)
    out["point"] = np.ascontiguousarray(vertices[:, :4]).view("<u4").ravel()
    out["faces"] = r.array("<u4", 3 * r.uint()).reshape(-1, 3)
    return out


def skeleton(r):
    bones = []
    for _ in range(r.uint()):
        parent, name = r.array("<i4", 1)[0], r.tag()
        r.skip(4)
        axes = r.array("<f4", 9).reshape(3, 3).astype(float)
        bones.append((name, int(parent), axes, r.array("<f4", 3).astype(float)))
    return bones


def animation(r):
    def keys(width):
        table = r.array([("time", "<i4"), ("value", "<f4", width)], r.uint())
        order = np.argsort(table["time"], kind="stable")
        return table["time"][order].astype(float), table["value"][order].astype(float)

    turns = [keys(4) for _ in range(r.uint())]
    return turns, keys(3)


def records(path):
    """Yields (section, name, contents) for the sections that matter here."""
    r, warband = Reader(path.read_bytes()), False
    while (section := r.tag().strip()) != "end":
        if section == "rfver":
            warband = r.uint() == 1
            continue
        for _ in range(r.uint()):
            name, value = r.tag(), None
            if section == "mesh":
                value = mesh(r, warband)
            elif section == "skeleton":
                value = skeleton(r)
            elif section == "skeleton_anim":
                value = animation(r)
            elif section == "texture":
                r.skip(4)
            elif section == "material":
                r.skip(4)
                for _ in range(6):
                    r.tag()
                r.skip(16)
            elif section == "shader":
                r.skip(8)
                r.tag()
                for _ in range(r.uint()):
                    r.tag()
                r.skip(16 * r.uint())
            elif section == "body":
                body(r)
            elif section == "physics_material":
                break
            else:
                raise ValueError(f"{path}: {section}")
            yield section, name.lower(), value
        if section == "physics_material":
            return


def load(game, wanted):
    """Finds records by (section, name)."""
    found = {}
    for path in sorted((game / "CommonRes").glob("*.brf")):
        for section, name, value in records(path):
            if (section, name) in wanted:
                found.setdefault((section, name), value)
    missing = wanted - found.keys()
    if missing:
        raise SystemExit(f"not found: {sorted(missing)}")
    return found


def sequence(game, request):
    """The clip of an action's variant, and the time in it."""
    lines = (game / "Modules/Native/actions.txt").read_text("cp1252").splitlines()
    rows = iter(line.split() for line in lines[1:] if line.strip())
    for head in rows:
        variants = [next(rows) for _ in range(int(head[-1]))]
        if head[0] == request["action"]:
            _seconds, clip, start, end = variants[request["variant"]][:4]
            return clip.lower(), float(start) + (float(end) - float(start)) * request["progress"]
    raise SystemExit(f"no action {request['action']}")


def turn(q, v):
    """Turns vectors by a unit quaternion (x, y, z, w)."""
    axis = 2 * np.cross(q[:3], v)
    return v + q[3] * axis + np.cross(q[:3], axis)


def product(a, b):
    """The quaternion that turns by b, then by a."""
    vector = a[3] * b[:3] + b[3] * a[:3] + np.cross(a[:3], b[:3])
    return np.append(vector, a[3] * b[3] - a[:3] @ b[:3])


def quaternion(axes):
    """Of a rotation given by its three axes. The eigenvector of Bar-Itzhack's matrix."""
    (a, b, c), (d, e, f), (g, h, i) = np.transpose(axes)
    k = np.array(
        [
            [a - e - i, b + d, c + g, h - f],
            [b + d, e - a - i, f + h, c - g],
            [c + g, f + h, i - a - e, d - b],
            [h - f, c - g, d - b, a + e + i],
        ]
    )
    return np.linalg.eigh(k)[1][:, -1]


def between(times, time):
    after = int(np.searchsorted(times, time, side="right"))
    first = max(after - 1, 0)
    second = min(max(after, 0), len(times) - 1)
    gap = times[second] - times[first]
    return first, second, (time - times[first]) / gap if gap > 0 and after > 0 else 0.0


def slerp(a, b, t):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
    if a @ b < 0:
        b = -b
    angle = np.arctan2(np.linalg.norm(b - a * (a @ b)), a @ b)
    if angle < 1e-9:
        return a
    return (np.sin((1 - t) * angle) * a + np.sin(t * angle) * b) / np.sin(angle)


def pose(bones, clip=None, time=0.0):
    """Turn and position of every bone in the model."""
    world = {}

    def place(i):
        if i in world:
            return world[i]
        _name, parent, axes, position = bones[i]
        rotation = quaternion(axes)
        if clip is not None and len(clip[0][i][0]):
            times, values = clip[0][i]
            first, second, t = between(times, time)
            rotation = slerp(values[first], values[second], t)
        if parent >= 0:
            q, p = place(parent)
            world[i] = product(q, rotation), p + turn(q, position)
        else:
            if clip is not None and len(clip[1][0]):
                times, values = clip[1]
                first, second, t = between(times, time)
                position = position + values[first] * (1 - t) + values[second] * t
            world[i] = rotation, position
        return world[i]

    return [place(i) for i in range(len(bones))]


def move(rest, posed, points):
    """Carries points along with a bone from the rest pose to another."""
    (q0, p0), (q1, p1) = rest, posed
    return p1 + turn(q1, turn(q0 * [-1, -1, -1, 1], points - p0))


def joints(game, requests):
    clips = [sequence(game, request) for request in requests]
    wanted = {("skeleton", SKELETON)} | {("skeleton_anim", clip) for clip, _ in clips}
    found = load(game, wanted)
    bones = found["skeleton", SKELETON]
    rest = pose(bones)
    out = []
    for clip, time in clips:
        posed = pose(bones, found["skeleton_anim", clip], time)
        rows = []
        for a, b in zip(rest, posed):
            # Where the origin and the unit vectors go gives the columns of the matrix.
            origin, *ends = move(a, b, np.vstack([np.zeros(3), np.eye(3)]))
            rows.append(np.column_stack([*(end - origin for end in ends), origin]).tolist())
        out.append({"clip": clip, "time": time, "joints": rows})
    return out


def skinned(part, data, bones, rest, posed):
    points = data["points"]
    if part.get("bone"):
        q, p = posed[[b[0] for b in bones].index(part["bone"])]
        points = p + turn(q, points)
    elif data["weights"]:
        moved, total = np.zeros_like(points), np.zeros(len(points))
        for bone, (index, weight) in data["weights"].items():
            np.add.at(moved, index, weight[:, None] * move(rest[bone], posed[bone], points[index]))
            np.add.at(total, index, weight)
        points = moved / total[:, None]
    return points[data["point"]]


def cover(mask, corners):
    """Marks pixels whose centre is inside a triangle, by the top-left rule."""
    (ax, ay), (bx, by), (cx, cy) = corners
    area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
    if area == 0:
        return
    if area < 0:
        bx, by, cx, cy = cx, cy, bx, by
    height, width = mask.shape
    left, right = max(int(min(ax, bx, cx)) - 1, 0), min(int(max(ax, bx, cx)) + 2, width)
    top, bottom = max(int(min(ay, by, cy)) - 1, 0), min(int(max(ay, by, cy)) + 2, height)
    if left >= right or top >= bottom:
        return
    x, y = np.meshgrid(np.arange(left, right) + 0.5, np.arange(top, bottom) + 0.5)
    inside = np.ones(x.shape, bool)
    for (x0, y0), (x1, y1) in [((ax, ay), (bx, by)), ((bx, by), (cx, cy)), ((cx, cy), (ax, ay))]:
        side = (x1 - x0) * (y - y0) - (y1 - y0) * (x - x0)
        top_left = (y0 == y1 and x1 > x0) or y1 < y0
        inside &= side >= 0 if top_left else side > 0
    mask[top:bottom, left:right] |= inside


def outline(game, request):
    from PIL import Image

    clip, time = sequence(game, request)
    parts = request["parts"]
    wanted = {("skeleton", SKELETON), ("skeleton_anim", clip)}
    found = load(game, wanted | {("mesh", part["mesh"].lower()) for part in parts})
    bones = found["skeleton", SKELETON]
    rest, posed = pose(bones), pose(bones, found["skeleton_anim", clip], time)

    width, height = request["size"]
    eye, target = np.array(request["eye"], float), np.array(request["target"], float)
    forward = (target - eye) / np.linalg.norm(target - eye)
    right = np.cross(forward, [0, 0, 1])
    right /= np.linalg.norm(right)
    up = np.cross(right, forward)
    scale = height / 2 / np.tan(np.radians(request["fov"]) / 2)

    mask = np.zeros((height, width), bool)
    for part in parts:
        data = found["mesh", part["mesh"].lower()]
        shapes = [data]
        if part.get("mirror"):
            shapes.append({**data, "points": data["points"] * [-1, 1, 1], "faces": data["faces"][:, ::-1]})
        for shape in shapes:
            view = skinned(part, shape, bones, rest, posed) - eye
            depth = view @ forward
            assert depth.min() > request["near"], "behind the near plane"
            screen = np.column_stack(
                [width / 2 + scale * (view @ right) / depth, height / 2 - scale * (view @ up) / depth]
            )
            for corners in screen[shape["faces"]]:
                # Seen from behind, counter-clockwise faces turn clockwise and are not drawn.
                (ax, ay), (bx, by), (cx, cy) = corners
                if (bx - ax) * (cy - ay) - (by - ay) * (cx - ax) < 0:
                    cover(mask, corners)

    out = {"covered": int(mask.sum()), "pictures": []}
    for path in request["pictures"]:
        picture = np.asarray(Image.open(path))[..., :3]
        drawn = (picture != request["background"]).any(axis=2)
        out["pictures"].append({"covered": int(drawn.sum()), "different": int((drawn != mask).sum())})
    return out


if __name__ == "__main__":
    command, root = sys.argv[1:]
    json.dump({"joints": joints, "outline": outline}[command](Path(root), json.load(sys.stdin)), sys.stdout)
