# Models, animation and effects

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · **Models, animation and effects** · [AI interface](ai.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/content.md)

What OpenWarband cares about most is that models, animation and effects are easy to make and easy to control in the game. This page describes what an author sees.

- [Put a file in and use it](#files)
- [Formats](#formats)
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

- GLB is the first choice for models. Mesh, skeleton, skin, actions, morphs and textures come from one file. Other common formats work directly too, see [the table](#formats).
- A skeleton can have up to 65,536 bones and does not have to match the human one.
- There is no conversion step. The engine makes its own cache the first time it reads a file.
- When a file changes, the running game switches to the new one at once. That goes for models, textures, animation, effects, shaders and scripts alike.
- When a file is broken, the last good version stays, and the message says which file, where, and what to do.

<a id="formats"></a>
## Formats

| Kind | Used directly |
|---|---|
| Models and actions | GLB, glTF, FBX, PMX, SMD, and BRF of the original |
| Actions alone | VMD, BVH, and FBX and GLB without a mesh |
| Objects without a skeleton | OBJ |
| Textures | DDS, PNG, JPEG, TGA, BMP, WebP, KTX2 |
| Skies | HDR, EXR, and the skyboxes of the original |
| Sounds | WAV, OGG, MP3, FLAC |

Compression and older ways of writing GLB are read as well: Draco, meshopt, integer coordinates, WebP textures, and the old specular-glossiness materials. Models downloaded from the web often have them.

Project files of modeling programs such as Blender, 3ds Max and Maya have to be exported as GLB or FBX first.

**Every format is a reader.** All of them turn a file into the same form, and animation, physics and rendering do not care where it came from. A plugin can add a reader through the same entrance. [Reading models and motions](model.md) describes how.

How they are checked: each format with real files, against values from an independent program. The same model in several formats has to come out with the same skeleton, actions and looks. Whatever cannot be read is listed item by item and never dropped in silence.

<a id="animation"></a>
## Animation

One text file describes how a character moves. [Movement](motion.md) lists what it can say, and a [tutorial](motion-tutorial.md) begins with a model:

| Part | Does |
|---|---|
| States | Play an action, or mix several by speed and direction |
| Transitions | From where to where, when they are allowed, how long they take |
| Layers | Parts of the body, such as the arms, play apart from the rest |
| Additions | [Small movements](motion.md#adds) on top of others: breath, a recoil, a jolt after a blow |
| [ ] Events | Sent at a moment of an action: a step, the start and end of damage, an effect, a sound |
| Movement | Driven by the action, or by code with the action keeping up |
| Feet | Stay on the ground where they come down |
| [ ] Other corrections | Hands on the weapon, the head toward a target |
| Physics | A blow makes a body stagger, slide or fly, and a fallen body gets up again |

**Any action can follow any other smoothly.** A new action starts at once, and what is left of the old one, the difference in pose and in speed, fades within a short time. Neither jumps, and nobody has to make a transition for every pair of actions. A special one can still be added where it is wanted.

**Code states intentions, never frames.** It sends "attack left" or "jump", or changes a parameter such as speed, and the graph decides how to get there. Code can always ask which state a character is in, how far along it is, and whether the next move can follow. Input that comes early is kept for a moment and is not lost.

- [ ] Every direction of attack of every character and weapon can be given another action, and be reset at any time

<a id="skeleton"></a>
## Changing a skeleton while it runs

The skeleton in a model file is only how a character starts. Each one can be changed on its own while the game runs. A change counts from the next step, the model is not read again, and other characters with the same model stay as they are.

| What can change | For example |
|---|---|
| What moves the whole body | The movement or physics, from one step to the next |
| [ ] What moves a bone | The action, physics, code, or a mix of them. A wounded arm hangs down while the rest goes on |
| [ ] Shown or hidden | The skin of a hidden bone is not drawn and can no longer be hit |
| [ ] Parents | Bones can be added, removed and moved to another parent: a tentacle grows, a weapon goes from the hand to the back |
| [ ] Constraints | Added, removed, and changed in strength and range at any time: fixed, hinge, ball joint with limits, spring, IK, look at, follow |

A constraint can connect two characters, or a character and an object. Holding an enemy, riding on somebody and being tied to a rope are all the same thing. It can also break under too much force and send an event.

- [ ] **Severed limbs** are made of these. The cut goes through a bone, the body hides that part, and the part becomes an object of its own with the pose and speed it had. A material closes the cut. The other actions go on, and the animation graph knows what is missing and can use other actions.

### A step of your own anywhere

A character is computed in a fixed order:

```text
input → intention → animation graph → layers → constraints and corrections → body physics → skinning → drawing
```

- [ ] An author can add a step between any two of them that reads and changes the pose of every bone, or replace one. The engine's own IK and body physics are connected in the same way and have no private entrance, so whatever they can do, a plugin can do too.

<a id="body"></a>
## Body physics

- [ ] Hair, skirts, capes and pendants swing with the body. Rigid bodies and joints in a model file are used as they are. For other models, the animation file names the chains of bones that swing, with their softness, drag and greatest angle. They touch the body and do not pass through it.

It is computed in fixed steps, so it looks the same at any frame rate. Farther from the camera something cheaper takes over, and beyond that only the action plays.

<a id="mmd"></a>
## MMD models and motions

PMX and VMD files go into a module as they are. Nothing has to be converted, and there is no need to remove bones, merge textures or store vertices for each frame:

| What | Support |
|---|---|
| Skeleton | Every bone, in the order of deformation that the file gives, with IK, bones that follow the rotation of others, and fixed axes |
| [ ] Expressions | Morphs of vertices, bones, materials, texture coordinates and groups, on the graphics card and together with actions |
| [ ] Physics | The rigid bodies and joints in the file |
| [ ] Materials | Toon shading, sphere maps and outlines |
| Motions | Curves of bones and expressions, IK switches, camera |

- [ ] An MMD model can also be a character in the game. The engine recognizes head, hands and feet by their standard names, so it can hold a weapon, wear a helmet, be hit, and play the actions of the original. In turn, a dance from a VMD file can be used on other human models. Where the guess is wrong, the animation file corrects it.

Many MMD models may not be passed on or changed. The preview program shows what their authors say. Read it before you publish a module.

<a id="effects"></a>
## Effects

An effect is a text file too, with several things on one timeline:

- Particles with weight and drag that collide with the ground and walls. The same seed gives the same result, see [Effects](effects.md)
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
| [Surface function](surfaces.md) | A few lines of WGSL that return color, normal, glow and movement of vertices | Flowing dark matter, dissolving, wind |
| A pass of your own | Whole shaders and the images they need | Full-screen effects, special rendering |

Everything the engine has can be used: depth, normals, motion, lights, shadows, time, and parameters of each object. One source runs on Vulkan and Direct3D 11. It is checked when it is loaded, and an error names the line. What Direct3D 11 cannot do needs a stated alternative.

<a id="tuning"></a>
## Tuning while playing

Settings of plugins and every number in the files of [effects](effects.md#numbers) and [surfaces](surfaces.md) are listed in one place, with name, range, the value in the file and what they are for. Nobody has to declare them twice: the file that uses a number is the list.

- An AI reads and changes them over [MCP](ai.md) and gets pictures back to check.
- What is tried works as if it stood in the file, and a recording knows about it.
- Good values go back into the file they came from. Only the numbers that changed are written, and comments stay where they are.
- [ ] A panel in the game has sliders for them, and the result shows at once.
- The [parameters](parameters.md) of the engine are listed too, with where their first value comes from and who has changed them. The order is fixed: engine, module, plugins, player.
- [ ] Numbers of movements are listed too.

A preview program works without the game. It opens a model, an action or an effect, loops it, steps through it, or writes a series of pictures.

<a id="decisions"></a>
## Why it is like this

| Question | Choice | Not chosen |
|---|---|---|
| Model format | GLB first. The common modeling programs export it, its specification is public, and one file holds everything. PMX and VMD are read directly, because GLB would lose following bones, physics and the order of deformation. A proven open source library reads FBX, because most ready-made actions come in it | Taking GLB only and converting the rest adds a step to every change and loses things. A format of our own would need an exporter for every program |
| Where an animation graph lives | A text file. It can be compared and merged, and an AI can edit it | Only a graphical editor: pleasant to look at, but hard to merge or to change with a script. An editor comes later and works on the same files |
| Following one action with another | Fading out the difference in pose and speed | Cross-fading computes two actions at once, blurs their poses and jumps in speed. Transitions made for each pair grow with the square of the number of actions |
| Source of actions | Skeletal animation | Storing vertices for each frame takes hundreds of megabytes for one character and allows no transitions |
