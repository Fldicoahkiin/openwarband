"""Works out a binary FBX file of version 7 from descriptions of the format, with nothing but numpy.

python -I fbx.py <file>

Writes a line of JSON and then 32-bit floats, in the engine's axes and in metres: X to a figure's
right, Y ahead, Z up. Takes the file's axes for Y up and Z ahead, and scale for something that is
handed on to the children.
"""

import json
import struct
import sys
import zlib

import numpy as np

SECOND = 46186158000
AXES = np.array([[-1.0, 0, 0], [0, 0, 1], [0, 1, 0]])


def parse(data, at, end, wide):
    """The nodes between two places: name, properties and children."""
    size = 25 if wide else 13
    while at < end:
        after, count, length = struct.unpack_from("<QQQ" if wide else "<III", data, at)
        if after == 0:
            return
        letters = data[at + size - 1]
        name = data[at + size : at + size + letters].decode()
        p = start = at + size + letters
        properties = []
        for _ in range(count):
            kind = chr(data[p])
            p += 1
            if kind in "YCIFDL":
                form = "<" + {"Y": "h", "C": "?", "I": "i", "F": "f", "D": "d", "L": "q"}[kind]
                properties.append(struct.unpack_from(form, data, p)[0])
                p += struct.calcsize(form)
            elif kind in "SR":
                n = struct.unpack_from("<I", data, p)[0]
                properties.append(data[p + 4 : p + 4 + n])
                p += 4 + n
            else:
                n, packed, stored = struct.unpack_from("<III", data, p)
                raw = data[p + 12 : p + 12 + stored]
                kind = {"f": "<f4", "d": "<f8", "i": "<i4", "l": "<i8", "b": "u1"}[kind]
                properties.append(np.frombuffer(zlib.decompress(raw) if packed else raw, kind, n))
                p += 12 + stored
        yield name, properties, list(parse(data, start + length, after, wide))
        at = after


def child(node, name):
    return next((c for c in node[2] if c[0] == name), None)


def numbers(node, name):
    found = child(node, name)
    return found[1][0] if found else None


class Scene:
    def __init__(self, path):
        data = open(path, "rb").read()
        version = struct.unpack_from("<I", data, 23)[0]
        top = {n[0]: n for n in parse(data, 27, len(data), version >= 7500)}
        self.objects = {n[1][0]: n for n in top["Objects"][2]}
        self.above, self.below = {}, {}
        for _, (kind, source, target, *name), _ in top["Connections"][2]:
            name = name[0].decode() if name else None
            self.above.setdefault(source, []).append((target, name))
            self.below.setdefault(target, []).append((source, name))
        settings = child(top["GlobalSettings"], "Properties70")
        unit = [p[1][4] for p in settings[2] if p[1][0] == b"UnitScaleFactor"]
        self.scale = (unit[0] if unit else 1.0) / 100
        self.models = [i for i, n in self.objects.items() if n[0] == "Model"]

    def under(self, target, kind, name=None):
        return [
            s
            for s, n in self.below.get(target, [])
            if s in self.objects and self.objects[s][0] == kind and (name is None or n == name)
        ]

    def property(self, index, name, default):
        found = child(self.objects[index], "Properties70")
        for p in found[2] if found else []:
            if p[1][0] == name.encode():
                return np.array(p[1][4:7], "f8")
        return np.array(default, "f8")


def euler(angles, order="XYZ"):
    """The rotation by angles in degrees, the first axis of the order first."""
    x, y, z = np.radians(angles)
    c, s = np.cos, np.sin
    turns = {
        "X": np.array([[1, 0, 0], [0, c(x), -s(x)], [0, s(x), c(x)]]),
        "Y": np.array([[c(y), 0, s(y)], [0, 1, 0], [-s(y), 0, c(y)]]),
        "Z": np.array([[c(z), -s(z), 0], [s(z), c(z), 0], [0, 0, 1]]),
    }
    return turns[order[2]] @ turns[order[1]] @ turns[order[0]]


