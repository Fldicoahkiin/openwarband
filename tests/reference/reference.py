#!/usr/bin/env python3
"""Works out from the game's files what a picture should be, without this repository's code.

The archive layout comes from the published template
https://github.com/Swyter/mab-tools/blob/master/mab_brf_file.bt. Everything is computed in double
precision, rotations by turning vectors with quaternions instead of by multiplying matrices.

    reference.py COMMAND GAME < request.json > answer.json

    joints      joint matrices of an action at some progress
    outline     pixels that a figure covers, compared with pictures
    shadow      pixels of the ground in a figure's shadow, compared with pictures
    motion      movement of each pixel of a figure between two moments, compared with an image
    cascades    ranges of shadow cascades, and whether they hold what the camera sees
    highlight   light that a surface reflects by the Cook-Torrance model
    materials   energy of classic highlights and of what they were converted to

Each command's function says what its request holds.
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


class View:
    """A camera with Z up: eye, target, fov in degrees, size."""

    def __init__(self, request, size):
        self.width, self.height = size
        self.eye, target = np.array(request["eye"], float), np.array(request["target"], float)
        self.forward = (target - self.eye) / np.linalg.norm(target - self.eye)
        self.right = np.cross(self.forward, [0, 0, 1])
        self.right /= np.linalg.norm(self.right)
        self.up = np.cross(self.right, self.forward)
        self.scale = self.height / 2 / np.tan(np.radians(request["fov"]) / 2)

    def project(self, points):
        """Pixels right and down, and distance along the view."""
        view = points - self.eye
        depth = view @ self.forward
        x = self.width / 2 + self.scale * (view @ self.right) / depth
        y = self.height / 2 - self.scale * (view @ self.up) / depth
        return np.column_stack([x, y]), depth


def figure(game, request, moments):
    """Faces of a figure's parts, with their corners in the world at each moment."""
    parts = request["parts"]
    clip, _ = sequence(game, moments[0])
    wanted = {("skeleton", SKELETON), ("skeleton_anim", clip)}
    found = load(game, wanted | {("mesh", part["mesh"].lower()) for part in parts})
    bones = found["skeleton", SKELETON]
    rest = pose(bones)
    poses = [pose(bones, found["skeleton_anim", clip], sequence(game, m)[1]) for m in moments]
    for part in parts:
        data = found["mesh", part["mesh"].lower()]
        shapes = [data]
        if part.get("mirror"):
            mirrored = {"points": data["points"] * [-1, 1, 1], "faces": data["faces"][:, ::-1]}
            shapes.append({**data, **mirrored})
        for shape in shapes:
            yield shape["faces"], [skinned(part, shape, bones, rest, posed) for posed in poses]


def front(corners):
    """Seen from behind, counter-clockwise faces turn clockwise and are not drawn."""
    (ax, ay), (bx, by), (cx, cy) = corners
    return (bx - ax) * (cy - ay) - (by - ay) * (cx - ax) < 0


def silhouette(view, near, faces_and_points):
    mask = np.zeros((view.height, view.width), bool)
    for faces, points in faces_and_points:
        screen, depth = view.project(points)
        assert depth.min() > near, "behind the near plane"
        for corners in screen[faces]:
            if front(corners):
                cover(mask, corners)
    return mask


def picture(path):
    from PIL import Image

    return np.asarray(Image.open(path))[..., :3]


def outline(game, request):
    """size, camera {eye, target, fov, near}, action, variant, progress, parts, pictures, background"""
    view = View(request["camera"], request["size"])
    shapes = [(faces, points) for faces, (points,) in figure(game, request, [request])]
    mask = silhouette(view, request["camera"]["near"], shapes)
    out = {"covered": int(mask.sum()), "pictures": []}
    for path in request["pictures"]:
        drawn = (picture(path) != request["background"]).any(axis=2)
        out["pictures"].append({"covered": int(drawn.sum()), "different": int((drawn != mask).sum())})
    return out


def distance_to_edge(pixels, mask):
    """How many pixels away from the edge of the mask the farthest of the pixels lies."""
    near = np.zeros_like(mask)
    near[:, 1:] |= mask[:, 1:] != mask[:, :-1]
    near[1:] |= mask[1:] != mask[:-1]
    near[:, :-1] |= near[:, 1:]
    near[:-1] |= near[1:]
    distance = 1
    while (pixels & ~near).any():
        grown = near.copy()
        grown[1:] |= near[:-1]
        grown[:-1] |= near[1:]
        near = grown.copy()
        near[:, 1:] |= grown[:, :-1]
        near[:, :-1] |= grown[:, 1:]
        distance += 1
    return distance


