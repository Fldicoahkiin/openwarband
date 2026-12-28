"""Judges what the engine did with one movement after another.

    python pairs.py <folder> <model.glb> <bone>...

The folder has `places.bin`, 32-bit numbers for every step (the root as x, y, z and its angle, the
number of the movement and its second, whether each foot stands, then the place of every bone), and
`plays.json`, which says where each play starts and when its second movement begins.

A joint keeps its course if it goes on with the speed that it has. How far it is beside that after one
step is measured from the root, as the tests of the mod do it, once in the directions of the world and
once in those of the figure, of which the smaller counts. The movements are played here once more,
from the file and without the engine, so that what they do by themselves can be told from what the
engine adds.
"""

import json
import sys
from pathlib import Path

import numpy as np

from clips import RATE, Model, standing

CALM, CHANGE, JUST = 0.033, 0.062, 0.10  # metres, metres, seconds after a change
JUMP = 0.15  # metres that a single joint is beside its course in a step, for a jump
SLIP = 0.005  # metres in one step
SPEED = 0.02  # metres, at the very step in which the movement changes


def turned(v, angle):
    c, s = np.cos(-angle), np.sin(-angle)
    return np.stack([c * v[..., 0] - s * v[..., 1], s * v[..., 0] + c * v[..., 1], v[..., 2]], axis=-1)


def beside(p):
    return p[2:] - 2 * p[1:-1] + p[:-2]