def curve(scene, index, time):
    node = scene.objects[index]
    times = numbers(node, "KeyTime")
    values = numbers(node, "KeyValueFloat").astype("f8")
    ticks = time * SECOND
    if ticks <= times[0]:
        return values[0]
    if ticks >= times[-1]:
        return values[-1]
    n = int(np.searchsorted(times, ticks, "right")) - 1
    # Runs of keys share their flags and tangents.
    runs = np.cumsum(numbers(node, "KeyAttrRefCount"))
    run = int(np.searchsorted(runs, n, "right"))
    flags = int(numbers(node, "KeyAttrFlags")[run])
    tangents = numbers(node, "KeyAttrDataFloat")[run * 4 : run * 4 + 4]
    length = (times[n + 1] - times[n]) / SECOND
    t = (ticks - times[n]) / SECOND / length
    if flags & 2:
        return values[n + 1] if flags & 0x100 else values[n]
    if flags & 4:
        return values[n] + (values[n + 1] - values[n]) * t
    assert not flags & 0x3000000, "tangents with weights"
    if flags & 0x100:
        # Automatic tangents: through each key along the line between its neighbours. What happens
        # at the first and the last key is not described, so no time in the answer is next to one.
        assert 0 < n < len(times) - 2
        slope = lambda k: (values[k + 1] - values[k - 1]) / (times[k + 1] - times[k - 1]) * SECOND
        out, into = slope(n) * length, slope(n + 1) * length
    else:
        out, into = float(tangents[0]) * length, float(tangents[1]) * length
    return (
        (2 * t**3 - 3 * t**2 + 1) * values[n]
        + (t**3 - 2 * t**2 + t) * out
        + (3 * t**2 - 2 * t**3) * values[n + 1]
        + (t**3 - t**2) * into
    )


def pose(scene, stack, time):
    """The matrix of each model."""
    moved = {}
    kinds = set()
    if stack is not None:
        for layer in scene.under(stack, "AnimationLayer"):
            for node in scene.under(layer, "AnimationCurveNode"):
                for target, name in scene.above[node]:
                    if name and target in scene.objects and scene.objects[target][0] == "Model":
                        for source, axis in scene.below.get(node, []):
                            if axis and axis.startswith("d|"):
                                moved.setdefault((target, name), {})["XYZ".index(axis[2])] = source
                                kinds.add(name)
    world = {}

    def value(index, name, default):
        out = scene.property(index, name, default)
        for axis, source in moved.get((index, name), {}).items():
            out[axis] = curve(scene, source, time)
        return out

    def place(index, parent):
        zero = [0, 0, 0]
        get = lambda name: scene.property(index, name, zero)
        order = ["XYZ", "XZY", "YZX", "YXZ", "ZXY", "ZYX"][int(get("RotationOrder")[0]) if len(get("RotationOrder")) else 0]
        active = scene.property(index, "RotationActive", [0])[0]
        turn = value(index, "Lcl Rotation", zero)
        if active:
            turn = euler(get("PreRotation")) @ euler(turn, order) @ euler(get("PostRotation")).T
        else:
            turn = euler(turn)
        scale = np.diag(value(index, "Lcl Scaling", [1, 1, 1]))
        pivot, other = get("RotationPivot"), get("ScalingPivot")
        inside = -pivot + get("ScalingOffset") + other - scale @ other
        local = np.eye(4)
        local[:3, :3] = turn @ scale
        local[:3, 3] = value(index, "Lcl Translation", zero) + get("RotationOffset") + pivot + turn @ inside
        world[index] = parent @ local
        for below in scene.under(index, "Model"):
            place(below, world[index])

    for index in scene.under(0, "Model"):
        place(index, np.eye(4))
    return world


def layer(mesh, kind, data, indices):
    """One value for each corner of each polygon."""
    found = child(mesh, kind)
    if not found:
        return None
    width = {"Normals": 3, "UV": 2}[data]
    values = numbers(found, data).reshape(-1, width)
    if child(found, "ReferenceInformationType")[1][0] == b"IndexToDirect":
        values = values[numbers(found, indices)]
    mapping = child(found, "MappingInformationType")[1][0]
    if mapping in (b"ByVertice", b"ByVertex"):
        corners = numbers(mesh, "PolygonVertexIndex")
        values = values[np.where(corners < 0, ~corners, corners)]
    return values