def shadow(game, request):
    """As for outline, with towards: the direction to the light. The ground is at height 0, lit by
    nothing but this light."""
    view = View(request["camera"], request["size"])
    towards = np.array(request["towards"], float)
    shapes = [(faces, points) for faces, (points,) in figure(game, request, [request])]
    body = silhouette(view, request["camera"]["near"], shapes)
    dark = np.zeros_like(body)
    for faces, points in shapes:
        # Along the light onto the ground. What is under the ground casts nothing on it.
        fallen = points - towards * (np.maximum(points[:, 2:], 0) / towards[2])
        fallen[:, 2] = 0
        for corners in view.project(fallen)[0][faces]:
            cover(dark, corners)
    dark &= ~body
    out = {"shadow": int(dark.sum()), "pictures": []}
    for path in request["pictures"]:
        color = picture(path)[..., 0] / 255
        light = np.where(color <= 0.04045, color / 12.92, ((color + 0.055) / 1.055) ** 2.4)
        lit = np.median(light[~body & ~dark])
        drawn = (light < lit / 2) & ~body
        different = drawn != dark
        out["pictures"].append({
            "shadow": int(drawn.sum()),
            "different": int(different.sum()),
            "farthest": distance_to_edge(different, dark),
        })
    return out


def motion(game, request):
    """size, now and before {eye, target, fov, near, action, variant, progress}, parts, shift: by
    how much the picture is moved right and down, in pixels, and image: a file of two half floats for
    each pixel, the movement right and down in shares of the size."""
    now, before = request["now"], request["before"]
    size = request["size"]
    view, view_before = View(now, size), View(before, size)
    nearest = np.full((view.height, view.width), np.inf)
    expected = np.zeros((view.height, view.width, 2))
    for faces, (points, old) in figure(game, request, [now, before]):
        screen, depth = view.project(points)
        screen = screen + request["shift"]
        old = view_before.project(old)
        for face in faces:
            corners = screen[face]
            if not front(corners):
                continue
            low = np.maximum(np.floor(corners.min(0)).astype(int) - 1, 0)
            high = np.minimum(np.ceil(corners.max(0)).astype(int) + 1, [view.width, view.height])
            if (low >= high).any():
                continue
            mask = np.zeros((high[1] - low[1], high[0] - low[0]), bool)
            cover(mask, corners - low)
            y, x = np.nonzero(mask)
            if not len(x):
                continue
            at = np.column_stack([x, y]) + low + 0.5
            # Shares of the corners on the image, and from them on the surface itself.
            (a, b, c), ab, ac = corners, corners[1] - corners[0], corners[2] - corners[0]
            area = ab[0] * ac[1] - ab[1] * ac[0]
            v = ((at - a) @ [ac[1], -ac[0]]) / area
            w = ((at - a) @ [-ab[1], ab[0]]) / area
            flat = np.column_stack([1 - v - w, v, w]) / depth[face]
            distance = 1 / flat.sum(1)
            share = flat * distance[:, None]
            # Where the same point of the surface was: homogeneous coordinates blend linearly.
            weights = share * old[1][face]
            place = weights @ old[0][face] / weights.sum(1)[:, None]
            row, column = y + low[1], x + low[0]
            closer = distance < nearest[row, column]
            row, column = row[closer], column[closer]
            nearest[row, column] = distance[closer]
            expected[row, column] = (at - request["shift"] - place)[closer]
    image = np.fromfile(request["image"], "<f2").reshape(view.height, view.width, 2)
    covered = np.isfinite(nearest)
    gap = np.linalg.norm(image[covered] * size - expected[covered], axis=1)
    return {
        "covered": int(covered.sum()),
        "largest_movement": float(np.linalg.norm(expected[covered], axis=1).max()),
        "mean_error": float(gap.mean()),
        "share_over_a_tenth": float((gap > 0.1).mean()),
    }


