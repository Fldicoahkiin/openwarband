"""Works out a GLB file from the glTF 2.0 specification, with nothing but numpy.

python -I gltf.py <file> [<unpacked>]

Writes a line of JSON and then 32-bit floats, in the engine's axes: X to a figure's right, Y ahead,
Z up. Knows no Draco and no meshopt: what they hold comes from the second file, and is missing from
the answer without it.
"""

import json
import struct
import sys

import numpy as np

# From glTF, where figures face +Z and Y is up.
AXES = np.array([[-1.0, 0, 0], [0, 0, 1], [0, 1, 0]])
TYPES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


class Packed(Exception):
    pass


class File:
    def __init__(self, path, unpacked=None):
        data = open(path, "rb").read()
        assert data[:4] == b"glTF"
        length = struct.unpack_from("<I", data, 12)[0]
        self.root = json.loads(data[20 : 20 + length])
        self.binary = data[28 + length :]
        self.views, self.draco = {}, {}
        if unpacked:
            data = open(unpacked, "rb").read()
            end = data.index(b"\n")
            places = json.loads(data[:end])
            part = lambda place: data[end + 1 + place[0] : end + 1 + place[0] + place[1]]
            self.views = {int(k): part(v) for k, v in places["views"].items()}
            self.draco = {
                int(k): {name: (part(v[0]), v[1], v[2]) for name, v in parts.items()}
                for k, parts in places["draco"].items()
            }

    def view(self, index):
        view = self.root["bufferViews"][index]
        if "extensions" in view:
            if index not in self.views:
                raise Packed
            return self.views[index], view.get("byteStride")
        start = view.get("byteOffset", 0)
        return self.binary[start : start + view["byteLength"]], view.get("byteStride")

    def attribute(self, primitive, name):
        """The values of an attribute, from Draco if it is there."""
        accessor = self.root["accessors"][primitive["attributes"][name]]
        packed = primitive.get("extensions", {}).get("KHR_draco_mesh_compression")
        if not packed or name not in packed["attributes"]:
            return self.accessor(primitive["attributes"][name])
        if packed["bufferView"] not in self.draco:
            raise Packed
        data, kind, width = self.draco[packed["bufferView"]][str(packed["attributes"][name])]
        values = np.frombuffer(data, kind).reshape(-1, width).astype("f8")
        if accessor.get("normalized"):
            values = np.maximum(values / np.iinfo(TYPES[accessor["componentType"]]).max, -1)
        return values

    def corners(self, primitive):
        """The vertex of each corner of each triangle."""
        packed = primitive.get("extensions", {}).get("KHR_draco_mesh_compression")
        if packed:
            if packed["bufferView"] not in self.draco:
                raise Packed
            data, kind, _ = self.draco[packed["bufferView"]]["indices"]
            return np.frombuffer(data, kind).astype(int)
        if "indices" in primitive:
            return self.accessor(primitive["indices"])[:, 0].astype(int)
        return np.arange(self.root["accessors"][primitive["attributes"]["POSITION"]]["count"])

    def accessor(self, index):
        a = self.root["accessors"][index]
        kind = np.dtype(TYPES[a["componentType"]])
        width = WIDTHS[a["type"]]
        data, stride = self.view(a["bufferView"])
        stride = stride or kind.itemsize * width
        raw = np.lib.stride_tricks.as_strided(
            np.frombuffer(data, "u1", offset=a.get("byteOffset", 0)),
            (a["count"], kind.itemsize * width),
            (stride, 1),
        )
        values = np.frombuffer(raw.tobytes(), kind).reshape(a["count"], width).astype("f8")
        if a.get("normalized"):
            values = np.maximum(values / np.iinfo(kind).max, -1)
        return values


def rotation(q):
    x, y, z, w = np.asarray(q, "f8") / np.linalg.norm(q)
    return np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    )


