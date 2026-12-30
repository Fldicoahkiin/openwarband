# Screens

[README](../README.md) · [Roadmap](roadmap.md) · [Plugins in Lua](script.md) · [Surfaces](surfaces.md) · [AI interface](ai.md) · **Screens** · [中文](zh-CN/screens.md)

Menus, dialogs, the inventory, the bar of health and the presentations of module scripts are all drawn from the same parts. By default they look as in the original. Authors can change one spot, or replace a whole screen.

- [ ] What is there: the fonts of the original are read, texts are set, parts exist and change, and all operations of presentations work on them. Everything else is still to be made, and nothing is seen in the picture yet.

Contents:

- [What it consists of](#parts)
- [Three ways to write, one tree](#ways)
- [Screens that the original has built in](#original)
- [Changing somebody else's screen](#changing)
- [Texts](#text)
- [How a picture stays fast](#speed)
- [Editing, and AI](#editing)
- [The border to module scripts](#scripts)
- [The rules of the original](#rules)
- [How it is checked](#checks)
- [Why it is built this way](#decisions)
- [Where each operation goes](#operations)

<a id="parts"></a>
## What it consists of

A screen is a tree of **parts**. There are only four basic ones, and all others are put together from them:

| Part | Draws | Becomes |
|---|---|---|
| `box` | Nothing itself. It holds parts, cuts off what is beyond it, scrolls, and sets them in rows, columns or a grid | Lists, the slots of the inventory |
| `text` | A text | Labels, numbers, the words in a box to type into |
| `picture` | A mesh or texture of the game, a plain colour, or a [surface](surfaces.md) by an author | Backgrounds, buttons, the bar of health |
| `view` | A small scene with a camera and lights of its own: people, items, banners | Portraits, the figure in the inventory, coats of arms |

Pressing, dragging, dropping, typing and choosing are **behaviours** that any part can have. A button is a picture, a text and a press. Sliders, check boxes and lists that open are put together in the same way, in files that authors can replace.

Each property of a part is registered once: its name, type, range and description in both languages. The form of the files, the functions of Lua, the tools for AI, the panels of the editor and the reference are all generated from that list. There are two sizes: `scale` is times the natural size, and `size` is a width and a height.

**Coordinates** are those of the original: the screen is 1000 wide and 750 high, from its lower left corner. A screen of your own can count from the upper left, and says how it fits other shapes of windows: as the original does, with its proportions kept, or held to one side.

**Keyboard and gamepad** move between parts that can be pressed, to the nearest one in that direction, or to the one that the screen names.

<a id="ways"></a>
## Three ways to write, one tree

| Who | Where |
|---|---|
| Modules | The operations of presentations, menus and dialogs. They work as they are |
| Screens of the engine | `screens/*.lua` says what they look like, and `main.lua` what they do. They use the same interface as plugins of authors, and no back door |
| Authors of plugins | The same |

What a screen looks like is a table, as with [effects](effects.md), and a saved change is seen at once. A dialog:

```lua
-- screens/dialog.lua
return {
	{ "view", name = "speaker", at = { 0, 0 }, size = { 1000, 750 } },
	{ "picture", mesh = "conversation_window", at = { 190, 30 } },
	{ "text", name = "said", at = { 215, 240 }, size = { 560, 0 }, align = "top left" },
	{ "box", name = "answers", at = { 215, 40 }, size = { 560, 110 }, scroll = true, flow = "down",
		each = { "button", text = "{text}", press = "answer" } },
}
```

```lua
-- main.lua
local dialog = plugin.screen("screens/dialog")
dialog:set("said", "You come at the right time.")
dialog:set("answers", { { text = "What is it?" }, { text = "Farewell." } })
dialog:on("answer", function(row) … end)
dialog:open()
```

Looks and behaviour are apart: whoever changes the looks does not touch code, and code says what is there and not where it is drawn.

<a id="original"></a>
## Screens that the original has built in

The inventory, the character, the party, the notes, trade, options, saved games, the buttons on the map, and the bars and messages of a battle cannot be changed in the original. Here they are files in a plugin that comes with the engine, written with the interface above. Their data come from operations of module scripts, such as `game.troop_get_inventory_slot`, so the screens of authors get the same.

The bar of health and the messages of a battle:

```lua
-- screens/battle.lua
return {
	{ "picture", mesh = "status_health_bar", at = { 870, 25 }, share = "{health}" },
	{ "box", name = "messages", at = { 20, 120 }, size = { 500, 200 }, flow = "up", keeps = 8,
		each = { "text", text = "{text}", color = "{color}", fades = { 6, 1 } } },
}
```

The inventory needs dragging. Slots, and places on a person, are parts that things are taken from and put into, and the code says what fits:

```lua
-- screens/inventory.lua
return {
	{ "view", name = "person", at = { 340, 90 }, size = { 320, 560 } },
	{ "box", name = "bag", at = { 690, 90 }, size = { 280, 560 }, scroll = true, flow = "grid", columns = 4,
		each = { "box", size = { 66, 66 }, drag = "goods", drop = "goods", tooltip = "{name}",
			{ "view", item = "{item}", size = { 60, 60 } },
			{ "text", text = "{count}", at = { 60, 4 }, align = "right" } } },
	{ "box", name = "worn", at = { 60, 90 }, size = { 240, 560 },
		each = { "box", at = "{at}", size = { 80, 80 }, drag = "goods", drop = "goods",
			{ "view", item = "{item}", size = { 74, 74 } } } },
}
```

```lua
inventory:on("drop", function(from, to)
	if fits(from.item, to.slot) then swap(from, to) end    -- what does not fit goes back by itself
end)
```

**Options** lists the settings of every plugin, made from the parameters that it has registered: a slider for a number, and a box to turn over for a choice. Authors write no screen for them.

A screen says at its beginning which keys are its own while it is open and which stay with the game, whether the game pauses, and whether Escape closes it.

<a id="changing"></a>
## Changing somebody else's screen

A plugin has a file `changes/<screen>.lua` with nothing but the changes. Parts are meant by their names, and those of presentations, which have none, by the order in which they were made:

```lua
-- changes/dialog.lua
return {
	{ "said", scale = 1.2 },
	{ remove = "hint" },
	{ after = "answers", { "button", text = { zh = "稍后再说", en = "Later" }, press = "later" } },
}
```

If several plugins change a screen, they do so one after the other, in the order of the plugins. Where two change the same thing the later one counts, and the log says who changed what of whom. A file `screens/dialog.lua` of the same name replaces the whole screen.

<a id="text"></a>
## Texts

- **Fonts of the original** are used as their files say: `font_data.xml` has the place and the distances of each letter, and `font.dds` is the picture. The Latin one has the letters in its alpha, and a wider band around them in its colour. The Chinese one has 6,763 Chinese letters of 36 points and no band.
- **Vector fonts** come from the module, a plugin or the system, and are sharp at any size. Rims and shadows are worked out from the shape of the letters, as thick as you like. Letters that a font of the original does not have come from there as well.
- **The option "Sharp texts"** draws with a vector font but leaves every letter the room it has in the font of the original, so nothing moves. It is off by default.
- Screens of authors break lines as Unicode has it: Chinese between any two letters, and never before a comma. Presentations break them as the original does.
- A text is written as `{ zh = …, en = … }`, or as a name in the language files of the module.
- **Input methods.** Boxes take Chinese from the input method of the system. What is being spelled is seen in the box, and the list to choose from follows the cursor. This goes for Windows, Linux and macOS.

<a id="speed"></a>
## How a picture stays fast

The screen of Native with the most parts is the panel for whoever runs a multiplayer game: its script makes 91. The table of scores is made in a loop and has some twelve hundred with two hundred people. The design is for 2,000 parts and 20,000 letters.

- **The tree stays, and only what has changed is worked out.** Setting a property to the value that it has does nothing. A new place or colour sets no text again, and a new text only itself.
- **A screen is one buffer of corners.** The order stays, and parts that follow each other with the same picture are drawn at once. All letters are in one picture.
- **A `view` is kept as a texture** once it is drawn, until something in it changes.
- **What is not seen is not worked out**: parts that are scrolled away or switched off set no texts and send nothing to the graphics card.
- **Very long lists** only have parts for the lines that are seen, whose contents are exchanged while it scrolls. The bar, and going to a line, are worked out from the height of lines, and lines of the same height need no measuring one by one.

| Goal at 1080p | Processor | Graphics card |
|---|---:|---:|
| 2,000 parts, 20,000 letters, and nothing has changed | Less than 0.05 ms | Less than 0.3 ms |
| The same, and all texts change with every picture | Less than 2 ms | Less than 0.3 ms |
| A list of twenty thousand lines while it scrolls | Less than 0.2 ms | Less than 0.3 ms |
| Finding words in twenty thousand lines, for each letter typed | Less than 5 ms | |

<a id="editing"></a>
## Editing, and AI

While the game runs, a key turns editing on. A part that you click can be moved, resized, and given other words and colours. What changes are the numbers in the file, in the same way as when [trying numbers](effects.md#numbers): comments and spaces stay.

If the place of a part of a presentation stands in the script as a number, that number is changed in the file of the module, and you get it in the words of the module system to paste into the source. If the script works it out, a line in `changes` is written instead, with the reason.

**The editor itself** is written with these screens as well: kinds on the left, a list in the middle, each property on the right and the code below. That takes four parts that are put together: a table, columns, a line between them that can be dragged, and a box for text of many lines.

AI uses the same commands, and can also read what is on a screen: the name, words and place of each part, and whether it can be pressed. It presses by name and does not have to guess places.

<a id="scripts"></a>
## The border to module scripts

Screens are a package of their own (`crates/screens`) that does not know what a script is and touches no graphics card. The operations are in `crates/script/src/screens.rs` and use this:

```rust
screens.ask(presentation)?;                                    // start_presentation: remembered for now
screens.open(Opened { presentation, flags, background })?;     // by the outer loop, when the script is through
let screen = screens.active().unwrap();
let text = screen.create(Kind::Text(Flags::CENTER), "…")?;     // create_text_overlay
screen.part_mut(text).unwrap().set(Aim::At([500.0, 375.0]));   // overlay_set_position
screen.change(text, Aim::Alpha(0.0), 2000.0);                  // overlay_animate_to_alpha
screens.advance(milliseconds);                                 // some time passes
let drawn = draw(&screens, &shelf, [width, height]);           // flat pieces for the renderer
```

- **Units.** Positions of scripts are parts of the screen's width, and have been divided by what `set_fixed_point_multiplier` says. Screens count in thousandths.
- **Small scenes.** The side of the scripts carries out the 17 operations `cur_tableau_…` and puts a camera, lights, meshes and people into a `view`. Screens only know when it has to be drawn again.
- **Everything has a limit**: 20,000 parts on a screen, 20,000 things in a list, 1 MB in a text and 4 MB in all texts of a screen. A script that wants more is stopped, with the reason.
- Which part was clicked is worked out in the step of the simulation and not while drawing. Recordings keep where the pointer was and the size of the window, so the same part is pressed when they are played.

<a id="rules"></a>
## The rules of the original

What public descriptions do not say was photographed in the running original, with a presentation written for it, and read from the pictures. The Chinese and the Latin font had a round each. Places are right to a twentieth of a unit.

| What | Rule |
|---|---|
| The screen | 1000 × 750 fill the window, each way on its own, and meshes and letters are stretched with it. 1 in a mesh is the width of the screen |
| Size of letters | 20 high at a `scale` of 1, with lines of 18, or 21.6 with `tf_double_space` |
| Where a letter stands | Where the one before it does, plus the `postshift` of that one and its own `preshift`. A space is 4 points wider than its number |
| Where a text begins | 5 to the right of its place, at any size. In the middle or at the right, its width counts those 5 as well. With a rim it is 5 and 5 times the `scale` |
| How high it stands | The last line stands 1 and 5.4 times the `scale` above the place, and more lines grow upwards |
| `tf_vertical_align_center` | Moves it down by 10.8 for each line and 0.5 more, at any size. So only letters of the usual size are in the middle |
| Ends of lines | At spaces alone. A line gets 890, or 10 less than the room that the text has. A word that is too long goes on beyond it |
| Chinese | The translations of the game have a space behind every letter, on which distances and line ends rely |
| What covers what | The highest byte in the flags of a material is its order, and lower ones are drawn first. Within the same order, what was made later lies above. Texts lie above everything |
| Colours | Those of meshes count as light: what is seen is 0.97 of it to the power of 1/2.2. Those of texts are seen as they are. Halves are mixed as numbers of the screen |
| Rims | The band around a letter in the picture of the font, in black |
| Numbers of parts | From 0. Each `create_…` takes one, and nothing else does |
| Changes over time | At an even speed, from the moment when they are asked for |
| `ti_on_presentation_run` | Once for each picture |
| In a container | Places count from its lower left corner, and everything ends at its edges. What is higher than it is seen from the top |
| Opening another screen | The script that says `start_presentation` runs to its end first, and then the first trigger of the new one |

- [ ] Still to be measured: how several screens lie over each other, what controls look like under the pointer and while they are pressed, and how they scroll.

<a id="checks"></a>
## How it is checked

| Check | Limit |
|---|---|
| Each of the 213 presentations of Native, Viking Conquest and Napoleonic Wars is opened, runs and is closed | No operation is unknown, and parts have the count and the numbers that the script expects |
| The measuring presentation, and twenty screens of Native, laid over pictures of the original | Places differ by less than a point, and the same words end the same lines |
| The 217 menus and 2,773 lines of dialog of Native, in English and Chinese | All words are within their windows, and every choice can be pressed |
| A picture in which nothing has changed | No text is set and no corner is written. Times are not measured, but counted |
| Recordings of keys, mouse and gamepad, played at 30 and at 144 pictures a second | The same parts are pressed in the same order |
| Both graphics interfaces | The pictures are the same, and the validation layer has no message |

<a id="decisions"></a>
## Why it is built this way

| Decision | Instead of | Because |
|---|---|---|
| One tree for all screens | Presentations as the original has them, and something else for authors | Every mistake would have to be put right twice, and authors could not change the screens of modules |
| Setting and drawing of our own | An engine for web pages | That has a hundred megabytes, takes milliseconds for a picture and cannot be played again bit by bit |
| | A library that builds its windows anew for each picture | Everything is set again each time, and editing and recordings need the state kept elsewhere. Chinese line ends and rims would have to be added as well |
| Looks as tables, behaviour in Lua | All of it in Lua | Only a table can be changed property by property, by an editor and by other plugins |
| First the same as the original; what it does not have is off by default and comes last | Nicer from the start | Screens of modules are arranged for the looks of the original, and one difference can cover a word |
| Finding the clicked part in the step | While drawing | Recordings and AI have to get the same result |

<a id="operations"></a>
## Where each operation goes

The public module system has 54 operations for screens. The three modules use 46 of them, and Native 42. The numbers count how often they stand in all tables of a module, with its scripts, menus, missions and dialogs.

| Operation | Becomes | Native | Viking Conquest | Napoleonic Wars |
|---|---|---:|---:|---:|
| `overlay_set_position` | `at` | 644 | 1220 | 724 |
| `jump_to_menu` | Another menu | 436 | 1344 | 15 |
| `create_text_overlay` | `text` | 355 | 727 | 366 |
| `overlay_set_size` | `scale` | 339 | 710 | 376 |
| `overlay_set_color` | `color` | 243 | 431 | 318 |
| `start_presentation` | Opens a screen | 220 | 665 | 369 |
| `overlay_set_val` | `value` | 209 | 401 | 227 |
| `presentation_set_duration` | When it closes | 198 | 921 | 253 |
| `overlay_animate_to_alpha` | `alpha`, over some time | 139 | 143 | 146 |
| `create_mesh_overlay` | `picture` | 97 | 174 | 166 |
| `overlay_set_text` | The words of a `text` | 93 | 133 | 92 |
| `set_background_mesh` | What is behind a menu | 73 | 552 | 0 |
| `create_button_overlay` | `text` that can be pressed | 72 | 95 | 94 |
| `overlay_animate_to_color` | `color`, over some time | 72 | 72 | 72 |
| `overlay_set_alpha` | `alpha` | 68 | 150 | 83 |
| `overlay_add_item` | One more thing to choose | 57 | 199 | 89 |
| `create_image_button_overlay` | `picture` that can be pressed, with another one while it is down | 47 | 41 | 15 |
| `is_presentation_active` | Whether a screen is open | 45 | 817 | 356 |
| `overlay_set_display` | `shown` | 41 | 62 | 161 |
| `create_check_box_overlay` | Check box | 22 | 40 | 29 |
| `create_image_button_overlay_with_tableau_material` | `view` that can be pressed | 21 | 1 | 2 |
| `set_game_menu_tableau_mesh` | `view` in a menu | 21 | 21 | 0 |
| `overlay_set_area_size` | `size`, and what is beyond it scrolls | 18 | 76 | 21 |
| `create_mesh_overlay_with_tableau_material` | `view` | 17 | 41 | 8 |
| `create_number_box_overlay` | Box for a number, with arrows | 17 | 28 | 43 |
| `set_container_overlay` | What follows goes into this `box` | 16 | 24 | 19 |
| `create_slider_overlay` | Slider | 12 | 18 | 23 |
| `create_mesh_overlay_with_item_id` | `view` of an item | 11 | 12 | 0 |
| `overlay_set_tooltip` | `tooltip` | 11 | 0 | 0 |
| `create_combo_button_overlay` | List that opens | 10 | 39 | 29 |
| `create_combo_label_overlay` | Box that is turned over with arrows | 8 | 7 | 5 |
| `overlay_set_hilight_color` | `color` while the pointer is over it | 5 | 5 | 20 |
| `create_simple_text_box_overlay` | Box to type into; its look has to be measured | 4 | 8 | 5 |
| `create_listbox_overlay` | List | 4 | 4 | 4 |
| `show_object_details_overlay` | Whether names of things in a scene are shown | 4 | 4 | 0 |
| `create_game_button_overlay` | Button in the style of the menus | 3 | 119 | 14 |
| `create_in_game_button_overlay` | Button in the style of battles | 3 | 2 | 2 |
| `overlay_set_boundaries` | Least and most `value` | 2 | 0 | 0 |
| `overlay_animate_to_position` | `at`, over some time | 2 | 1 | 1 |
| `mouse_get_position` | Where the pointer is | 1 | 64 | 7 |
| `overlay_set_mesh_rotation` | `turn`, for meshes alone | 1 | 12 | 3 |
| `overlay_get_position` | Reads `at` | 1 | 2 | 0 |
| `start_background_presentation` | Opens a screen behind a menu | 0 | 0 | 0 |
| `create_progress_overlay` | Bar that fills | 0 | 2 | 0 |
| `create_text_box_overlay` | Box to type into | 0 | 0 | 0 |
| `overlay_set_hilight_alpha` | `alpha` while the pointer is over it | 0 | 0 | 0 |
| `overlay_animate_to_highlight_color` | `color` under the pointer, over some time | 0 | 0 | 0 |
| `overlay_animate_to_highlight_alpha` | `alpha` under the pointer, over some time | 0 | 0 | 0 |
| `overlay_animate_to_size` | `scale`, over some time | 0 | 0 | 0 |
| `overlay_obtain_focus` | Where typing goes | 0 | 1 | 2 |
| `overlay_set_container_overlay` | Moves it to another `box` | 0 | 0 | 2 |
| `overlay_set_additional_render_height` | What is drawn first | 0 | 5 | 0 |
| `overlay_set_material` | The material of a `picture` | 0 | 0 | 0 |
| `set_tooltip_text` | Words next to the pointer | 0 | 0 | 0 |

The 17 operations `cur_tableau_…`, which put things into small scenes, stand in Native 271 times, among them `cur_tableau_add_mesh` 54 times and `cur_tableau_add_troop` 14 times.

### Those that WSE2 adds

Names and numbers are from the module system that comes with WSE2.

| Operation | Becomes |
|---|---|
| `overlay_get_val` | Reads `value` |
| `overlay_enable` | `enabled`: grey, and cannot be pressed |
| `overlay_button_set_type` | A button that stays down, and whether pressing it again brings it up |
| `overlay_get_scroll_pos`, `overlay_set_scroll_pos` | How far a `box` is scrolled, down or across |
| `overlay_item_set_text` | Other words for one of the things to choose |
| `str_store_overlay_text` | Reads the words of a `text` |
| `presentation_activate` | Which of several screens the next operations are about |
| `presentation_set_duration` with a second parameter | Closes the screen that it names |
| `start_conversation_presentation` | A screen over the window of a dialog |
| `menu_create_new`, `menu_add_item`, `menu_clear_items`, `menu_clear_generated` | Menus that are made while the game runs |
| `conversation_screen_auto_update_choice` | A dialog with a single choice goes on by itself |
| `set_show_use_tooltip` | The words at something that can be used |
| `show_hud` | Whether the screen of a battle is shown |
| `make_screenshot` | Saves a picture |
| The flags `tf_scrollable_horizontal` and `tf_scrollable_horizontal_style_2` | A `box` that scrolls across |
| The script `wse_window_opened` | Asks the module whether a presentation of its own replaces the inventory, the character or the party |
