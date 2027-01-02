# Numbers measured in the original

[README](../README.md) · [Places](places.md) · [Roadmap](roadmap.md) · **Measured numbers** · [Provenance](provenance.md) · [简体中文](zh-CN/measurements.md)

The files of Warband do not say everything about how fast people walk, how high they jump or what they do when they are hit. The numbers here were measured in the running game: Warband 1.174 with WSE2 1.1.5.9 (64-bit) and the original module.

The engine goes by the rules of the original. The numbers here are a check of them: each section says what the rules give for the same case. Where both differ and nobody knows why yet, there is a `[ ]`.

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

Their size was not read. A beam at 1.635 fits people of 0.92 of the usual size, and the numbers by the rule are for those.

| | Passes | Does not pass | By the rule |
|---|---|---|---|
| Height of a step | 0.56 | 0.57 | From 0.39 on, an edge touches the round lower end of the body. In this engine the body gets over 0.46 |
| Slope | 61.5 degrees | 64 degrees | None is too steep by itself. From 64.2 degrees on, the lower end of the body touches it |
| Lower edge of a beam above the ground | 1.64 | 1.63 | 1.634 |
| Gap between two walls | 0.615 | 0.595 | 0.6 |

- [ ] Steps between 0.46 and 0.56 stop these people in this engine, and did not in the original. The rule says that the round end slides up a little, and not how far.
- [ ] Somebody who walks into a wall stopped with the middle of the body 0.355 from it. By the rule it is 0.3.
- A step of up to 0.5 slows nobody down before it is reached. Getting onto it takes 0.8 to 0.9 seconds, at about 2.4 along the ground. By the rule people lose up to 45 in 100 of their speed while they come up, and they come up by 4.5 metres a second at most.

Speed along the slope on the way up, for people who have run for three seconds:

| Slope | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|
| Measured | 2.35 | 2.24 | 2.17 | 2.15 | 2.04 | 2.24 |
| By the rule | 2.35 | 2.25 | 2.18 | 2.14 | 2.14 | 2.18 |

From 62 degrees on people got up much slower all at once, and only 64 degrees stopped them. Metres gained in height every second:

| Slope | 61.5 | 62 | 62.5 | 63 | 63.5 | 64 |
|---|---|---|---|---|---|---|
| Height | 1.9 | 0.83 | 0.36 | 0.23 | 0.04 | 0 |

The player, with the forward key held down for 3 seconds:

| Seconds since the key | 0.1 | 0.2 | 0.3 | 0.4 | 0.5 to 2.0 | 2.2 | 2.5 | 2.8 |
|---|---|---|---|---|---|---|---|---|
| Measured | 0.96 | 1.65 | 2.37 | 2.87 | 2.93 | 3.07 | 3.24 | 3.42 |
| By the rule | 0.73 | 1.47 | 2.20 | 2.93 | 2.96 | 3.08 | 3.26 | 3.44 |

After the key is let go, the player loses about 0.7 every 0.1 seconds and stands still after about 0.5 seconds. By the rule it is 0.73, and 0.47 seconds.

<a id="speed"></a>
## Running speed

How fast an infantryman runs straight ahead on level ground follows from his agility, athletics and the weight of his things. After three seconds on his way it is, in metres a second:

```text
1.2 × 2.5 × (0.9 + (0.7 × agility + 3 × athletics + 25) × 0.7 ÷ (weight + 70))
```

The weapon in his hand adds 2.5 × weight × length to the weight. With `can_run_faster_with_skills = 1` in `module.ini`, agility and athletics count for more, and so does the weight.

| Agility | Athletics | Weight | Measured | By the rule |
|---|---|---|---|---|
| 24 | 5 | 0 | 4.36 | 4.40 |
| 10 | 9 | 0 | 4.41 | 4.47 |
| 10 | 0 | 11 | 3.52 | 3.53 |
| 10 | 0 | 24 | 3.40 | 3.41 |
| 10 | 5 | 11 | 3.90 | 3.92 |
| 10 | 5 | 24 | 3.74 | 3.75 |

