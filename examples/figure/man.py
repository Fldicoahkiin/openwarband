#!/usr/bin/env python3
"""Writes man.glb: a man of blocks with a staff, and what he can do.

    python3 examples/figure/man.py

Nothing but Python is needed. Everything below is in metres and seconds, seen from the man: x is to his
right, y ahead of him and z up. Each movement is a function from a second to a pose, looked at 30
times a second.
"""

import json
import math
import pathlib
import struct

RATE = 30

# Name, the bone it hangs on, and where it starts when he stands upright with his arms down.
BONES = [
    ("root", None, (0, 0, 0)),
    ("pelvis", "root", (0, 0, 0.95)),
    ("spine1", "pelvis", (0, 0, 1.06)),
    ("chest", "spine1", (0, 0, 1.22)),
    ("head", "chest", (0, 0, 1.52)),
    ("upperarm.R", "chest", (0.21, 0, 1.43)),
    ("forearm.R", "upperarm.R", (0.21, 0, 1.15)),
    ("hand.R", "forearm.R", (0.21, 0, 0.90)),
    ("staff", "hand.R", (0.21, 0.04, 0.84)),
    ("upperarm.L", "chest", (-0.21, 0, 1.43)),
    ("forearm.L", "upperarm.L", (-0.21, 0, 1.15)),
    ("hand.L", "forearm.L", (-0.21, 0, 0.90)),
    ("thigh.R", "pelvis", (0.10, 0, 0.92)),
    ("shin.R", "thigh.R", (0.10, 0, 0.49)),
    ("foot.R", "shin.R", (0.10, 0, 0.08)),
    ("toe.R", "foot.R", (0.10, 0.13, 0.03)),
    ("thigh.L", "pelvis", (-0.10, 0, 0.92)),
    ("shin.L", "thigh.L", (-0.10, 0, 0.49)),
    ("foot.L", "shin.L", (-0.10, 0, 0.08)),
    ("toe.L", "foot.L", (-0.10, 0.13, 0.03)),
]
INDEX = {name: n for n, (name, _, _) in enumerate(BONES)}
START = {name: at for name, _, at in BONES}
PARENT = {name: parent for name, parent, _ in BONES}

SKIN, COAT, TROUSERS, LEATHER, WOOD = range(5)
COLOURS = [
    (0.62, 0.40, 0.27),
    (0.16, 0.25, 0.36),
    (0.20, 0.17, 0.13),
    (0.09, 0.06, 0.04),
    (0.33, 0.20, 0.09),
]

# Bone, middle, size and colour of each block.
BLOCKS = [
    ("pelvis", (0, 0, 0.96), (0.31, 0.19, 0.18), TROUSERS),
    ("spine1", (0, 0, 1.13), (0.29, 0.18, 0.17), COAT),
    ("chest", (0, 0, 1.33), (0.36, 0.21, 0.26), COAT),
    ("head", (0, 0.01, 1.65), (0.18, 0.21, 0.24), SKIN),
    ("head", (0, 0.00, 1.75), (0.21, 0.24, 0.07), LEATHER),
    ("chest", (0, 0, 1.49), (0.11, 0.11, 0.08), SKIN),
]
for side, sign in (("R", 1), ("L", -1)):
    BLOCKS += [
        (f"upperarm.{side}", (0.22 * sign, 0, 1.30), (0.10, 0.11, 0.30), COAT),
        (f"forearm.{side}", (0.21 * sign, 0, 1.02), (0.085, 0.09, 0.26), COAT),
        (f"hand.{side}", (0.21 * sign, 0.01, 0.84), (0.07, 0.09, 0.13), SKIN),
        (f"thigh.{side}", (0.10 * sign, 0, 0.71), (0.14, 0.15, 0.44), TROUSERS),
        (f"shin.{side}", (0.10 * sign, 0, 0.29), (0.11, 0.12, 0.42), TROUSERS),
        (f"foot.{side}", (0.10 * sign, 0.03, 0.055), (0.10, 0.19, 0.11), LEATHER),
        (f"toe.{side}", (0.10 * sign, 0.165, 0.035), (0.10, 0.08, 0.07), LEATHER),
    ]
BLOCKS.append(("staff", (0.21, 0.34, 0.84), (0.035, 1.80, 0.035), WOOD))


# Vectors, and turns as (x, y, z, w).