def surfaces(scene, world):
    """For each mesh: position, normal and texture coordinates of every corner of its polygons."""
    for index in scene.models:
        for geometry in scene.under(index, "Geometry"):
            mesh = scene.objects[geometry]
            points = numbers(mesh, "Vertices").reshape(-1, 3).astype("f8")
            corners = numbers(mesh, "PolygonVertexIndex")
            triangles = len(corners) - 2 * int((corners < 0).sum())
            corners = np.where(corners < 0, ~corners, corners)
            normals = layer(mesh, "LayerElementNormal", "Normals", "NormalsIndex").astype("f8")
            uvs = layer(mesh, "LayerElementUV", "UV", "UVIndex")
            blend = np.zeros((len(points), 4, 4))
            total = np.zeros(len(points))
            for skin in scene.under(geometry, "Deformer"):
                for cluster in scene.under(skin, "Deformer"):
                    bones = scene.under(cluster, "Model")
                    held = numbers(scene.objects[cluster], "Indexes")
                    if held is None or not bones:
                        continue
                    weights = numbers(scene.objects[cluster], "Weights")
                    bind = numbers(scene.objects[cluster], "Transform").reshape(4, 4).T
                    np.add.at(blend, held, weights[:, None, None] * (world[bones[0]] @ bind))
                    np.add.at(total, held, weights)
            free = total == 0
            blend[free] = world[index]
            total[free] = 1
            blend /= total[:, None, None]
            points = (np.einsum("nij,nj->ni", blend[:, :3, :3], points) + blend[:, :3, 3])[corners]
            inverse = np.linalg.inv(blend[:, :3, :3]).transpose(0, 2, 1)[corners]
            normals = np.einsum("nij,nj->ni", inverse, normals)
            normals /= np.linalg.norm(normals, axis=1, keepdims=True)
            uvs = np.stack([uvs[:, 0], 1 - uvs[:, 1]], 1)
            rows = np.concatenate([points @ AXES.T * scene.scale, normals @ AXES.T, uvs], 1)
            name = mesh[1][1].split(b"\0")[0].decode()
            # Most polygons share their corners.
            yield name, triangles, np.unique(rows.astype("<f4"), axis=0)


def main():
    scene = Scene(sys.argv[1])
    out, size = [], 0

    def put(values):
        nonlocal size
        values = np.asarray(values, "<f4").ravel()
        out.append(values.tobytes())
        size += len(values)
        return [size - len(values), len(values)]

    turned = np.eye(4)
    turned[:3, :3] = AXES
    name = lambda index: scene.objects[index][1][1].split(b"\0")[0].decode()
    answer = {"names": [name(index) for index in scene.models], "clips": [], "poses": [], "meshes": []}
    stacks = [i for i, n in scene.objects.items() if n[0] == "AnimationStack"]
    for number, stack in enumerate(stacks):
        begin = scene.property(stack, "LocalStart", [0])[0] / SECOND
        end = scene.property(stack, "LocalStop", [0])[0] / SECOND
        answer["clips"].append([name(stack), begin, end])
        for part in (0.0, 0.213, 0.5, 0.837, 1.0):
            time = float(np.float32(begin + (end - begin) * part))
            world = pose(scene, stack, time)
            matrices = []
            for index in scene.models:
                m = turned @ world[index] @ turned.T
                m[:3, 3] *= scene.scale
                matrices.append(m[:3])
            answer["poses"].append({"clip": name(stack), "time": time, "nodes": put(matrices)})
            if number == len(stacks) - 1 and part == 0.213:
                for mesh, triangles, rows in surfaces(scene, world):
                    answer["meshes"].append([mesh, triangles, put(rows)])
    sys.stdout.buffer.write(json.dumps(answer).encode() + b"\n" + b"".join(out))


main()