def main(folder, path, names):
    model = Model(path)
    bones = [model.index[n] for n in names]
    toes = [names.index("toe.R"), names.index("toe.L")]
    movements = list(model.movements.values())
    root = model.index["root"]
    numbers = np.fromfile(Path(folder) / "places.bin", "<f4").astype(float)
    plays = json.loads((Path(folder) / "plays.json").read_text())
    width = 8 + 3 * len(names)
    # Every movement by itself, at 240 looks a second, seen from its root.
    alone, drifts = {}, {}
    for m in movements:
        times = np.linspace(0, m.length, max(int(m.length * 240) + 1, 2))
        poses = np.array([model.places(m.locals(model, t)) for t in times])
        alone[m.name] = times, poses[:, bones] - poses[:, [root]] * [1, 1, 0]
        # How far each toe goes in a step in the file itself, at each of these times.
        ago = np.maximum(np.arange(len(times)) - round(240 / RATE), 0)
        toe = poses[:, [bones[t] for t in toes], :2]
        drifts[m.name] = np.linalg.norm(toe - toe[ago], axis=2)
    worst, wrong = {}, {}
    stands = steps = jumps = 0

    def note(what, value, limit, label):
        if value > worst.get(what, (-1, ""))[0]:
            worst[what] = value, label
        if limit is not None and value > limit:
            wrong.setdefault(what, []).append((value, label))

    # Steps in which the file says that a foot stands, whatever the engine says: soon after a change,
    # when a foot may still be on its way to its place, and later.
    # Who lies has his feet on the ground as well, and nothing holds them there.
    file_says = {"within 0.75 s of a change": [], "later, upright": [], "later, lying": []}
    hips = names.index("pelvis")
    for play in plays:
        label = f"{play['first']} > {play['second']} at {play['moment']}"
        data = numbers[play["from"]:play["from"] + play["steps"] * width].reshape(-1, width)
        change, places = play["change"], data[:, 8:].reshape(len(data), -1, 3)
        steps += len(data)
        seen = places - data[:, None, :3]
        own = turned(seen, np.repeat(data[:, 3:4], places.shape[1], axis=1))
        one, two = (np.linalg.norm(beside(p), axis=2) for p in (seen, own))
        off = np.minimum(one.mean(axis=1), two.mean(axis=1))
        # What the movement that is played does by itself at these moments.
        by_itself = np.zeros_like(own)
        for n, (number, t) in enumerate(data[:, 4:6]):
            times, poses = alone[movements[int(number)].name]
            at = np.clip(t / times[-1] * (len(times) - 1) if times[-1] > 0 else 0, 0, len(times) - 1)
            i = min(int(at), len(times) - 2)
            by_itself[n] = poses[i] + (poses[i + 1] - poses[i]) * (at - i)
        same = (data[2:, 4] == data[1:-1, 4]) & (data[1:-1, 4] == data[:-2, 4])
        same[change - 2:change] = False  # the same movement may begin anew
        # The part that goes beyond it. Directions are left out, because a figure that is still leaning
        # over does everything in another one.
        alone_off = np.linalg.norm(beside(by_itself), axis=2)
        its, one_joint = alone_off.mean(axis=1), alone_off.max(axis=1)
        added = np.minimum(*(np.maximum(p - alone_off, 0).mean(axis=1) for p in (one, two)))
        for n in range(max(change - 2, 0), len(off)):
            since = (n + 2 - change) / RATE
            kind = "change" if 0 <= since <= JUST else "calm"
            if since < 0:
                continue
            note(f"beside, {kind}", off[n], None, label)
            if same[n]:
                # Where joints jump in the file itself, it cannot be told what the engine adds.
                if its[n] < CALM and one_joint[n] < JUMP:
                    note(f"added, {kind}", added[n], CHANGE if kind == "change" else CALM, label)
                else:
                    jumps += 1
                    note("added where the file jumps", added[n], None, label)
                if its[n] < (CHANGE if kind == "change" else CALM) / 2:
                    note(f"beside where the file is calm, {kind}", off[n], None, label)
            if n + 2 == change:
                # A movement that jumps in its file just before the change hands on a wild speed.
                calm = max(one_joint[n - 3:n]) < JUMP
                note("speed" if calm else "speed after a jump in the file", off[n], SPEED if calm else None, label)
        for leg, toe in enumerate(toes):
            stood, ball = data[:, 6 + leg] > 0, places[:, toe]
            both = stood[1:] & stood[:-1]
            slip = np.linalg.norm(ball[1:, :2] - ball[:-1, :2], axis=1)
            stands += int(both.sum())
            if both.any():
                note("slip", slip[both].max(), SLIP, label)
            # Feet that brush along the ground without being said to stand.
            low = (ball[1:, 2] < 0.034) & (ball[:-1, 2] < 0.034) & ~both
            way = run = 0.0
            for brushed, far in zip(low[change - 1:], slip[change - 1:]):
                run = run + far if brushed else 0.0
                way = max(way, run)
            note("brush", way, None, label)
            # Where the file says that the foot stands, in the second half of a movement.
            movement = movements[int(data[-1, 4])]
            side = ("right", "left")[leg]
            before = max(change, 1)
            for n in range(before, len(data)):
                goes_on = data[n, 4] == data[n - 1, 4] and data[n, 5] > data[n - 1, 5]
                if not (goes_on and all(standing(movements[int(data[k, 4])], side, data[k, 5]) for k in (n - 1, n))):
                    continue
                name = movements[int(data[n, 4])].name
                at = min(int(data[n, 5] * 240), len(drifts[name]) - 1)
                pose = "upright" if by_itself[n, hips, 2] > 0.55 else "lying"
                when = f"later, {pose}" if n - change > 45 else "within 0.75 s of a change"
                file_says[when].append((slip[n - 1], drifts[name][at, leg], bool(both[n - 1]), name, label))
            late = [n for n in range(change + 45, len(data)) if data[n, 4] == data[-1, 4] and standing(movement, side, data[n, 5])]
            count = sum(1 for n in late if stood[n])
            if late:
                note("stands in the file but not here, share", 1 - count / len(late), None, label)
    print(f"{Path(path).stem}: {len(plays)} plays, {steps} steps, {stands} steps of a standing foot, {jumps} steps in which the file jumps")
    for when, all_ in file_says.items():
        moves, own, held = (np.array([a[k] for a in all_]) for k in range(3))
        print(
            f"   the file says a foot stands, {when}: {len(all_)} steps, held in {held.mean() * 100:.2f} %; "
            f"it moves {np.median(moves) * 1000:.2f} mm in a step in the middle, {np.quantile(moves, 0.99) * 1000:.2f} mm in 99 of 100, "
            f"{moves.max() * 1000:.1f} mm at most, over 5 mm in {(moves > SLIP).mean() * 100:.2f} %; "
            f"in the file {np.median(own) * 1000:.2f}, {np.quantile(own, 0.99) * 1000:.2f}, {own.max() * 1000:.1f} mm, {(own > SLIP).mean() * 100:.2f} %"
        )
        far = {}
        for move, _, _, name, _ in all_:
            if move > SLIP:
                far[name] = far.get(name, 0) + 1
        print("      over 5 mm: " + ", ".join(f"{k} {v}" for k, v in sorted(far.items(), key=lambda kv: -kv[1])[:8]))
    for what, (value, label) in sorted(worst.items()):
        unit = f"{value * 100:8.2f} cm" if "share" not in what else f"{value * 100:8.0f} %"
        print(f"   {what:42} {unit}  {label}")
    for what, all_ in wrong.items():
        into = {}
        for _, label in all_:
            into[label.split(" at ")[0].split(" > ")[1]] = into.get(label.split(" at ")[0].split(" > ")[1], 0) + 1
        print(f"WRONG {what}: {len(all_)} times, into {', '.join(f'{k} {v}' for k, v in sorted(into.items(), key=lambda kv: -kv[1]))}")
        shown = set()
        for value, label in sorted(all_, reverse=True):
            second = label.split(" at ")[0].split(" > ")[1]
            if second not in shown and len(shown) < 8:
                shown.add(second)
                print(f"      {value * 100:.2f} cm  {label}")
    return not wrong


if __name__ == "__main__":
    sys.exit(0 if main(sys.argv[1], sys.argv[2], sys.argv[3:]) else 1)