def slerp(a, b, t):
    d = np.dot(a, b)
    if d < 0:
        b, d = -b, -d
    angle = np.arccos(min(d, 1))
    if angle < 1e-6:
        return a + (b - a) * t
    return (np.sin((1 - t) * angle) * a + np.sin(t * angle) * b) / np.sin(angle)


def sample(times, values, mode, time, turning):
    cubic = mode == "CUBICSPLINE"
    if cubic:
        values = values.reshape(len(times), 3, -1)
    at = lambda n: values[n, 1] if cubic else values[n]
    if time <= times[0]:
        return at(0)
    if time >= times[-1]:
        return at(-1)
    n = int(np.searchsorted(times, time, "right")) - 1
    length = times[n + 1] - times[n]
    t = (time - times[n]) / length
    if mode == "STEP":
        return at(n)
    if cubic:
        value = (
            (2 * t**3 - 3 * t**2 + 1) * values[n, 1]
            + length * (t**3 - 2 * t**2 + t) * values[n, 2]
            + (3 * t**2 - 2 * t**3) * values[n + 1, 1]
            + length * (t**3 - t**2) * values[n + 1, 0]
        )
        return value / np.linalg.norm(value) if turning else value
    return slerp(at(n), at(n + 1), t) if turning else at(n) + (at(n + 1) - at(n)) * t


def pose(file, clip, time):
    """The matrix of each node, and the weights of its morph targets."""
    nodes = file.root["nodes"]
    parts = [
        {
            "translation": np.array(n.get("translation", [0, 0, 0]), "f8"),
            "rotation": np.array(n.get("rotation", [0, 0, 0, 1]), "f8"),
            "scale": np.array(n.get("scale", [1, 1, 1]), "f8"),
        }
        for n in nodes
    ]
    weights = {}
    moved = set()
    if clip is not None:
        for channel in clip["channels"]:
            sampler = clip["samplers"][channel["sampler"]]
            node, path = channel["target"]["node"], channel["target"]["path"]
            times = file.accessor(sampler["input"])[:, 0]
            values = file.accessor(sampler["output"])
            mode = sampler.get("interpolation", "LINEAR")
            if path == "weights":
                rows = len(times) * (3 if mode == "CUBICSPLINE" else 1)
                weights[node] = sample(times, values.reshape(rows, -1), mode, time, False)
            else:
                parts[node][path] = sample(times, values, mode, time, path == "rotation")
                moved.add(node)
    world = [None] * len(nodes)

    def place(n, parent):
        if "matrix" in nodes[n] and n not in moved:
            local = np.array(nodes[n]["matrix"], "f8").reshape(4, 4).T
        else:
            local = np.eye(4)
            local[:3, :3] = rotation(parts[n]["rotation"]) * parts[n]["scale"]
            local[:3, 3] = parts[n]["translation"]
        world[n] = parent @ local
        for child in nodes[n].get("children", []):
            place(child, world[n])

    children = {c for n in nodes for c in n.get("children", [])}
    for n in range(len(nodes)):
        if n not in children:
            place(n, np.eye(4))
    return world, weights


def corners(file, world, weights, node):
    """Position and normal of every corner of every triangle, for each set of vertices."""
    mesh = file.root["meshes"][node["mesh"]]
    index = file.root["nodes"].index(node)
    weight = weights.get(index, node.get("weights", mesh.get("weights", [])))
    groups = []
    for primitive in mesh["primitives"]:
        packed = "KHR_draco_mesh_compression" in primitive.get("extensions", {})
        key = None if packed else (primitive["attributes"], primitive.get("targets"))
        same = [g for g in groups if key is not None and g[0] == key]
        if same:
            same[0][1].append(primitive)
        else:
            groups.append((key, [primitive]))
    for _, primitives in groups:
        try:
            yield corners_of(file, world, weight, node, index, primitives)
        except Packed:
            yield None