def add(a, b, share=1.0):
    return tuple(x + y * share for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    length = math.sqrt(dot(a, a))
    return tuple(x / length for x in a)


def mixed(a, b, share):
    return tuple(x * (1 - share) + y * share for x, y in zip(a, b))


def times(a, b):
    (ax, ay, az, aw), (bx, by, bz, bw) = a, b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def back(q):
    return (-q[0], -q[1], -q[2], q[3])


def turned(q, v):
    return times(times(q, (*v, 0.0)), back(q))[:3]


def about(axis, degrees):
    half = math.radians(degrees) / 2
    return (*(x * math.sin(half) for x in unit(axis)), math.cos(half))


def turn(ahead=0.0, right=0.0, left=0.0):
    """For the trunk and the head: bends ahead, leans to the right and turns to the left, in degrees."""
    q = times(about((0, 1, 0), right), about((1, 0, 0), -ahead))
    return times(about((0, 0, 1), left), q)


def swing(ahead=0.0, out=0.0, side="R"):
    """For what hangs down, an arm or a leg: swings it ahead and outwards, in degrees."""
    return times(about((0, 1, 0), -out if side == "R" else out), about((1, 0, 0), ahead))


def between(a, b, share):
    if dot(a, b) < 0:
        b = tuple(-x for x in b)
    angle = math.acos(min(dot(a, b), 1.0))
    if angle < 1e-4:
        return unit(mixed(a, b, share))
    one, two = math.sin((1 - share) * angle), math.sin(share * angle)
    return unit(tuple(x * one + y * two for x, y in zip(a, b)))


def from_axes(x, y, z):
    """The turn that brings the three axes to these directions."""
    m = [[x[i], y[i], z[i]] for i in range(3)]
    trace = m[0][0] + m[1][1] + m[2][2]
    if trace > 0:
        s = 2 * math.sqrt(trace + 1)
        return ((m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4)
    i = max(range(3), key=lambda n: m[n][n])
    j, k = (i + 1) % 3, (i + 2) % 3
    s = 2 * math.sqrt(1 + m[i][i] - m[j][j] - m[k][k])
    q = [0.0] * 4
    q[i], q[j], q[k] = s / 4, (m[j][i] + m[i][j]) / s, (m[k][i] + m[i][k]) / s
    q[3] = (m[k][j] - m[j][k]) / s
    return tuple(q)


class Pose:
    """Where the pelvis is, and how every bone is turned against the one it hangs on."""

    def __init__(self, pelvis=(0, 0, 0.93), turns=None, root=(0, 0, 0)):
        self.pelvis, self.root = pelvis, root
        self.turns = {name: (0, 0, 0, 1) for name in INDEX}
        self.turns.update(turns or {})

    def place(self, name):
        """Turn and place of a bone, seen from the root."""
        if name == "root":
            return (0, 0, 0, 1), (0, 0, 0)
        above, at = self.place(PARENT[name])
        if name == "pelvis":
            return self.turns[name], self.pelvis
        step = add(START[name], START[PARENT[name]], -1)
        return times(above, self.turns[name]), add(at, turned(above, step))

    def stand(self, side, ball, up=0.0, out=0.0):
        """Bends a leg so that the ball of the foot is at a place. `up` lifts the heel, and more if the
        leg would be too short, and `out` turns the toes outwards, in degrees."""
        out = -out if side == "R" else out
        sole = add(START[f"foot.{side}"], START[f"toe.{side}"], -1)
        above, _ = self.place("pelvis")
        _, hip = self.place(f"thigh.{side}")
        thigh = START[f"thigh.{side}"][2] - START[f"shin.{side}"][2]
        shin = START[f"shin.{side}"][2] - START[f"foot.{side}"][2]
        longest = (thigh + shin) * 0.995

        def reach(up):
            foot = times(about((0, 0, 1), out), about((1, 0, 0), -up))
            way = add(add(ball, turned(foot, sole)), hip, -1)
            return foot, way, math.sqrt(dot(way, way))

        low, high = up, 70.0
        if reach(up)[2] > longest:
            for _ in range(20):
                up = (low + high) / 2
                low, high = (up, high) if reach(up)[2] > longest else (low, up)
        foot, way, far = reach(up)
        far = min(far, longest)
        way = unit(way)
        knees = turned(about((0, 0, 1), out * 0.7), (0, 1, 0))
        ahead = unit(add(knees, way, -dot(knees, way)))
        along_way = (thigh**2 + far**2 - shin**2) / (2 * far)
        knee = add(add(hip, way, along_way), ahead, math.sqrt(max(thigh**2 - along_way**2, 0)))
        ankle = add(hip, way, far)
        turns = []
        for top, end in ((hip, knee), (knee, ankle)):
            upward = unit(add(top, end, -1))
            across = unit(cross(ahead, tuple(-x for x in way)))
            turns.append(from_axes(across, cross(upward, across), upward))
        self.turns[f"thigh.{side}"] = times(back(above), turns[0])
        self.turns[f"shin.{side}"] = times(back(turns[0]), turns[1])
        self.turns[f"foot.{side}"] = times(back(turns[1]), foot)
        self.turns[f"toe.{side}"] = about((1, 0, 0), up)
        return self


def smooth(share):
    share = min(max(share, 0.0), 1.0)
    return share * share * share * (share * (share * 6 - 15) + 10)


def blend(a, b, share):
    turns = {name: between(a.turns[name], b.turns[name], share) for name in INDEX}
    return Pose(mixed(a.pelvis, b.pelvis, share), turns)


def along(keys, time):
    """The number at a time, without a corner between the keys."""
    for (start, a), (end, b) in zip(keys, keys[1:]):
        if time <= end:
            return a + (b - a) * smooth((time - start) / (end - start))
    return keys[-1][1]


# How he holds the staff: the right hand at the hip, the left one before him.
GUARD = {
    "upperarm.R": swing(-24, 12, "R"),
    "forearm.R": swing(72, 0, "R"),
    "hand.R": swing(-44, 0, "R"),
    "upperarm.L": swing(26, 14, "L"),
    "forearm.L": swing(74, -24, "L"),
}
FEET = {"R": (0.13, -0.12, 0.03), "L": (-0.12, 0.26, 0.03)}


def feet_down(pose, heel=0.0):
    """Both feet where they are in the guard, with the right heel lifted by some degrees."""
    return pose.stand("R", FEET["R"], heel, 28).stand("L", FEET["L"], 0, 4)


def guard(low=0.0, lean=6.0, ahead=0.0, heel=0.0, **turns):
    trunk = {
        "pelvis": turn(lean * 0.3, 0, -18),
        "spine1": turn(lean * 0.4),
        "chest": turn(lean * 0.3, 0, 12),
        "head": turn(-lean * 0.6, 0, 6),
    }
    return feet_down(Pose((0.0, 0.05 + ahead, 0.87 - low), {**GUARD, **trunk, **turns}), heel)


def stand(time):
    breath = math.sin(time * math.pi)
    return guard(0.004 * breath, 6 + breath)


class Gait:
    """A walk or a run. Each foot stands for a share of the round, and the body goes on evenly."""

    def __init__(self, length, speed, stance, high, hips, lean, arms, bounce):
        self.length, self.speed, self.stance, self.high = length, speed, stance, high
        self.hips, self.lean, self.arms, self.bounce = hips, lean, arms, bounce

    def foot(self, phase):
        """How far ahead of the body the ball of a foot is, how high, and how far its heel is up."""
        phase %= 1.0
        way = self.speed * self.length
        reach = way * self.stance / 2
        if phase < self.stance:
            return reach - way * phase, 0.0, 38 * smooth((phase / self.stance - 0.62) / 0.38)
        # It leaves the ground, and comes back to it, as fast as the ground goes by.
        s = (phase - self.stance) / (1 - self.stance)
        slope = -way * (1 - self.stance)
        ahead = (4 * s**3 - 6 * s**2 + 1) * -reach + (2 * s**3 - 3 * s**2 + s) * slope
        lifted = math.sin(math.pi * s) ** 2
        return ahead, self.high * lifted, 38 * (1 - smooth(s * 1.6)) - 12 * lifted

    def __call__(self, time):
        phase = time / self.length
        wave = math.sin(2 * math.pi * (phase + 0.12))
        middle = phase - self.stance / 2
        sway = 0.014 * math.cos(2 * math.pi * middle)
        height = self.hips - self.bounce * math.cos(4 * math.pi * middle)
        if self.stance > 0.5:
            height = self.hips + self.bounce * math.cos(4 * math.pi * middle)
        lean, arms = self.lean, self.arms
        body = Pose(
            (sway, 0, height),
            {
                **GUARD,
                "pelvis": turn(lean * 0.4, 0, 7 * wave),
                "spine1": turn(lean * 0.4, 0, -5 * wave),
                "chest": turn(lean * 0.2, 0, -7 * wave),
                "head": turn(-lean * 0.7, 0, 5 * wave),
                "upperarm.R": swing(-24 - arms * 0.2 * wave, 12, "R"),
                "upperarm.L": swing(4 + arms * wave, 8, "L"),
                "forearm.L": swing(30 + arms * 0.5 * wave, 0, "L"),
            },
            (0, self.speed * time, 0),
        )
        for side, begins in (("R", 0.0), ("L", 0.5)):
            ahead, high, up = self.foot(phase - begins)
            body.stand(side, (0.09 if side == "R" else -0.09, ahead + 0.03, 0.03 + high), up, 6)
        return body

    def stands(self):
        """When each foot is on the ground."""
        ends = 0.5 + self.stance
        left = [[0.5, min(ends, 1.0)]] + ([[0.0, ends - 1.0]] if ends > 1.0 else [])
        feet = {"right": [[0.0, self.stance]], "left": left}
        return {side: [[t * self.length for t in s] for s in feet[side]] for side in feet}


def strike(time):
    """A thrust with the right hand, out of the hips."""
    out = along([(0, 0), (0.18, 0), (0.42, 1), (0.48, 1), (1.0, 0)], time)
    drawn = along([(0, 0), (0.24, 1), (0.44, 0), (1.0, 0)], time)
    return guard(
        0.05 * out,
        6 + 15 * out - 8 * drawn,
        0.10 * out - 0.03 * drawn,
        24 * out,
        spine1=turn(4 + 7 * out - 3 * drawn, 0, 14 * out - 10 * drawn),
        chest=turn(2 + 6 * out - 2 * drawn, 0, 12 + 22 * out - 16 * drawn),
        **{
            "upperarm.R": swing(-24 + 86 * out - 26 * drawn, 12, "R"),
            "forearm.R": swing(72 - 52 * out + 30 * drawn, 0, "R"),
            "hand.R": swing(-44 - 20 * out - 8 * drawn, 0, "R"),
            "upperarm.L": swing(26 - 54 * out + 14 * drawn, 14, "L"),
        },
    )


def stagger(x, y):
    """Two steps the way that a blow pushes, 0.7 m far."""
    far = 0.7
    first = "R" if x > 0 or y < 0 else "L"

    def pose(time):
        gone = far * along([(0, 0.0), (0.72, 1.0)], time)
        gives = along([(0, 0.0), (0.12, 1.0), (0.4, 0.55), (0.8, 0.0)], time)
        body = Pose(
            (0.05 * gives * x, 0.05 + 0.05 * gives * y, 0.87 - 0.07 * gives),
            {
                **GUARD,
                "pelvis": turn(2 + 4 * gives * y, 6 * gives * x, -18),
                "spine1": turn(2 + 13 * gives * y, 11 * gives * x),
                "chest": turn(2 + 15 * gives * y, 13 * gives * x, 12),
                "head": turn(-4 + 12 * gives * y, 10 * gives * x, 6),
                "upperarm.R": swing(-24 + 18 * gives, 12 + 22 * gives, "R"),
                "upperarm.L": swing(26 + 24 * gives, 14 + 46 * gives, "L"),
                "forearm.L": swing(74 - 34 * gives, -24, "L"),
            },
            (x * gone, y * gone, 0),
        )
        for side in "RL":
            start, end = (0.06, 0.32) if side == first else (0.34, 0.62)
            share = (time - start) / (end - start)
            lifted = math.sin(math.pi * min(max(share, 0), 1)) ** 2
            at = add(FEET[side], (x, y, 0), far * smooth(share) - gone)
            body.stand(side, add(at, (0, 0, 0.07 * lifted)), 0, 28 if side == "R" else 4)
        return body

    # When the foot that goes first stands, and when the other one does.
    stands = [[0, 0.06], [0.32, 0.8]], [[0, 0.34], [0.62, 0.8]]
    right, left = stands if first == "R" else stands[::-1]
    return pose, {"loops": False, "feet": {"right": right, "left": left}}


def pushed(x, y):
    """Braced against a push that shoves him over the ground, with both feet dragging. How far he goes is
    up to the push."""

    def pose(time):
        gives = along([(0, 0.0), (0.12, 1.0), (0.45, 0.8), (0.8, 0.0)], time)
        turns = {
            **GUARD,
            "pelvis": turn(2 - 14 * gives * y, -12 * gives * x, -18),
            "spine1": turn(2 + 16 * gives * y + 8 * gives, 12 * gives * x),
            "chest": turn(2 + 12 * gives * y + 8 * gives, 8 * gives * x, 12),
            "head": turn(-4 + 8 * gives * y - 8 * gives, 6 * gives * x, 6),
            "upperarm.R": swing(-24 + 14 * gives, 12 + 20 * gives, "R"),
            "upperarm.L": swing(26 + 20 * gives, 14 + 40 * gives, "L"),
            "forearm.L": swing(74 - 30 * gives, -24, "L"),
        }
        body = Pose((-0.10 * gives * x, 0.05 - 0.12 * gives * y, 0.87 - 0.12 * gives), turns)
        for side in "RL":
            apart = 0.05 if side == "R" else -0.05
            body.stand(side, add(FEET[side], (apart * gives, 0, 0)), 0, 28 if side == "R" else 4)
        return body

    return pose, {"loops": False, "feet": {}}


def thrown(time):
    """Loose in the air. Physics moves the body, and its muscles pull towards this."""
    wave = math.sin(2 * math.pi * time)
    turns = {
        "pelvis": turn(-6),
        "spine1": turn(12 + 3 * wave),
        "chest": turn(10),
        "head": turn(14),
        "hand.R": swing(-20, 0, "R"),
    }
    for side, more in (("R", 4 * wave), ("L", -4 * wave)):
        turns[f"upperarm.{side}"] = swing(44 + more, 42, side)
        turns[f"forearm.{side}"] = swing(50, 0, side)
        turns[f"thigh.{side}"] = swing((34 if side == "R" else 16) + more, 8, side)
        turns[f"shin.{side}"] = swing(-50 if side == "R" else -34, 0, side)
        turns[f"foot.{side}"] = swing(-20, 0, side)
    return Pose((0, 0, 0.95), turns)


def lying(pelvis, trunk, right, left):
    """A pose without the ground: turns of pelvis, spine1, chest and head, and for each side those of
    upper arm, forearm, hand, thigh, shin and foot, as how far ahead and how far out."""
    turns = {name: turn(*angles) for name, angles in zip(("pelvis", "spine1", "chest", "head"), trunk)}
    for side, limbs in (("R", right), ("L", left)):
        names = ("upperarm", "forearm", "hand", "thigh", "shin", "foot")
        turns |= {f"{name}.{side}": swing(*limb, side) for name, limb in zip(names, limbs)}
    return Pose(pelvis, turns)


ON_FRONT = lying(
    (0, 0.05, 0.11),
    ((90,), (-3,), (-4,), (-14, 0, 24)),
    ((30, 58), (80, 0), (-20, 0), (0, 8), (-8, 0), (-62, 0)),
    ((36, 62), (84, 0), (-10, 0), (6, 10), (-16, 0), (-58, 0)),
)
ON_KNEES = lying(
    (0, 0.0, 0.47),
    ((66,), (8,), (6,), (-24,)),
    ((72, 12), (10, 0), (-62, 0), (58, 5), (-122, 0), (-20, 0)),
    ((76, 12), (6, 0), (-70, 0), (88, 5), (-116, 0), (4, 0)),
)
ON_BACK = lying(
    (0, 0.05, 0.11),
    ((-90,), (3,), (4,), (12, 0, -14)),
    ((8, 40), (26, 0), (-10, 0), (8, 9), (-12, 0), (-30, 0)),
    ((6, 44), (20, 0), (0, 0), (20, 9), (-32, 0), (-24, 0)),
)
SITTING = lying(
    (0, -0.12, 0.16),
    ((-24,), (20,), (20,), (8,)),
    ((34, 18), (56, 0), (-44, 0), (112, 7), (-98, 0), (8, 0)),
    ((-44, 20), (10, 0), (30, 0), (120, 9), (-86, 0), (-8, 0)),
)
CROUCH = 0.46


def crouch(share=0.0, low=CROUCH):
    """Between a crouch and the guard. The legs carry him, and the feet stay where they are."""
    lean = 46 - 40 * share
    turns = {"pelvis": turn(lean * 0.5, 0, -18), "spine1": turn(lean * 0.2), "head": turn(-lean * 0.5, 0, 6)}
    pose = Pose((0.0, 0.05, low + (0.87 - low) * share), {**GUARD, **turns, "chest": turn(lean * 0.3, 0, 12)})
    return feet_down(pose, 22 * (1 - share))


def get_up(lies, rises):
    """From the ground over a crouch to the guard. The feet stand from 1.0 s on."""

    def pose(time):
        if time < 0.5:
            return blend(lies, rises, smooth(time / 0.5))
        if time < 1.0:
            return blend(rises, crouch(), smooth((time - 0.5) / 0.5))
        return crouch(smooth((time - 1.0) / 0.8))

    return pose, {"loops": False, "feet": {"right": [[1.0, 1.8]], "left": [[1.0, 1.8]]}}


WALK = Gait(1.0, 1.4, 0.60, high=0.07, hips=0.88, lean=5, arms=26, bounce=0.012)
RUN = Gait(0.64, 4.2, 0.36, high=0.20, hips=0.86, lean=17, arms=44, bounce=0.03)


def both(length):
    return {"right": [[0, length]], "left": [[0, length]]}


# Name, seconds, pose, and what nobody can see in a pose: whether it goes on for ever, its speed, when
# each foot stands, and from when to when a blow counts.
MOVEMENTS = [
    ("stand", 2.0, stand, {"loops": True, "feet": both(2.0)}),
    ("walk", WALK.length, WALK, {"loops": True, "speed": WALK.speed, "feet": WALK.stands()}),
    ("run", RUN.length, RUN, {"loops": True, "speed": RUN.speed, "feet": RUN.stands()}),
    ("strike", 1.0, strike, {"loops": False, "at": [0.28, 0.46], "feet": both(1.0)}),
    ("stagger_ahead", 0.8, *stagger(0, 1)),
    ("stagger_back", 0.8, *stagger(0, -1)),
    ("stagger_left", 0.8, *stagger(-1, 0)),
    ("stagger_right", 0.8, *stagger(1, 0)),
    ("pushed_ahead", 0.8, *pushed(0, 1)),
    ("pushed_back", 0.8, *pushed(0, -1)),
    ("pushed_left", 0.8, *pushed(-1, 0)),
    ("pushed_right", 0.8, *pushed(1, 0)),
    ("thrown", 1.0, thrown, {"loops": True, "feet": {}}),
    ("get_up_front", 1.8, *get_up(ON_FRONT, ON_KNEES)),
    ("get_up_back", 1.8, *get_up(ON_BACK, SITTING)),
]


# glTF has y up and faces +z, so everything is turned once on its way into the file.


def place_in_file(v):
    return (-v[0], v[2], v[1])


def turn_in_file(q):
    return (-q[0], q[2], q[1], q[3])


class File:
    CODES = {"f": 5126, "H": 5123, "B": 5121}

    def __init__(self):
        self.data, self.views, self.accessors = bytearray(), [], []

    def put(self, rows, kind, code="f", bounds=False, target=None):
        """Adds a list of numbers, or of rows of them, and says which accessor it is."""
        rows = [row if isinstance(row, (tuple, list)) else (row,) for row in rows]
        self.data += b"\0" * (-len(self.data) % 4)
        start = len(self.data)
        for row in rows:
            self.data += struct.pack(f"<{len(row)}{code}", *row)
        view = {"buffer": 0, "byteOffset": start, "byteLength": len(self.data) - start}
        self.views.append(view | ({"target": target} if target else {}))
        entry = {
            "bufferView": len(self.views) - 1,
            "componentType": self.CODES[code],
            "count": len(rows),
            "type": kind,
        }
        if bounds:
            # As the numbers are in the file, which keeps fewer digits than Python.
            short = [struct.unpack(f"<{len(r)}f", struct.pack(f"<{len(r)}f", *r)) for r in rows]
            entry["min"] = [min(column) for column in zip(*short)]
            entry["max"] = [max(column) for column in zip(*short)]
        self.accessors.append(entry)
        return len(self.accessors) - 1


def pieces(file):
    """One piece of the mesh for each colour. Every corner follows one bone."""
    for colour in range(len(COLOURS)):
        places, normals, joints, corners = [], [], [], []
        for bone, middle, size, own in BLOCKS:
            if own != colour:
                continue
            for axis in range(3):
                for sign in (-1, 1):
                    normal = tuple(sign if n == axis else 0 for n in range(3))
                    u = tuple(1 if n == (axis + 1) % 3 else 0 for n in range(3))
                    v = cross(normal, u)
                    first = len(places)
                    for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                        way = add(add(normal, u, a), v, b)
                        corner = tuple(m + w * s / 2 for m, w, s in zip(middle, way, size))
                        places.append(place_in_file(corner))
                        normals.append(place_in_file(normal))
                        joints.append((INDEX[bone], 0, 0, 0))
                    corners += [first, first + 1, first + 2, first, first + 2, first + 3]
        weights = [(1.0, 0.0, 0.0, 0.0)] * len(places)
        yield {
            "attributes": {
                "POSITION": file.put(places, "VEC3", bounds=True, target=34962),
                "NORMAL": file.put(normals, "VEC3", target=34962),
                "JOINTS_0": file.put(joints, "VEC4", "B", target=34962),
                "WEIGHTS_0": file.put(weights, "VEC4", target=34962),
            },
            "indices": file.put(corners, "SCALAR", "H", target=34963),
            "material": colour,
        }


def movement(file, name, length, pose, extras):
    looks = round(length * RATE)
    seconds = [length * n / looks for n in range(looks + 1)]
    poses = [pose(time) for time in seconds]
    clock = file.put(seconds, "SCALAR", bounds=True)
    channels, samplers = [], []

    def curve(bone, path, rows, kind):
        samplers.append({"input": clock, "output": file.put(rows, kind)})
        target = {"node": INDEX[bone], "path": path}
        channels.append({"sampler": len(samplers) - 1, "target": target})

    if any(pose.root != (0, 0, 0) for pose in poses):
        curve("root", "translation", [place_in_file(pose.root) for pose in poses], "VEC3")
    curve("pelvis", "translation", [place_in_file(pose.pelvis) for pose in poses], "VEC3")
    for bone in list(INDEX)[1:]:
        turns = [turn_in_file(pose.turns[bone]) for pose in poses]
        for n in range(1, len(turns)):
            # Of the two ways to write a turn, the one that is close to the last.
            if dot(turns[n], turns[n - 1]) < 0:
                turns[n] = tuple(-x for x in turns[n])
        curve(bone, "rotation", turns, "VEC4")
    return {"name": name, "channels": channels, "samplers": samplers, "extras": extras}


def material(colour):
    look = {"baseColorFactor": [*colour, 1], "metallicFactor": 0, "roughnessFactor": 0.85}
    return {"pbrMetallicRoughness": look}


def main():
    file = File()
    nodes = []
    for name, parent, at in BONES:
        node = {"name": name, "translation": place_in_file(add(at, START[parent], -1) if parent else at)}
        children = [INDEX[other] for other, above, _ in BONES if above == name]
        nodes.append(node | ({"children": children} if children else {}))
    nodes.append({"name": "man", "mesh": 0, "skin": 0})
    away = [tuple(-x for x in place_in_file(at)) for _, _, at in BONES]
    binds = file.put([(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, *at, 1) for at in away], "MAT4")
    text = {
        "asset": {"version": "2.0", "generator": "examples/figure/man.py"},
        "scene": 0,
        "scenes": [{"nodes": [0, len(BONES)]}],
        "nodes": nodes,
        "meshes": [{"name": "man", "primitives": list(pieces(file))}],
        "skins": [{"joints": list(range(len(BONES))), "skeleton": 0, "inverseBindMatrices": binds}],
        "materials": [material(colour) for colour in COLOURS],
        "animations": [movement(file, *entry) for entry in MOVEMENTS],
        "accessors": file.accessors,
        "bufferViews": file.views,
    }
    file.data += b"\0" * (-len(file.data) % 4)
    text["buffers"] = [{"byteLength": len(file.data)}]
    words = json.dumps(text, separators=(",", ":")).encode()
    words += b" " * (-len(words) % 4)
    whole = struct.pack("<III", 0x46546C67, 2, 28 + len(words) + len(file.data))
    whole += struct.pack("<II", len(words), 0x4E4F534A) + words
    whole += struct.pack("<II", len(file.data), 0x004E4942) + file.data
    path = pathlib.Path(__file__).with_name("man.glb")
    path.write_bytes(whole)
    print(f"{path.name}: {len(whole)} bytes, {len(BONES)} bones, {len(MOVEMENTS)} movements")


if __name__ == "__main__":
    main()
