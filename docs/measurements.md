# Numbers measured in the original

[README](../README.md) · [Places](places.md) · [Roadmap](roadmap.md) · **Measured numbers** · [Provenance](provenance.md) · [简体中文](zh-CN/measurements.md)

Rules that no file holds are measured in the running original. This page has the method and the results. The engine goes by these numbers. Where it does not yet, there is a `[ ]` in front.

- [How people walk](#walking)
- [How people jump](#jumping)
- [Walking backwards and sideways, and turning](#directions)
- [How a crowd fights one man](#crowd)
- [Being hit, falling and dying](#hits)
- [Other things](#others)
- [How it was measured](#how)
- [Not measured yet](#open)

<a id="walking"></a>
## How people walk

People without equipment, with an agility of 5 and no athletics. Distances are in metres and speeds in metres a second.

| | Passes | Does not pass |
|---|---|---|
| Height of a step | 0.56 | 0.57 |
| Slope | 61.5 degrees | 64 degrees |
| Lower edge of a beam above the ground | 1.64 | 1.63 |
| Gap between two walls | 0.615 | 0.595 |

- Somebody who walks into a wall stops with the middle of the body 0.355 from it.
- [ ] Up to 0.5, a step does not slow anybody down before it is reached. Getting onto it takes 0.8 to 0.9 seconds, at about 2.4 along the ground. A step of 0.55 slows people down first.

[ ] Speed along the slope on the way up. The same people do 3.2 to 3.4 on level ground:

| Slope | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|
| Speed | 2.35 | 2.24 | 2.17 | 2.15 | 2.04 | 2.24 |

[ ] At 62 degrees people do not stop at once. They become slow all of a sudden. Metres gained in height every second:

| Slope | 61.5 | 62 | 62.5 | 63 | 63.5 | 64 |
|---|---|---|---|---|---|---|
| Height | 1.9 | 0.83 | 0.36 | 0.23 | 0.04 | 0 |

The player with the forward key held down:

| Seconds since the key | 0.1 | 0.2 | 0.3 | 0.4 | 0.5 to 2.0 | 2.2 | 2.5 | 2.8 |
|---|---|---|---|---|---|---|---|---|
| Speed | 0.96 | 1.65 | 2.37 | 2.87 | 2.93 | 3.07 | 3.24 | 3.42 |

After the key is let go, the player stands still in about 0.5 seconds, slower by about 0.7 every 0.1 seconds.

<a id="jumping"></a>
## How people jump

A jump from standing, the same three times: 1.008 metres high and 0.90 seconds in the air. The way is a parabola with a gravity of 9.80 metres a second squared and 4.44 metres a second at the start. The largest difference from it is 4 millimetres.

<a id="directions"></a>
## Walking backwards and sideways, and turning

Worked out from the fights of the foot soldiers: 80 people, all moved by the AI. They move in eight directions, each with a movement of its own, such as `run_backward_left`. Compared with the same man running forwards:

| Direction | Speed, median |
|---|---|
| Running forwards | 1, which is 2.2 to 3.7 m a second for these people |
| Forwards and to a side | 0.85 |
| Left, right | 0.83 |
| Backwards, backwards and to a side | 0.75 |
| Forwards without running | 0.67 |

- In between, they are as fast to the side as forwards or backwards: exactly 45 degrees.
- Turning on the spot has its own movements, `turn_left` and `turn_right`, and reaches about 260 degrees a second. So does turning while walking.
- [ ] The speeds of the player, and what agility and weight do to them all.

<a id="crowd"></a>
## How a crowd fights one man

Swadian infantry, who carry nothing to throw, are ordered to charge a player who stands still. Measured every 0.05 seconds, from 4 seconds after they reach the player to second 30, once for each arrangement.

| Arrangement | Within 1.5 m | Within 3 m | Between neighbours, median | Striking at the same time, median and most | Side with nobody on it |
|---|---|---|---|---|---|
| 15 from the front | 4 | 12 | 0.73 m | 7, 11 | 255 degrees |
| 15 from all sides | 13 | 15 | 0.71 m | 6, 9 | 49 degrees |
| 30 from the front | 3 | 12 | 0.69 m | 10, 20 | 274 degrees |

- They do not go around him. They press on the side that they come from, one close behind the other.
- They do not take turns. Half of the time at least 6 to 10 of them are striking.
- Each one faces the target, with a median error of 1 degree at most.
- Two people are rarely closer than 0.6 m: 1% to 3% of the pairs within 3 m of the player.
- The player does not walk, and is still pushed away: 3 to 6 m when they come from the front, less than 1 m when they come from all sides.
- Whoever has javelins or throwing axes does not come, and throws them from 14 to 20 m away: 3 of 15, when Nord footmen are used.

The people of OpenWarband in the same places, with `cargo run --release -p openwarband-motion --example mob -- examples/figure/man.lua front 15`. All of them come here:

| Arrangement | Within 1.5 m | Within 3 m | Between neighbours, median | Striking at once, median | Open side |
|---|---|---|---|---|---|
| 15 from the front | 7 | 15 | 0.73 m | 3 | 231 degrees |
| 15 from all sides | 14 | 15 | 0.75 m | 7 | 31 degrees |
| 30 from the front | 9 | 24 | 0.73 m | 5 | 178 degrees |

He is pushed 7 to 8 m from the front, and 1 m from all sides. `tests/mob.rs` watches over it, with room for what one measurement cannot say.

<a id="hits"></a>
## Being hit, falling and dying

Forty foot soldiers on two sides fight each other for 45 seconds, recorded 77 times a second: 133 hits and 32 deaths. There are no horses, no kicks and no arrows.

**Being hit**

- From 3 points of damage on, the upper body changes to a movement for being hit, and a strike that is being drawn or released stops. All 63 of those who were striking at that moment stopped.
- With 2 points or less, or when the hit is blocked, nothing happens and the strike goes on. None of 13 stopped.
- This limit is `damage_interrupt_attack_threshold = 3.0` in `module.ini`.
- Which movement it is depends on the place, head, chest, abdomen or legs, and on the side that the hit comes from. The names are like `strike2_chest_front`. They last as long as `actions.txt` says, about 0.55 s.
- The legs go on walking. Nobody staggers or slides.

**Dying**

- First comes a movement for falling, whose name begins with `fall_`. After some time it stops, and the body is handed over to physics. That time is the last number of the movement:

| Movement | Times | Handed over after | Number in `actions.txt` |
|---|---|---|---|
| `fall_chest_front` | 13 | 0.50 s | 0.5 |
| `fall_right_front` | 11 | 1.00 s | 1.0 |
| `fall_body_back` | 3 | 1.78 s | 1.8 |
| `fall_face_hold` | 3 | 0.60 s | 0.6 |
| `fall_abdomen_hold_front`, `fall_head_front` | 1 each | 0.5, 0.80 s | 0.5, 0.8 |

- The body lies still 1.2 to 2.5 s after death, less than 1.3 m from where the man died, with a median of 0.7 m.

**Being knocked down**

Two more fights: one side with maces and hammers, 113 hits, and one side with horsemen, 116 hits.

- Falling is `strike_fall_back_rise`, and takes 1.71 s until the man stands again. `actions.txt` says 1.7. He stays where he is.
- No sword, axe or spear knocked anybody down. Weapons with `itp_can_knock_down` in the table of items do, and not every time: `itm_maul` 3 of 5, `itm_knockdown_mace` 3 of 10, and `itm_mace_4`, `itm_warhammer` and `itm_military_hammer` none of 17 together.
- [ ] How the chance is worked out. There are not enough hits yet to tell.

**Being ridden down**

- 6 of 24 fell, as above. The others stumbled, with the movement `jump_end` and no damage.
- Nobody is pushed away: they moved less than 0.1 m in the half second after it.

**How many one strike hits**

- In 133 hits, no strike hit two people.

<a id="others"></a>
## Other things

- Water is at -0.3 metres in the three outdoor scenes that were measured. A scene without water gives -100.
- The angle of the camera goes by the height of the picture. A wider window shows more to the sides, and the same above and below.
- Tufts of grass are in the same places when a scene is entered twice.

<a id="how"></a>
## How it was measured

Warband 1.174 with WSE2 1.1.5.9 (64-bit) and the original module. Only public script operations are used: they put props there, let people walk to a place, and read where they are with every picture.

The terrain slopes, so a level plate lies 4 metres above it. Eight to ten people walk side by side, each in a lane. Slopes, heights and the width of gaps were measured from above in the game. Slopes and heights differ from what was asked for by less than 0.1 degrees and 2 millimetres. The scene is entered anew for each thing, because a prop that is moved away leaves its collision behind.

What the player does comes from real keys: forward held for 3 seconds, and jump pressed three times.

<a id="open"></a>
## Not measured yet

- [ ] What agility, athletics and the weight of equipment do to the speed. With the same setup, some people walk at about 3.5 and others run at more than 7. How the game chooses is not clear.
- [ ] Horses.
- [ ] Damage.
