"""Writes a GLB file with one skin as SMD, for the model and for its motion, and as BVH.

python -I convert.py <file> <folder> <frames>

Images that colour the model go next to it, and its materials are named after them. model.smd and
motion.smd count in decimetres, with Y ahead and Z up, as files for Warband do.
motion.bvh counts in centimetres, with Y up and Z ahead, and has channels for the place of every
joint.
"""

import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gltf  # noqa: E402

RATE = 30


def rigid(matrix):
    """The matrix without its scale, which has to be the same in all directions, and the scale."""
    scale = np.cbrt(np.linalg.det(matrix[:3, :3]))
    turn = matrix[:3, :3] / scale
    assert np.abs(turn @ turn.T - np.eye(3)).max() < 1e-4, "scale that depends on the direction"
    out = np.eye(4)
    out[:3, :3], out[:3, 3] = turn, matrix[:3, 3]
    return out, scale


def turned(matrix, axes, scale):
    out = np.eye(4)
    out[:3, :3] = axes @ matrix[:3, :3] @ axes.T
    out[:3, 3] = axes @ matrix[:3, 3] * scale
    return out


def angles(m, i, j, k):
    """Angles of the rotations around the axes i, then j, then k, the last of them outermost.

    When the second one is a right angle, the others turn around the same axis, and one is enough.
    """
    sign = np.linalg.det(np.eye(3)[[i, j, k]])
    level = np.hypot(m[k, j], m[k, k])
    middle = np.arctan2(-sign * m[k, i], level)
    if level < 1e-4:
        return np.arctan2(-sign * m[j, k], m[j, j]), middle, 0.0
    return np.arctan2(sign * m[k, j], m[k, k]), middle, np.arctan2(sign * m[j, i], m[i, i])


def text(values):
    return " ".join(f"{v:.9g}" for v in values)


