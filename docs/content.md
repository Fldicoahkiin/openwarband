# Models, animation and effects

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · **Models, animation and effects** · [AI interface](ai.md) · [Provenance](provenance.md) · [中文](zh-CN/content.md)

What WSE3 cares about most is that models, animation and effects are easy to make and easy to control in the game. This page describes what an author sees.

- [Put a file in and use it](#files)
- [Animation](#animation)
- [Effects](#effects)
- [Shaders](#shaders)
- [Tuning while playing](#tuning)
- [Why it is like this](#decisions)

<a id="files"></a>
## Put a file in and use it

- Models are GLB files. Mesh, skeleton, skin, actions, morphs and textures come from one file. A skeleton can have any number of bones and does not have to match the human one. BRF files of the original are read as before.
- There is no conversion step. The engine makes its own cache the first time it reads a file.
- When a file changes, the running game switches to the new one at once. That goes for models, textures, animation, effects, shaders and scripts alike.
- When a file is broken, the last good version stays, and the message says which file, where, and what to do.

<a id="animation"></a>
## Animation

One text file describes how a character moves:

| Part | Does |
|---|---|
| States | Play an action, or mix several by speed and direction |
| Transitions | From where to where, when they are allowed, how long they take |
| Layers | Upper body, face and additions play apart from the legs |
| Events | Sent at a moment of an action: a step, the start and end of damage, an effect, a sound |
| Movement | Driven by the action, or by code with the action keeping up |
| Corrections | Feet on the ground, hands on the weapon, the head toward a target |
| Physics | A blow pushes some bones, a fallen body goes limp and gets up again |

**Any action can follow any other smoothly.** A new action starts at once, and what is left of the old one, the difference in pose and in speed, fades within a short time. Neither jumps, and nobody has to make a transition for every pair of actions. A special one can still be added where it is wanted.

**Code states intentions, never frames.** It sends "attack left" or "jump", or changes a parameter such as speed, and the graph decides how to get there. Code can always ask which state a character is in, how far along it is, and whether the next move can follow. Input that comes early is kept for a moment and is not lost.

Every direction of attack of every character and weapon can be given another action, and be reset at any time.

<a id="effects"></a>
## Effects

An effect is a text file too, with several things on one timeline:

- Particles, computed on the graphics card, that can collide with the ground
- Trails that hang on bones, with adjustable shape, width and tearing
- Marks on the ground and walls, such as cracks and blood
- Lights, screen effects, camera shake, slow motion
- Sounds

Every value can depend on a parameter: the size of a crack on the speed of a landing, the reach of a glow on the charge. A curve says how. Animation events or code start an effect and hand over its parameters.

<a id="shaders"></a>
## Shaders

There are three levels, each with more freedom than the one before:

| Level | What to write | Good for |
|---|---|---|
| Material parameters | Color, metalness, textures, and no code | Most models |
| Surface function | A few lines of WGSL that return color, normal, glow and movement of vertices | Flowing dark matter, dissolving, wind |
| A pass of your own | Whole shaders and the images they need | Full-screen effects, special rendering |

Everything the engine has can be used: depth, normals, motion, lights, shadows, time, and parameters of each object. One source runs on Vulkan and Direct3D 11. It is checked when it is loaded, and an error names the line. What Direct3D 11 cannot do needs a stated alternative.

<a id="tuning"></a>
## Tuning while playing

Every adjustable parameter of the engine, animation, effects and plugins is listed in one place, with its name, unit, range, default and description.

- A panel in the game has sliders for them, and the result shows at once.
- An AI reads and changes the same parameters over [MCP](ai.md) and gets pictures back to check.
- Good values are saved to the file they came from, and only the ones that changed.
- For each value it can be seen who set it. The order is fixed: engine, module, plugins, player.

A preview program works without the game. It opens a model, an action or an effect, loops it, steps through it, or writes a series of pictures.

<a id="decisions"></a>
## Why it is like this

| Question | Choice | Not chosen |
|---|---|---|
| Model format | GLB. The common modeling programs export it, its specification is public, and one file holds everything | FBX has no public specification, and OpenBRF Studio imports it. A format of our own would need an exporter for every program |
| Where an animation graph lives | A text file. It can be compared and merged, and an AI can edit it | Only a graphical editor: pleasant to look at, but hard to merge or to change with a script. An editor comes later and works on the same files |
| Following one action with another | Fading out the difference in pose and speed | Cross-fading computes two actions at once, blurs their poses and jumps in speed. Transitions made for each pair grow with the square of the number of actions |
| Source of actions | Skeletal animation | Storing vertices for each frame takes hundreds of megabytes for one character and allows no transitions |
