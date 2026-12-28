# Models, animation and effects

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · **Models, animation and effects** · [AI interface](ai.md) · [Provenance](provenance.md) · [中文](zh-CN/content.md)

What WSE3 cares about most is that models, animation and effects are easy to make and easy to control in the game. This page describes what an author sees.

- [Put a file in and use it](#files)
- [Animation](#animation)
- [Changing a skeleton while it runs](#skeleton)
- [Body physics](#body)
- [MMD models and motions](#mmd)
- [Effects](#effects)
- [Shaders](#shaders)
- [Tuning while playing](#tuning)
- [Why it is like this](#decisions)

<a id="files"></a>
## Put a file in and use it

- Models are GLB files. Mesh, skeleton, skin, actions, morphs and textures come from one file. A skeleton can have up to 65,535 bones and does not have to match the human one.
- PMX models and VMD motions of MikuMikuDance work directly too, see [below](#mmd). BRF files of the original are read as before.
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

<a id="skeleton"></a>
## Changing a skeleton while it runs

The skeleton in a model file is only how a character starts. Each one can be changed on its own while the game runs. A change counts from the next step, the model is not read again, and other characters with the same model stay as they are.

| What can change | For example |
|---|---|
| What moves a bone | The action, physics, code, or a mix of them. A wounded arm hangs down while the rest goes on |
| Shown or hidden | The skin of a hidden bone is not drawn and can no longer be hit |
| Parents | Bones can be added, removed and moved to another parent: a tentacle grows, a weapon goes from the hand to the back |
| Constraints | Added, removed, and changed in strength and range at any time: fixed, hinge, ball joint with limits, spring, IK, look at, follow |

A constraint can connect two characters, or a character and an object. Holding an enemy, riding on somebody and being tied to a rope are all the same thing. It can also break under too much force and send an event.

**Severed limbs** are made of these. The cut goes through a bone, the body hides that part, and the part becomes an object of its own with the pose and speed it had. A material closes the cut. The other actions go on, and the animation graph knows what is missing and can use other actions.

### A step of your own anywhere

A character is computed in a fixed order:

```text
input → intention → animation graph → layers → constraints and corrections → body physics → skinning → drawing
```

An author can add a step between any two of them that reads and changes the pose of every bone, or replace one. The engine's own IK and body physics are connected in the same way and have no private entrance, so whatever they can do, a plugin can do too.

<a id="body"></a>
## Body physics

Hair, skirts, capes and pendants swing with the body. Rigid bodies and joints in a model file are used as they are. For other models, the animation file names the chains of bones that swing, with their softness, drag and greatest angle. They touch the body and do not pass through it.

It is computed in fixed steps, so it looks the same at any frame rate. Farther from the camera something cheaper takes over, and beyond that only the action plays.

<a id="mmd"></a>
## MMD models and motions

PMX and VMD files go into a module as they are. Nothing has to be converted, and there is no need to remove bones, merge textures or store vertices for each frame:

| What | Support |
|---|---|
| Skeleton | Every bone, in the order of deformation that the file gives, with IK, bones that follow the rotation of others, and fixed axes |
| Expressions | Morphs of vertices, bones, materials, texture coordinates and groups, on the graphics card and together with actions |
| Physics | The rigid bodies and joints in the file |
| Materials | Toon shading, sphere maps and outlines |
| Motions | Curves of bones and expressions, IK switches, camera |

An MMD model can also be a character in the game. The engine recognizes head, hands and feet by their standard names, so it can hold a weapon, wear a helmet, be hit, and play the actions of the original. In turn, a dance from a VMD file can be used on other human models. Where the guess is wrong, the animation file corrects it.

Many MMD models may not be passed on or changed. The preview program shows what their authors say. Read it before you publish a module.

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
| Model format | GLB first. The common modeling programs export it, its specification is public, and one file holds everything. PMX and VMD are read directly, because GLB would lose following bones, physics and the order of deformation | FBX has no public specification, and OpenBRF Studio imports it. A format of our own would need an exporter for every program |
| Where an animation graph lives | A text file. It can be compared and merged, and an AI can edit it | Only a graphical editor: pleasant to look at, but hard to merge or to change with a script. An editor comes later and works on the same files |
| Following one action with another | Fading out the difference in pose and speed | Cross-fading computes two actions at once, blurs their poses and jumps in speed. Transitions made for each pair grow with the square of the number of actions |
| Source of actions | Skeletal animation | Storing vertices for each frame takes hundreds of megabytes for one character and allows no transitions |