def main():
    file, folder = gltf.File(sys.argv[1]), sys.argv[2]
    frames = int(sys.argv[3])
    nodes = file.root["nodes"]
    skin = max(file.root["skins"], key=lambda skin: len(skin["joints"]))
    joints = skin["joints"]
    binds = file.accessor(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
    above = {child: n for n, node in enumerate(nodes) for child in node.get("children", [])}

    def parent(joint):
        while joint in above:
            joint = above[joint]
            if joint in joints:
                return joints.index(joint)
        return -1

    parents = [parent(joint) for joint in joints]
    names = [nodes[joint]["name"] for joint in joints]
    rest, _ = gltf.pose(file, None, 0)
    # Where the mesh stands: files keep it in any axes and at any size.
    whole = rest[joints[0]] @ binds[0]
    bind = [rigid(whole @ np.linalg.inv(b))[0] for b in binds]
    clip = file.root["animations"][0]
    motion = []
    for frame in range(frames):
        world, _ = gltf.pose(file, clip, frame / RATE)
        motion.append([rigid(world[joint])[0] for joint in joints])
        for n, joint in enumerate(joints):
            there = world[joint] @ binds[n] @ np.linalg.inv(whole)
            assert np.abs(there - motion[-1][n] @ np.linalg.inv(bind[n])).max() < 1e-4

    def image(primitive):
        """Writes the image of a surface and gives its name, or a name for the surface."""
        material = file.root.get("materials", [{}])[primitive.get("material", 0)]
        texture = material.get("pbrMetallicRoughness", {}).get("baseColorTexture")
        if texture is None:
            return f"material {number}"
        source = file.root["images"][file.root["textures"][texture["index"]]["source"]]
        end = {"image/png": "png", "image/jpeg": "jpg"}[source["mimeType"]]
        # Each surface has a material of its own, which keeps the order of the triangles.
        name = f"surface {number}.{end}"
        with open(os.path.join(folder, name), "wb") as out:
            out.write(file.view(source["bufferView"])[0])
        return name

    def skeleton(poses):
        lines = ["version 1", "nodes"]
        lines += [f'{n} "{name}" {parents[n]}' for n, name in enumerate(names)]
        lines += ["end", "skeleton"]
        for frame, pose in enumerate(poses):
            lines.append(f"time {frame}")
            pose = [turned(m, gltf.AXES, 10) for m in pose]
            for n, matrix in enumerate(pose):
                local = np.linalg.inv(pose[parents[n]]) @ matrix if parents[n] >= 0 else matrix
                lines.append(f"{n} {text(local[:3, 3])} {text(angles(local, 0, 1, 2))}")
        return lines + ["end"]

    lines = skeleton([bind]) + ["triangles"]
    number = 0
    for node in nodes:
        if "mesh" not in node:
            continue
        other = file.root["skins"][node["skin"]]
        # Each skin has its own list of joints, and its mesh somewhere else.
        same = np.array([joints.index(joint) for joint in other["joints"]])
        first = file.accessor(other["inverseBindMatrices"])[0].reshape(4, 4).T
        stands = whole @ np.linalg.inv(binds[same[0]]) @ first
        stand, _ = rigid(stands)
        for primitive in file.root["meshes"][node["mesh"]]["primitives"]:
            attributes = primitive["attributes"]
            points = file.attribute(primitive, "POSITION") @ stands[:3, :3].T + stands[:3, 3]
            points = points @ gltf.AXES.T * 10
            normals = file.attribute(primitive, "NORMAL") @ stand[:3, :3].T @ gltf.AXES.T
            uvs = file.attribute(primitive, "TEXCOORD_0") if "TEXCOORD_0" in attributes else np.zeros((len(points), 2))
            held = same[file.attribute(primitive, "JOINTS_0").astype(int)]
            weights = file.attribute(primitive, "WEIGHTS_0")
            weights = weights / weights.sum(axis=1, keepdims=True)
            rows = []
            for v in range(len(points)):
                links = [f"{j} {w:.9g}" for j, w in zip(held[v], weights[v]) if w > 0]
                uv = [uvs[v, 0], 1 - uvs[v, 1]]
                row = f"{held[v, 0]} {text(points[v])} {text(normals[v])} {text(uv)}"
                rows.append(f"{row} {len(links)} {' '.join(links)}")
            material = image(primitive)
            for n, corner in enumerate(file.corners(primitive)):
                if n % 3 == 0:
                    lines.append(material)
                lines.append(rows[corner])
            number += 1
    with open(os.path.join(folder, "model.smd"), "w") as out:
        out.write("\n".join(lines + ["end", ""]))
    with open(os.path.join(folder, "motion.smd"), "w") as out:
        out.write("\n".join(skeleton(motion) + [""]))

    # In BVH, a joint at rest is not turned, and what it turns by has to come after that.
    lines, order = ["HIERARCHY"], []

    def joint(n, depth):
        order.append(n)
        space = "\t" * depth
        offset = bind[n][:3, 3] - (bind[parents[n]][:3, 3] if parents[n] >= 0 else 0)
        lines.append(f"{space}{'JOINT' if depth else 'ROOT'} {names[n]}")
        lines.append(space + "{")
        lines.append(f"{space}\tOFFSET {text(offset * 100 if depth else [0, 0, 0])}")
        lines.append(f"{space}\tCHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation")
        below = [c for c in range(len(joints)) if parents[c] == n]
        for child in below:
            joint(child, depth + 1)
        if not below:
            lines.extend([f"{space}\tEnd Site", space + "\t{", f"{space}\t\tOFFSET 0 1 0", space + "\t}"])
        lines.append(space + "}")

    for n in range(len(joints)):
        if parents[n] < 0:
            joint(n, 0)
    lines += ["MOTION", f"Frames: {frames}", f"Frame Time: {1 / RATE:.9f}"]
    for pose in motion:
        row = []
        turns = [m[:3, :3] @ bind[n][:3, :3].T for n, m in enumerate(pose)]
        for n in order:
            turn, place = turns[n], pose[n][:3, 3]
            if parents[n] >= 0:
                up = turns[parents[n]].T
                turn, place = up @ turn, up @ (place - pose[parents[n]][:3, 3])
            row += [*(place * 100), *np.degrees(angles(turn, 1, 0, 2)[::-1])]
        lines.append(text(row))
    with open(os.path.join(folder, "motion.bvh"), "w") as out:
        out.write("\n".join(lines + [""]))


main()