def cascades(_game, request):
    """distance, split, resolution, towards, points in the world, and views: each a camera
    {position, right, up, forward, edges: [left, right, bottom, top], near} with its cascades
    {start, end, texel, view_projection by columns}."""
    towards = np.array(request["towards"], float)
    towards /= np.linalg.norm(towards)
    out = {"ends": 0.0, "outside": -np.inf, "turned": 0.0, "crawl": 0.0, "moved": np.inf}
    places = []
    for view in request["views"]:
        near, count = view["near"], len(view["cascades"])
        left, right, bottom, top = np.array(view["edges"]) / near
        axes = np.array([view["right"], view["up"], view["forward"]])
        start = near
        place = []
        for i, cascade in enumerate(view["cascades"], 1):
            # Zhang et al., "Parallel-Split Shadow Maps for Large-scale Virtual Environments".
            ratio = near * (request["distance"] / near) ** (i / count)
            even = near + (request["distance"] - near) * i / count
            end = request["split"] * ratio + (1 - request["split"]) * even
            out["ends"] = max(out["ends"], abs(cascade["start"] / start - 1), abs(cascade["end"] / end - 1))
            matrix = np.array(cascade["view_projection"]).reshape(4, 4).T
            corners = [
                np.array(view["position"]) + np.array([x, y, 1]) * depth @ axes
                for depth in (start, end)
                for x in (left, right)
                for y in (bottom, top)
            ]
            clip = np.column_stack([corners, np.ones(8)]) @ matrix.T
            # Texels by which a corner sticks out of the map, and depth outside of 0 to 1.
            half = request["resolution"] / 2
            out["outside"] = max(out["outside"], (np.abs(clip[:, :2]).max() - 1) * half)
            assert ((clip[:, 2] >= 0) & (clip[:, 2] <= 1)).all(), "a corner is beyond the map's depth"
            # Moving along the light changes the depth and nothing else.
            out["turned"] = max(out["turned"], np.abs(matrix[:2, :3] @ towards).max())
            out["texel"] = max(
                out.get("texel", 0), abs(np.linalg.norm(matrix[0, :3]) * half * cascade["texel"] - 1)
            )
            points = np.column_stack([request["points"], np.ones(len(request["points"]))])
            place.append((points @ matrix.T)[:, :2] * half)
            start = end
        places.append(place)
    # From view to view, points may move over a map by whole texels only.
    for place in places[1:]:
        shift = np.array(place) - np.array(places[0])
        out["crawl"] = max(out["crawl"], np.abs(shift - np.round(shift)).max())
        # How far each map did move, for a sign that there was something to test.
        out["moved"] = min(out["moved"], np.abs(shift).max(axis=(1, 2)).min())
    return out


def reflected(normal, eye, light, reflectance, roughness):
    """Cook-Torrance with GGX, height-correlated Smith masking and Schlick's Fresnel term, from the
    papers: Walter et al. 2007, Heitz 2014, Schlick 1994. Directions may be arrays."""
    alpha = roughness**2
    half = eye + light
    half = half / np.linalg.norm(half, axis=-1, keepdims=True)
    cos_h, cos_l, cos_v = half @ normal, light @ normal, eye @ normal
    tangent_h = np.sqrt(np.maximum(1 - cos_h**2, 0)) / cos_h
    distribution = alpha**2 / (np.pi * cos_h**4 * (alpha**2 + tangent_h**2) ** 2)

    def shadowing(cosine):
        return (np.sqrt(1 + alpha**2 * (1 / cosine**2 - 1)) - 1) / 2

    masking = 1 / (1 + shadowing(cos_l) + shadowing(cos_v))
    fresnel = reflectance + (1 - reflectance) * (1 - (half * eye).sum(-1)) ** 5
    return distribution * masking * fresnel / (4 * cos_l * cos_v), fresnel


def highlight(_game, request):
    """A list of normal, eye, light, reflectance, roughness and albedo. Answers with the radiance for
    an irradiance of pi on a surface facing the light."""
    out = []
    for item in request:
        normal, eye, light = (np.array(item[k], float) for k in ("normal", "eye", "light"))
        normal, eye, light = (v / np.linalg.norm(v) for v in (normal, eye, light))
        value, fresnel = reflected(normal, eye, light, item["reflectance"], item["roughness"])
        diffuse = item["albedo"] * (1 - fresnel) / np.pi
        out.append(float((value + diffuse) * (light @ normal) * np.pi))
    return out


def materials(_game, request):
    """A list of exponent, color, reflectance and roughness. Answers with the largest differences: of
    the energy sent back to an eye straight above, and of the peak of the distributions."""
    # Directions of the light over the hemisphere, with the solid angle of each.
    steps = 4000
    angle = (np.arange(steps) + 0.5) / steps * np.pi / 2
    light = np.column_stack([np.sin(angle), np.zeros(steps), np.cos(angle)])
    solid = 2 * np.pi * np.sin(angle) * (np.pi / 2 / steps)
    up = np.array([0.0, 0.0, 1.0])
    energy, peak = [], []
    for item in request:
        color, reflectance = max(item["color"]), max(item["reflectance"])
        # The classic model adds color * cos^exponent to albedo * cos, for light whose irradiance
        # is pi. Its cosine is that of the half vector, at half the light's angle.
        classic = color / np.pi * (np.cos(angle / 2) ** item["exponent"] * solid).sum()
        # Schlick's rise towards grazing angles comes on top of what the classic model describes.
        value, _ = reflected(up, up, light, 1.0, item["roughness"])
        energy.append(reflectance * (value * light[:, 2] * solid).sum() / classic - 1)
        ggx = 1 / (np.pi * item["roughness"] ** 4)
        peak.append(ggx / ((item["exponent"] + 2) / (2 * np.pi)) - 1)
    return {"count": len(request), "energy": np.abs(energy).max(), "peak": np.abs(peak).max()}


COMMANDS = [joints, outline, shadow, motion, cascades, highlight, materials]

if __name__ == "__main__":
    command, root = sys.argv[1:]
    run = {function.__name__: function for function in COMMANDS}[command]
    json.dump(run(Path(root), json.load(sys.stdin)), sys.stdout)