<a id="jumping"></a>
## Jumping

The player jumped three times from standing, with the same result: 1.008 metres high and 0.90 seconds in the air, on a parabola that starts at 4.44 metres a second. By the rule a jump begins with 4.5 metres a second, and with a gravity of 9.8 metres a second squared and the air it gets to 1.026 metres and takes 0.92 seconds.

<a id="directions"></a>
## Walking backwards and sideways, and turning

These are 80 foot soldiers in a fight, all moved by the AI. They move in eight directions, each with an action of its own, such as `run_backward_left`. Their speed, compared with the same man running forwards:

| Direction | Speed, median | By the rule |
|---|---|---|
| Running forwards | 1, which is 2.2 to 3.7 m a second for these people | 1, and 1.2 after three seconds |
| Forwards and to a side | 0.85 | 0.83 |
| Left, right | 0.83 | 0.81 |
| Backwards, backwards and to a side | 0.75 | 0.75 |
| Forwards without running | 0.67 | 0.6 |

A diagonal is exactly 45 degrees. Turning on the spot uses `turn_left` and `turn_right` and reaches about 260 degrees a second, and so does turning while walking. By the rule the computer turns by 276 degrees a second at most, when its body is 55 degrees away from where it looks.

<a id="crowd"></a>
## A crowd against one man

Swadian infantry with nothing but melee weapons are ordered to charge a player who stands still. The numbers are from second 4 after they reach the player to second 30, taken every 0.05 seconds, in one fight for each arrangement.

| Arrangement | Within 1.5 m | Within 3 m | Between neighbours, median | Striking at the same time, median and most | Side with nobody on it |
|---|---|---|---|---|---|
| 15 from the front | 4 | 12 | 0.73 m | 7, 11 | 255 degrees |
| 15 from all sides | 13 | 15 | 0.71 m | 6, 9 | 49 degrees |
| 30 from the front | 3 | 12 | 0.69 m | 10, 20 | 274 degrees |

In this engine, with people who have the same sword and shield, without armor:

| Arrangement | Within 1.5 m | Within 3 m | Between neighbours, median | Striking at the same time, median | Side with nobody on it |
|---|---|---|---|---|---|
| 15 from the front | 4 | 11 | 0.74 m | 3 | 285 degrees |
| 15 from all sides | 13 | 15 | 0.74 m | 9 | 30 degrees |
| 30 from the front | 5 | 15 | 0.74 m | 4 | 235 degrees |

By the rule nobody waits behind a friend, and nobody pushes anybody aside: whoever goes loses only the part of his step that leads into somebody else. Two people on foot are 0.74 metres apart.

- They press on the side that they come from, one close behind the other, and do not go around the player.
- They do not take turns. Half of the time at least 6 to 10 of them are striking.
- Each one faces the target, with a median error of 1 degree at most.
- Of those within 3 m, only 1% to 3% are closer than 0.6 m to somebody else.
- [ ] The player is pushed away without walking: 3 to 6 m when they come from the front, less than 1 m when they come from all sides. By the rule only blows do that.
- [ ] Fewer strike at the same time here than in the original when they come from the front.
- Whoever has javelins or throwing axes stays 14 to 20 m away and throws them. With Nord footmen, that is 3 of 15.

<a id="health"></a>
## Maximum health

By the rule it is 35 + strength + 2 × Ironflesh, whatever the strength is.

| Strength | Ironflesh | Original | By the rule |
|---:|---:|---:|---:|
| 7 | 5 | 52 | 52 |
| 30 | 10 | 85 | 85 |
| 63 | 10 | 105 | 118 |

- [ ] The last one does not fit, and nothing in the rule explains it.

<a id="hits"></a>
## Being hit, falling and dying

Forty foot soldiers on two sides fight each other for 45 seconds, recorded 77 times a second, without horses, kicks or arrows. There were 133 hits and 32 deaths, and no strike hit two people.

<a id="striking"></a>
### The time between strikes

All 40 are moved by the AI and have weapons for one hand or both. The numbers are seconds:

| | First quarter | Median | Third quarter |
|---|---|---|---|
| From raising the weapon to the strike | 0.40 | 0.44 | 0.47 |
| From the end of a strike to raising the weapon again | 0.40 | 0.68 | 1.12 |
| From one strike to the next | 1.78 | 1.89 | 2.04 |

By the rule, raising a weapon takes the 0.35 seconds of `actions.txt`, divided by the speed of the weapon. With 100 and a proficiency of 100 that is 0.35. Whoever keeps it longer may do so, and hits harder for that.

- [ ] How long the AI waits is not by the rules yet, and neither is that 247 of 497 times that a weapon was raised did not end in a strike. Mostly it was raised again in another direction.

<a id="struck"></a>
### Being hit

| Measured | By the rule |
|---|---|
| From 3 points of damage on, whoever is hit stops his own strike: 63 of 63. With 2 or less he does not: 0 of 13 | So it is, with the limit `damage_interrupt_attack_threshold`, which Native sets to 3. Where several people play it is `damage_interrupt_attack_threshold_mp` |
| The upper body changes to an action such as `strike2_chest_front`, by the place and the side of the hit, for about 0.55 s | The same names, and from behind always the one for the back. They last as long as `actions.txt` says |
| The legs go on walking. Nobody staggers or slides | That holds for swords, axes and maces. From 15 points on, 3 in 10 are pushed a little, half of those whom a spear hits stagger and stop, and so do those whom an arrow hits hard |

<a id="dying"></a>
### Dying

An action whose name begins with `fall_` comes first. After some time it stops, and physics takes over the body. That time is the last number of the action in `actions.txt`:

| Action | Times | Handed over after | Number in `actions.txt` | When, by the rule |
|---|---|---|---|---|
| `fall_chest_front` | 13 | 0.50 s | 0.5 | Everything else |
| `fall_right_front` | 11 | 1.00 s | 1.0 | A strike hits the right side |
| `fall_body_back` | 3 | 1.78 s | 1.8 | From behind |
| `fall_face_hold` | 3 | 0.60 s | 0.6 | The head from the front, 7 times in 10 |
| `fall_head_front` | 1 | 0.80 s | 0.8 | The head from the front, 3 times in 10 |
| `fall_abdomen_hold_front` | 1 | 0.5 s | 0.5 | The hips or the abdomen |

The body lies still 1.2 to 2.5 s after death, less than 1.3 m from where the man died, with a median of 0.7 m.

<a id="knocked-down"></a>
### Being knocked down

This section and the next one come from two more fights: one in which a side had maces and hammers, with 113 hits, and one in which a side had horsemen, with 116 hits.

Falling is `strike_fall_back_rise`. It takes 1.71 s until the man stands again, and `actions.txt` says 1.7. By the rule, a blunt weapon with `itp_can_knock_down` throws somebody down if it hits harder than 20 points, and more often the harder it hits and the heavier it is. No other weapon does.

| Weapon | Hits | Falls | By the rule, at most |
|---|---:|---:|---:|
| `itm_maul` | 5 | 3 | 30 in 100, from 40 points on |
| `itm_knockdown_mace` | 10 | 3 | 17 in 100 |
| `itm_mace_4`, `itm_warhammer`, `itm_military_hammer`, together | 17 | 0 | 30 in 100 for the heaviest of them |

With so few hits, chance alone brings about a difference like this.

<a id="ridden-down"></a>
### Being ridden down

Horses ran into people 24 times. 6 of them fell, just as when they are knocked down. The other 18 stumbled, with the action `jump_end` and no damage. In the half second after it, people moved less than 0.1 m.

By the rule, whoever is hit harder than 10 points falls. Everybody else is thrown straight up at 1 metre a second, which ends with `jump_end` when he comes down.

<a id="others"></a>
## Water, camera and grass

- Water is at -0.3 metres in the three outdoor scenes that were measured. A scene without water gives -100.
- The angle of the camera goes by the height of the picture. A wider window shows more to the sides, and the same above and below.
- Tufts of grass are in the same places when a scene is entered twice.
