# Numbers measured in the original

[README](../README.md) · [Places](places.md) · [Roadmap](roadmap.md) · **Measured numbers** · [Provenance](provenance.md) · [简体中文](zh-CN/measurements.md)

The files of Warband do not say everything about how fast people walk, how high they jump or what they do when they are hit. The numbers here were measured in the running game: Warband 1.174 with WSE2 1.1.5.9 (64-bit) and the original module.

The engine already goes by them for walking, jumping and the speed of turning, except where there is a `[ ]`. What can be changed is in the [`walk`](parameters.md#walk) parameters.

- [ ] Walking backwards and sideways, the effect of agility, athletics and weight on speed, a crowd against one man, and being hit and falling in [battles](roadmap.md#order) go by the numbers on this page too.

Contents:

- [Walking](#walking)
- [Running speed](#speed)
- [Jumping](#jumping)
- [Walking backwards and sideways, and turning](#directions)
- [A crowd against one man](#crowd)
- [Maximum health](#health)
- [Being hit, falling and dying](#hits)
- [Water, camera and grass](#others)

<a id="walking"></a>
## Walking

These are people without equipment, with an agility of 5 and no athletics. Distances in this section are in metres and speeds in metres a second. Slopes are right to 0.1 degrees and heights to 2 millimetres.

| | Passes | Does not pass |
|---|---|---|
| Height of a step | 0.56 | 0.57 |
| Slope | 61.5 degrees | 64 degrees |
| Lower edge of a beam above the ground | 1.64 | 1.63 |
| Gap between two walls | 0.615 | 0.595 |

- Somebody who walks into a wall stops with the middle of the body 0.355 from it.
- A step of up to 0.5 slows nobody down before it is reached. Getting onto it takes 0.8 to 0.9 seconds, at about 2.4 along the ground.
- [ ] A step of 0.55 slows people down before they reach it.

Speed along the slope on the way up. On level ground the same people do 3.2 to 3.4:

| Slope | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|
| Speed | 2.35 | 2.24 | 2.17 | 2.15 | 2.04 | 2.24 |

[ ] From 62 degrees on people still get up, but suddenly much slower, and only 64 degrees stop them. Metres gained in height every second:

| Slope | 61.5 | 62 | 62.5 | 63 | 63.5 | 64 |
|---|---|---|---|---|---|---|
| Height | 1.9 | 0.83 | 0.36 | 0.23 | 0.04 | 0 |

The player, with the forward key held down for 3 seconds:

| Seconds since the key | 0.1 | 0.2 | 0.3 | 0.4 | 0.5 to 2.0 | 2.2 | 2.5 | 2.8 |
|---|---|---|---|---|---|---|---|---|
| Speed | 0.96 | 1.65 | 2.37 | 2.87 | 2.93 | 3.07 | 3.24 | 3.42 |

After the key is let go, the player loses about 0.7 every 0.1 seconds and stands still after about 0.5 seconds.

<a id="speed"></a>
## Running speed

How fast an infantryman runs straight ahead on level ground follows from his agility, athletics and the weight of his things, in metres a second:

```text
0.0291 × (90 + (28 + 0.7 × agility + 3 × athletics) ÷ (1 + weight ÷ 80))
```

A point of athletics is worth a little more than four points of agility. Weight costs more speed the more athletics people have. At agility 30 and athletics 10, they are about 1% slower than this says.

| Agility | Athletics | Weight | Original | By the formula |
|---|---|---|---|---|
| 24 | 5 | 0 | 4.36 | 4.36 |
| 10 | 9 | 0 | 4.41 | 4.42 |
| 10 | 0 | 11 | 3.52 | 3.51 |
| 10 | 0 | 24 | 3.40 | 3.40 |
| 10 | 5 | 11 | 3.90 | 3.90 |
| 10 | 5 | 24 | 3.74 | 3.74 |

<a id="jumping"></a>
## Jumping

The player jumped three times from standing, with the same result: 1.008 metres high and 0.90 seconds in the air. The path is a parabola that starts at 4.44 metres a second under a gravity of 9.80 metres a second squared, and the jump is never more than 4 millimetres away from it.

<a id="directions"></a>
## Walking backwards and sideways, and turning

These are 80 foot soldiers in a fight, all moved by the AI. They move in eight directions, each with an action of its own, such as `run_backward_left`. Their speed, compared with the same man running forwards:

| Direction | Speed, median |
|---|---|
| Running forwards | 1, which is 2.2 to 3.7 m a second for these people |
| Forwards and to a side | 0.85 |
| Left, right | 0.83 |
| Backwards, backwards and to a side | 0.75 |
| Forwards without running | 0.67 |

A diagonal is exactly 45 degrees. Turning on the spot uses `turn_left` and `turn_right` and reaches about 260 degrees a second, and so does turning while walking.

<a id="crowd"></a>
## A crowd against one man

Swadian infantry with nothing but melee weapons are ordered to charge a player who stands still. The numbers are from second 4 after they reach the player to second 30, taken every 0.05 seconds, in one fight for each arrangement.

| Arrangement | Within 1.5 m | Within 3 m | Between neighbours, median | Striking at the same time, median and most | Side with nobody on it |
|---|---|---|---|---|---|
| 15 from the front | 4 | 12 | 0.73 m | 7, 11 | 255 degrees |
| 15 from all sides | 13 | 15 | 0.71 m | 6, 9 | 49 degrees |
| 30 from the front | 3 | 12 | 0.69 m | 10, 20 | 274 degrees |

- They press on the side that they come from, one close behind the other, and do not go around the player.
- They do not take turns. Half of the time at least 6 to 10 of them are striking.
- Each one faces the target, with a median error of 1 degree at most.
- Of those within 3 m, only 1% to 3% are closer than 0.6 m to somebody else.
- The player is pushed away without walking: 3 to 6 m when they come from the front, less than 1 m when they come from all sides.
- Whoever has javelins or throwing axes stays 14 to 20 m away and throws them. With Nord footmen, that is 3 of 15.
<a id="health"></a>
## Maximum health

35 + strength + 2 × Ironflesh. A troop with a strength of 63 gets only 50 for strength.

<a id="hits"></a>
## Being hit, falling and dying

Forty foot soldiers on two sides fight each other for 45 seconds, recorded 77 times a second, without horses, kicks or arrows. There were 133 hits and 32 deaths, and no strike hit two people.

<a id="striking"></a>
### The time between strikes

All 40 are moved by the AI and have weapons for one hand or both. The numbers are seconds:

| | First quarter | Median | Third quarter |
|---|---|---|---|
| From raising the weapon to the strike, for which the movement itself takes 0.35 | 0.40 | 0.44 | 0.47 |
| From the end of a strike to raising the weapon again | 0.40 | 0.68 | 1.12 |
| From one strike to the next | 1.78 | 1.89 | 2.04 |

- [ ] Of 497 times that a weapon was raised, 247 did not end in a strike. Mostly it was raised again in another direction.

<a id="struck"></a>
### Being hit

- From 3 points of damage on, the upper body changes to an action for being hit, and a strike that is being drawn or released stops. All 63 who were striking at that moment stopped.
- With 2 points or less, or when the hit is blocked, nothing happens and the strike goes on. None of 13 stopped.
- This limit is `damage_interrupt_attack_threshold = 3.0` in `module.ini`.
- The action depends on where the hit lands, on the head, chest, abdomen or legs, and on whether it comes from the front, the back, the left or the right. The names are like `strike2_chest_front`. They last as long as `actions.txt` says, about 0.55 s.
- The legs go on walking. Nobody staggers or slides.

<a id="dying"></a>
### Dying

An action whose name begins with `fall_` comes first. After some time it stops, and physics takes over the body. That time is the last number of the action in `actions.txt`:

| Action | Times | Handed over after | Number in `actions.txt` |
|---|---|---|---|
| `fall_chest_front` | 13 | 0.50 s | 0.5 |
| `fall_right_front` | 11 | 1.00 s | 1.0 |
| `fall_body_back` | 3 | 1.78 s | 1.8 |
| `fall_face_hold` | 3 | 0.60 s | 0.6 |
| `fall_abdomen_hold_front`, `fall_head_front` | 1 each | 0.5, 0.80 s | 0.5, 0.8 |

The body lies still 1.2 to 2.5 s after death, less than 1.3 m from where the man died, with a median of 0.7 m.

<a id="knocked-down"></a>
### Being knocked down

This section and the next one come from two more fights: one in which a side had maces and hammers, with 113 hits, and one in which a side had horsemen, with 116 hits.

Falling is `strike_fall_back_rise`. It takes 1.71 s until the man stands again, and `actions.txt` says 1.7. He stays where he is. No sword, axe or spear knocked anybody down. Weapons with `itp_can_knock_down` in the table of items do, though not every time:

| Weapon | Hits | Falls |
|---|---:|---:|
| `itm_maul` | 5 | 3 |
| `itm_knockdown_mace` | 10 | 3 |
| `itm_mace_4`, `itm_warhammer`, `itm_military_hammer`, together | 17 | 0 |

<a id="ridden-down"></a>
### Being ridden down

Horses ran into people 24 times. 6 of them fell, just as when they are knocked down. The other 18 stumbled, with the action `jump_end` and no damage. In the half second after it, people moved less than 0.1 m.

<a id="others"></a>
## Water, camera and grass

- Water is at -0.3 metres in the three outdoor scenes that were measured. A scene without water gives -100.
- The angle of the camera goes by the height of the picture. A wider window shows more to the sides, and the same above and below.
- Tufts of grass are in the same places when a scene is entered twice.
