"""Plays the movements of a GLB file by the rules of glTF 2.0, with numpy and none of the engine's code.

    python -I clips.py own <file.glb>...     what each movement does by itself, played at 60 steps a second

Places come out in the engine's space: metres, Z up, facing +Y, the right hand towards +X.
"""

import json
import struct
import sys

import numpy as np

SIZES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
RATE = 60


def matrix(q):
    x, y, z, w = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def slerp(a, b, share):
    dot = float(a @ b)
    if dot < 0:
        b, dot = -b, -dot
    if dot > 1 - 1e-9:
        q = a + (b - a) * share
    else:
        angle = np.arccos(min(dot, 1.0))
        q = (np.sin((1 - share) * angle) * a + np.sin(share * angle) * b) / np.sin(angle)
    return q / np.linalg.norm(q)


class Movement:
    def __init__(self, model, entry):
        self.name, self.about = entry.get("name", ""), entry.get("extras") or {}
        self.tracks = []
        for channel in entry["channels"]:
            sampler = entry["samplers"][channel["sampler"]]
            how, target = sampler.get("interpolation", "LINEAR"), channel["target"]
            if target["path"] != "weights":
                values = model.read(sampler["output"])
                self.tracks.append((target["node"], target["path"], how, model.read(sampler["input"])[:, 0], values))
        self.length = max(times[-1] for _, _, _, times, _ in self.tracks)

    def locals(self, model, t):
        """Place, turn and size of every node against its parent."""
        out = [list(rest) for rest in model.rest]
        for node, path, how, times, values in self.tracks:
            kind = ("translation", "rotation", "scale").index(path)
            step = 3 if how == "CUBICSPLINE" else 1
            i = int(np.searchsorted(times, t, "right")) - 1
            if i < 0:
                value = values[1 if step == 3 else 0]
            elif i >= len(times) - 1:
                value = values[-2 if step == 3 else -1]
            else:
                length = times[i + 1] - times[i]
                u = (t - times[i]) / length
                if how == "STEP":
                    value = values[i]
                elif how == "CUBICSPLINE":
                    a, leave, arrive, b = values[3 * i + 1], values[3 * i + 2], values[3 * i + 3], values[3 * i + 4]
                    value = ((2 * u**3 - 3 * u**2 + 1) * a + (u**3 - 2 * u**2 + u) * length * leave
                             + (3 * u**2 - 2 * u**3) * b + (u**3 - u**2) * length * arrive)
                elif kind == 1:
                    value = slerp(values[i], values[i + 1], u)
                else:
                    value = values[i] + (values[i + 1] - values[i]) * u
            out[node][kind] = value / np.linalg.norm(value) if kind == 1 else value
        return out


class Model:
    def __init__(self, path):
        raw = open(path, "rb").read()
        size = struct.unpack("<I", raw[12:16])[0]
        self.json, self.binary = json.loads(raw[20:20 + size]), raw[28 + size:]
        nodes = self.json["nodes"]
        self.names = [n.get("name", "") for n in nodes]
        self.index = {name: i for i, name in enumerate(self.names)}
        self.parent = [-1] * len(nodes)
        for i, node in enumerate(nodes):
            for child in node.get("children", []):
                self.parent[child] = i
        self.rest = [(np.array(n.get("translation", [0, 0, 0]), float), np.array(n.get("rotation", [0, 0, 0, 1]), float),
                      np.array(n.get("scale", [1, 1, 1]), float)) for n in nodes]
        self.order, waiting = [], [i for i, p in enumerate(self.parent) if p < 0]
        while waiting:
            i = waiting.pop()
            self.order.append(i)
            waiting += nodes[i].get("children", [])
        self.movements = {m.name: m for m in (Movement(self, a) for a in self.json.get("animations", []))}

    def read(self, accessor):
        a = self.json["accessors"][accessor]
        view = self.json["bufferViews"][a["bufferView"]]
        kind, width = np.dtype(SIZES[a["componentType"]]), WIDTH[a["type"]]
        start, stride = view.get("byteOffset", 0) + a.get("byteOffset", 0), view.get("byteStride") or kind.itemsize * width
        rows = [np.frombuffer(self.binary, kind, width, start + n * stride) for n in range(a["count"])]
        out = np.array(rows, float)
        return out / np.iinfo(kind).max if a.get("normalized") else out

    def world(self, local):
        out = [None] * len(local)
        for i in self.order:
            place, turn, size = local[i]
            m = np.eye(4)
            m[:3, :3], m[:3, 3] = matrix(turn) * size, place
            out[i] = m if self.parent[i] < 0 else out[self.parent[i]] @ m
        return np.array(out)

    def places(self, local):
        p = self.world(local)[:, :3, 3]
        return np.stack([-p[:, 0], p[:, 2], p[:, 1]], axis=1)


# The joints that the tests of the mod's action core watch.
WATCHED = [name + side for name in ("forearm", "hand", "shin", "foot", "toe") for side in (".R", ".L")] + ["pelvis", "chest", "head"]


def played(model, name, turns):
    """Places of all nodes at every step. A movement that loops carries on from where it got to."""
    movement = model.movements[name]
    # Some movements have a single key: a pose that is held.
    loops = movement.about.get("loops", False) and movement.length > 0
    root = model.index["root"]
    first, last = (model.places(movement.locals(model, t))[root] for t in (0.0, movement.length))
    gone, out = last - first, []
    for n in range(max(int(round(movement.length * (turns if loops else 1) * RATE)), 2) + 1):
        t = n / RATE
        round_, t = divmod(t, movement.length) if loops else (0, min(t, movement.length))
        out.append(model.places(movement.locals(model, t)) + gone * round_)
    return np.array(out)


def beyond(places):
    """How far each joint is from where its own speed would have carried it, in every step."""
    return np.linalg.norm(places[2:] - 2 * places[1:-1] + places[:-2], axis=2)


def standing(movement, side, t, margin=1.5 / RATE):
    if movement.about.get("loops") and movement.length > 0:
        t = t % movement.length
    return any(a + margin <= t <= b - margin for a, b in movement.about.get("feet", {}).get(side, []))


def own(paths):
    print(f"{'file':14} {'movement':14} {'mean cm':>8} {'most cm':>8} {'slip mm':>8} {'drift mm':>8}")
    for path in paths:
        model = Model(path)
        watched = [model.index[n] for n in WATCHED]
        for name, movement in model.movements.items():
            p = played(model, name, 2)
            off = beyond(p[:, watched])
            slip = drift = 0.0
            for side, toe in (("right", "toe.R"), ("left", "toe.L")):
                ball, since = p[:, model.index[toe], :2], None
                for n in range(len(ball)):
                    if not standing(movement, side, n / RATE):
                        since = None
                        continue
                    if since is None:
                        since = n
                    else:
                        slip = max(slip, np.linalg.norm(ball[n] - ball[n - 1]))
                    drift = max(drift, np.linalg.norm(ball[n] - ball[since]))
            print(f"{path.split('/')[-1][:-4]:14} {name:14} {off.mean(axis=1).max() * 100:8.2f} {off.max() * 100:8.2f} {slip * 1000:8.2f} {drift * 1000:8.2f}")


if __name__ == "__main__":
    own(sys.argv[2:])
