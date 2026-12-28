"""Says how far upright capsules can go among triangles, slowly and by plain means.

    python sweep.py questions.json answers.json

It knows how far a point is from a triangle. The rest is search: along the axis of a capsule, and
along its way, the distance to one triangle first falls and then rises, because a triangle is flat
and has no hollows. So the least distance is found by taking away thirds, and the moment of contact
before it by halving. It shares no code and no formula with the engine, which solves for that moment
directly.
"""

import json
import sys

import numpy as np

Z = np.array([0.0, 0.0, 1.0])


def dot(a, b):
    return np.einsum("...i,...i->...", a, b)


def from_segment(p, a, b):
    ab = b - a
    share = np.clip(dot(p - a, ab) / dot(ab, ab), 0, 1)
    d = p - (a + ab * share[:, None])
    return np.sqrt(dot(d, d))


def from_triangle(p, a, b, c, n):
    height = dot(p - a, n)
    q = p - n * height[:, None]
    inside = np.ones(len(p), bool)
    for u, v in ((a, b), (b, c), (c, a)):
        inside &= dot(np.cross(v - u, q - u), n) >= 0
    edges = np.minimum(np.minimum(from_segment(p, a, b), from_segment(p, b, c)), from_segment(p, c, a))
    return np.where(inside, np.abs(height), edges)


def lowest(f, right, rounds):
    """Where between 0 and `right` something that falls and then rises is lowest."""
    left = np.zeros_like(right)
    for _ in range(rounds):
        third = (right - left) / 3
        one, two = left + third, right - third
        lower = f(one) < f(two)
        right = np.where(lower, two, right)
        left = np.where(lower, left, one)
    return (left + right) / 2


class Pairs:
    """Capsules, each with one triangle."""

    def __init__(self, low, length, way, triangles):
        self.low, self.length, self.way = low, length, way
        self.a, self.b, self.c = triangles[:, 0], triangles[:, 1], triangles[:, 2]
        n = np.cross(self.b - self.a, self.c - self.a)
        self.n = n / np.linalg.norm(n, axis=1, keepdims=True)

    def distance(self, share):
        """After a share of the way."""
        low = self.low + self.way * share[:, None]
        at = lambda s: from_triangle(low + Z * s[:, None], self.a, self.b, self.c, self.n)
        return at(lowest(at, self.length.copy(), 58 if self.length.max() > 0 else 0))

    def contact(self, nearest, radius):
        """The share of the way at which each distance falls to the radius, or nan."""
        left, right = np.zeros_like(nearest), nearest.copy()
        for _ in range(45):
            middle = (left + right) / 2
            free = self.distance(middle) > radius
            left, right = np.where(free, middle, left), np.where(free, right, middle)
        return np.where(self.distance(nearest) < radius, right, np.nan)


def answer(group):
    t = np.array(group["triangles"], float).reshape(-1, 3, 3)
    q = np.array(group["questions"], float).reshape(-1, 8)
    foot, radius, height, way = q[:, :3], q[:, 3], q[:, 4], q[:, 5:]
    if not group["moves"]:
        way = way * 0
    low = foot + Z * radius[:, None]
    length = np.maximum(height - 2 * radius, 0)
    # Leave out triangles whose box is nowhere near that of the way.
    room = radius[:, None] + 0.5
    below = np.minimum(low, low + way) - room
    above = np.maximum(low, low + way) + Z * length[:, None] + room
    near = ((t.min(axis=1)[None] <= above[:, None]) & (t.max(axis=1)[None] >= below[:, None])).all(axis=2)
    case, triangle = np.nonzero(near)
    pairs = Pairs(low[case], length[case], way[case], t[triangle])

    def least(values):
        """Of all triangles of each capsule."""
        result = np.full(len(q), np.inf)
        np.minimum.at(result, case, np.where(np.isnan(values), np.inf, values))
        return result

    apart = pairs.distance(np.zeros(len(case)))
    start = least(apart)
    clean = lambda values: [None if not np.isfinite(v) else float(v) for v in values]
    answers = {"start": np.minimum(start, 1e9).tolist()}
    if group["moves"]:
        nearest = lowest(pairs.distance, np.ones(len(case)), 50)
        # A little less and a little more than the depth that is still free.
        answers["shallow"] = clean(least(pairs.contact(nearest, radius[case] - 0.9e-4)))
        deep = pairs.contact(nearest, radius[case] - 1.1e-4)
        answers["deep"] = clean(least(deep))
        # What stops a capsule does so at its full radius. If it touched that from the start, the
        # capsule has gone nowhere.
        full = np.where(np.abs(apart - radius[case]) < 1e-7, 0, pairs.contact(nearest, radius[case]))
        answers["full"] = clean(least(np.where(np.isnan(deep), np.nan, full)))
    else:
        answers["full"] = answers["shallow"] = answers["deep"] = []
    print(f"{group['name']}: {len(q)} questions, {len(t)} triangles, {len(case)} pairs", file=sys.stderr)
    return answers


def main():
    with open(sys.argv[1]) as file:
        groups = json.load(file)
    answers = [answer(group) for group in groups]
    with open(sys.argv[2], "w") as file:
        json.dump(answers, file)


main()
