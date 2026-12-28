"""Works out where a BVH file has its joints, with nothing but numpy.

python -I bvh.py <file>

Writes a line of JSON and then 32-bit floats: for each frame and each joint three rows of a matrix,
in the axes and the unit of the file.
"""

import json
import sys

import numpy as np


def around(axis, degrees):
    c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
    out = np.eye(4)
    a, b = [(1, 2), (2, 0), (0, 1)][axis]
    out[a, a] = out[b, b] = c
    out[b, a], out[a, b] = s, -s
    return out


def main():
    words = open(sys.argv[1]).read().split()
    joints, stack, at = [], [], 1
    while words[at] != "MOTION":
        word = words[at]
        if word in ("ROOT", "JOINT"):
            joints.append({"name": words[at + 1], "parent": stack[-1] if stack else -1, "channels": []})
            stack.append(len(joints) - 1)
            at += 3
        elif word == "End":
            stack.append(-1)
            at += 3
        elif word == "OFFSET":
            if stack[-1] >= 0:
                joints[stack[-1]]["offset"] = np.array(words[at + 1 : at + 4], "f8")
            at += 4
        elif word == "CHANNELS":
            count = int(words[at + 1])
            joints[stack[-1]]["channels"] = words[at + 2 : at + 2 + count]
            at += 2 + count
        else:
            assert word == "}"
            stack.pop()
            at += 1
    frames, step = int(words[at + 2]), float(words[at + 5])
    values = np.array(words[at + 6 :], "f8").reshape(frames, -1)
    out = []
    for frame in values:
        world, n = [], 0
        for joint in joints:
            local = np.eye(4)
            local[:3, 3] = joint["offset"]
            for channel in joint["channels"]:
                axis = "XYZ".index(channel[0])
                if channel.endswith("position"):
                    move = np.eye(4)
                    move[axis, 3] = frame[n]
                    local = local @ move
                else:
                    local = local @ around(axis, frame[n])
                n += 1
            world.append(world[joint["parent"]] @ local if joint["parent"] >= 0 else local)
        out.append(np.array(world)[:, :3])
    answer = {"names": [j["name"] for j in joints], "frames": frames, "step": step}
    sys.stdout.buffer.write(json.dumps(answer).encode() + b"\n" + np.array(out, "<f4").tobytes())


main()