def corners_of(file, world, weight, node, index, primitives):
    first = primitives[0]
    attributes = first["attributes"]
    points = rest = file.attribute(first, "POSITION")[:, :3]
    normals = file.attribute(first, "NORMAL")[:, :3] if "NORMAL" in attributes else None
    for target, w in zip(first.get("targets", []), weight):
        if "POSITION" in target:
            points = points + w * file.accessor(target["POSITION"])[:, :3]
        if "NORMAL" in target and normals is not None:
            normals = normals + w * file.accessor(target["NORMAL"])[:, :3]
    order = np.concatenate([file.corners(p) for p in primitives])
    if normals is None:
        # The rest shape decides: the deformed one would turn the flat normals twice.
        rest = rest[order].reshape(-1, 3, 3)
        flat = np.cross(rest[:, 1] - rest[:, 0], rest[:, 2] - rest[:, 0])
        flat /= np.maximum(np.linalg.norm(flat, axis=1, keepdims=True), 1e-30)
        normals = np.repeat(flat, 3, axis=0)
    else:
        normals = normals[order]
    points = points[order]
    if "skin" in node:
        skin = file.root["skins"][node["skin"]]
        count = len(skin["joints"])
        binds = file.accessor(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        matrices = np.array([world[j] @ binds[n] for n, j in enumerate(skin["joints"])])
        blend = np.zeros((len(order), 4, 4))
        total = np.zeros(len(order))
        n = 0
        while f"JOINTS_{n}" in attributes:
            joints = file.attribute(first, f"JOINTS_{n}").astype(int)[order]
            shares = file.attribute(first, f"WEIGHTS_{n}")[order]
            # A joint that does not exist is allowed where its weight is zero.
            joints[shares == 0] = 0
            assert joints.max() < count
            for k in range(4):
                blend += shares[:, k, None, None] * matrices[joints[:, k]]
                total += shares[:, k]
            n += 1
        blend /= total[:, None, None]
    else:
        blend = np.broadcast_to(world[index], (len(order), 4, 4))
    points = np.einsum("nij,nj->ni", blend[:, :3, :3], points) + blend[:, :3, 3]
    inverse = np.linalg.inv(blend[:, :3, :3]).transpose(0, 2, 1)
    normals = np.einsum("nij,nj->ni", inverse, normals)
    normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-30)
    return points @ AXES.T, normals @ AXES.T


def main():
    file = File(*sys.argv[1:])
    out = []
    size = 0

    def put(values):
        nonlocal size
        values = np.asarray(values, "<f4").ravel()
        out.append(values.tobytes())
        size += len(values)
        return [size - len(values), len(values)]

    turned = np.eye(4)
    turned[:3, :3] = AXES
    answer = {"poses": [], "placements": []}
    clips = file.root.get("animations", [])
    for number, clip in enumerate(clips):
        try:
            for sampler in clip["samplers"]:
                file.accessor(sampler["input"]), file.accessor(sampler["output"])
        except Packed:
            clips = []
            break
    for number, clip in enumerate(clips or [None]):
        start = end = 0.0
        if clip:
            keys = [file.accessor(s["input"]) for s in clip["samplers"]]
            start, end = min(k[0, 0] for k in keys), max(k[-1, 0] for k in keys)
        for part in (0.0, 0.21, 0.5, 0.83, 1.0):
            time = float(np.float32(start + (end - start) * part))
            world, weights = pose(file, clip, time)
            matrices = [(turned @ w @ turned.T)[:3] for w in world]
            answer["poses"].append(
                {
                    "clip": number if clip else None,
                    "time": time,
                    "nodes": put(matrices),
                    "weights": {str(k): list(map(float, v)) for k, v in weights.items()},
                }
            )
            if part == 0.21 and number == 0:
                for node in file.root["nodes"]:
                    if "mesh" in node:
                        for found in corners(file, world, weights, node):
                            answer["placements"].append(found and [put(found[0]), put(found[1])])
    sys.stdout.buffer.write(json.dumps(answer).encode() + b"\n" + b"".join(out))


if __name__ == "__main__":
    main()
