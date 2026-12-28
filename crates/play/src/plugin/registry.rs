//! The one list of what the engine offers to plugins.
//!
//! The functions that Lua sees, the checks of what is passed to them and the reference in
//! `docs/script-api.md` are all made from it.

use wse3_words::{Words, say};

/// The same sentence in both languages of the documentation.
#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub en: &'static str,
    pub zh: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    /// A number above 0.
    Size,
    Flag,
    Text,
    /// A list of numbers, or an array of `ffi`. The count is a multiple of this.
    Numbers(usize),
    Function,
    Table,
    /// A table, or a file of the plugin.
    Model,
    /// A file of the plugin, or a list of them.
    Files,
    Anything,
    /// The name of a material of the scene.
    Material,
    /// A table with a direction and a distance.
    Out,
    /// Any further values.
    More,
    /// An object with functions of its own.
    Object(&'static str),
    /// A list of x, y and z. This and what follows is only for tools of agents.
    Place,
    /// A list of texts.
    Texts,
    /// One of these words.
    OneOf(&'static [&'static str]),
    /// A list of some of these words.
    SomeOf(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    pub optional: bool,
    pub text: Text,
}

#[derive(Clone, Copy, Debug)]
pub enum Gives {
    Nothing,
    One(Kind, Text),
    /// A table with these fields, or nil.
    Fields(&'static [Field], Text),
}

#[derive(Clone, Copy, Debug)]
pub struct Function {
    /// As it is written in a plugin. A colon marks a function of an object.
    pub path: &'static str,
    pub takes: &'static [Field],
    pub gives: Gives,
    pub text: Text,
    /// Whether it changes the game, or only looks at it.
    pub changes: bool,
}

/// A table that the engine hands to a function of the plugin.
#[derive(Clone, Copy, Debug)]
pub struct Handed {
    pub name: &'static str,
    pub fields: &'static [Field],
    pub text: Text,
}

const fn text(en: &'static str, zh: &'static str) -> Text {
    Text { en, zh }
}

const fn field(name: &'static str, kind: Kind, en: &'static str, zh: &'static str) -> Field {
    Field { name, kind, optional: false, text: text(en, zh) }
}

const fn maybe(name: &'static str, kind: Kind, en: &'static str, zh: &'static str) -> Field {
    Field { name, kind, optional: true, text: text(en, zh) }
}

const PLACE: [Field; 3] = [
    field("x", Kind::Number, "Metres, in the world.", "米，世界坐标。"),
    field("y", Kind::Number, "", ""),
    field("z", Kind::Number, "", ""),
];

const NORMAL: [Field; 3] = [
    field(
        "nx",
        Kind::Number,
        "The direction the surface faces, one metre long.",
        "表面的朝向，长度为 1。",
    ),
    field("ny", Kind::Number, "", ""),
    field("nz", Kind::Number, "", ""),
];

const MATERIAL: Field = field(
    "material",
    Kind::Material,
    "The name that the shape was given.",
    "加这个形状时给的名称。",
);

const WAY: [Field; 3] = [
    field("dx", Kind::Number, "Which way.", "方向。"),
    field("dy", Kind::Number, "", ""),
    field("dz", Kind::Number, "", ""),
];

const REACH: Field = field("reach", Kind::Size, "How far, in metres.", "最远多少米。");

const TOUCHED: [Field; 3] = [
    field("x", Kind::Number, "Where the surface is touched.", "表面上碰到的位置。"),
    field("y", Kind::Number, "", ""),
    field("z", Kind::Number, "", ""),
];

const VIEW: [Field; 6] = [
    PLACE[0],
    PLACE[1],
    PLACE[2],
    field(
        "yaw",
        Kind::Number,
        "Radians. 0 looks towards +Y, and it grows to the left.",
        "弧度。0 朝 +Y，向左转为正。",
    ),
    field(
        "pitch",
        Kind::Number,
        "Radians. 0 is level, and it grows upwards.",
        "弧度。0 是水平，向上为正。",
    ),
    field(
        "fov",
        Kind::Number,
        "Radians from the lower to the upper edge of the picture.",
        "从画面下沿到上沿的角度，弧度。",
    ),
];

const CALLED: &[Field] = &[field("f", Kind::Function, "", "")];

pub const FUNCTIONS: &[Function] = &[
    Function {
        path: "plugin.on_step",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f(step)` 60 times a second, whatever the number of pictures. Everything that decides what happens belongs here: the same events give the same result.",
            "每秒调用 60 次 `f(step)`，和画面有多少帧无关。决定发生什么的代码都写在这里：同样的事件得到同样的结果。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.on_frame",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f(frame)` before each picture. For what is only looked at: the camera, trails, sparks.",
            "每次出图前调用 `f(frame)`。只影响观看的东西写在这里：镜头、拖尾、火花。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.on_mission_start",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f()` before the first step of a scene.",
            "每个场景的第一步之前调用 `f()`。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.on_mission_frame",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f()` before each picture. The name that both engines know.",
            "每次出图前调用 `f()`。两个引擎共用的写法。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.scene.ground",
        takes: &[
            PLACE[0],
            PLACE[1],
            PLACE[2],
            field("reach", Kind::Size, "How far down to look, in metres.", "往下最多找多少米。"),
        ],
        gives: Gives::Fields(
            &[
                field("z", Kind::Number, "Its height.", "它的高度。"),
                NORMAL[0],
                NORMAL[1],
                NORMAL[2],
                MATERIAL,
                maybe(
                    "soil",
                    Kind::Material,
                    "The kind of ground that is painted there, such as `turf`, also under a plant or a prop. nil where there is no such ground, as in rooms.",
                    "那里刷的地面种类，例如 `turf`。上面有植物或物件时也给出。没有这种地面的地方是 nil，例如室内。",
                ),
                maybe(
                    "surface",
                    Kind::Material,
                    "The material that is seen there. On a prop that of its mesh, and on the ground the same as `soil`. nil where nothing is seen, as on a shape that a plugin has added.",
                    "看到的材质。物件上是网格的材质，地面上和 `soil` 一样。那里没有画出来的表面时是 nil，例如插件加的形状。",
                ),
                maybe(
                    "r",
                    Kind::Number,
                    "What colour the surface has, on the average of a metre or so. Linear from 0 to 1, as drawings and effects take it, and without any light: at night it is the same.",
                    "表面的颜色，取周围一米左右的平均。线性的，0 到 1，可以直接用在绘图和特效里。不含光照，夜里也一样。",
                ),
                maybe("g", Kind::Number, "", ""),
                maybe("b", Kind::Number, "", ""),
            ],
            text(
                "The highest surface at or below the place, or nil.",
                "这个位置和它下面最高的表面；没有时是 nil。",
            ),
        ),
        text: text("Asks for the ground below a place.", "问一个位置下面的地面。"),
        changes: false,
    },
    Function {
        path: "plugin.scene.sweep",
        takes: &[
            field(
                "x",
                Kind::Number,
                "The lowest point of the capsule, in metres.",
                "胶囊的最低点，米。",
            ),
            PLACE[1],
            PLACE[2],
            field("radius", Kind::Size, "", ""),
            field(
                "height",
                Kind::Size,
                "Of the whole capsule. It stands upright.",
                "整个胶囊的高度。胶囊总是竖直的。",
            ),
            field("dx", Kind::Number, "The way it wants to go, in metres.", "想移动的距离，米。"),
            WAY[1],
            WAY[2],
        ],
        gives: Gives::Fields(
            &[
                field(
                    "share",
                    Kind::Number,
                    "From 0 to 1, how much of the way it can go until it touches something.",
                    "0 到 1，碰到东西以前能走的比例。",
                ),
                TOUCHED[0],
                TOUCHED[1],
                TOUCHED[2],
                field(
                    "nx",
                    Kind::Number,
                    "From the place that is touched towards the capsule, one metre long.",
                    "从碰到的位置指向胶囊，长度为 1。",
                ),
                NORMAL[1],
                NORMAL[2],
                MATERIAL,
                maybe(
                    "inside",
                    Kind::Out,
                    "Only when the capsule is inside something from the start, and then `share` is 0. The way out: its direction `nx`, `ny`, `nz` and its length `depth`.",
                    "只在一开始就陷在东西里面时才有，这时 `share` 是 0。写着推出去的方向 `nx`、`ny`、`nz` 和距离 `depth`。",
                ),
            ],
            text("nil when the whole way is free.", "整段都走得通时是 nil。"),
        ),
        text: text(
            "Asks how far a capsule can go in a straight line. Nothing is too fast for it. For one that touches a surface from the start, going along it or away from it is free.",
            "问一个胶囊沿直线能走多远。多快都不会漏掉中间的东西。一开始就贴着表面时，沿表面走和离开表面都不算碰到。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.scene.walk",
        takes: &[
            field("x", Kind::Number, "Where the feet are, in metres.", "脚的位置，米。"),
            PLACE[1],
            PLACE[2],
            field("radius", Kind::Size, "", ""),
            field("height", Kind::Size, "From the feet to the top.", "从脚到头顶。"),
            field(
                "dx",
                Kind::Number,
                "The way it wants to go in this step, in metres.",
                "这一步想走的距离，米。",
            ),
            WAY[1],
            field(
                "dz",
                Kind::Number,
                "Above 0 it jumps. Otherwise it is how far it falls if there is no ground under it.",
                "大于 0 是起跳；否则是脚下没有地面时往下落多少。",
            ),
        ],
        gives: Gives::Fields(
            &[
                field("x", Kind::Number, "Where the feet are now.", "脚现在的位置。"),
                PLACE[1],
                PLACE[2],
                maybe(
                    "ground",
                    Kind::Material,
                    "What it stands on. nil in the air.",
                    "站在什么上面。在空中时是 nil。",
                ),
                maybe(
                    "wall",
                    Kind::Material,
                    "What kept it from going all the way, with the direction away from it in `nx`, `ny` and `nz`.",
                    "没走完时，是什么挡住的。`nx`、`ny`、`nz` 是离开它的方向。",
                ),
                maybe("nx", Kind::Number, "", ""),
                maybe("ny", Kind::Number, "", ""),
                maybe("nz", Kind::Number, "", ""),
            ],
            text("", ""),
        ),
        text: text(
            "Moves something that walks. It slides along walls, goes up and down steps of up to 60 cm and slopes of up to 62 degrees like the people of the original, stays on the ground in between, and goes nowhere where its head has no room.",
            "移动一个会走路的东西。它沿着墙滑，上下 60 厘米以内的台阶和 62 度以内的斜坡，和原版的人一样，途中一直贴着地面，头顶不够高的地方过不去。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.scene.ray",
        takes: &[PLACE[0], PLACE[1], PLACE[2], WAY[0], WAY[1], WAY[2], REACH],
        gives: Gives::Fields(
            &[
                field("distance", Kind::Number, "In metres.", "米。"),
                TOUCHED[0],
                TOUCHED[1],
                TOUCHED[2],
                NORMAL[0],
                NORMAL[1],
                NORMAL[2],
                MATERIAL,
            ],
            text("nil when nothing is hit.", "什么都没碰到时是 nil。"),
        ),
        text: text(
            "Asks what a straight line meets first. The length of the direction does not matter.",
            "问一条直线先碰到什么。方向的长短没有关系。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.scene.entry",
        takes: &[field("number", Kind::Number, "Counted from 0.", "从 0 数起。")],
        gives: Gives::Fields(
            &[
                PLACE[0],
                PLACE[1],
                PLACE[2],
                field(
                    "yaw",
                    Kind::Number,
                    "Where people face there, as in `plugin.view()`.",
                    "站在那里时的朝向，和 `plugin.view()` 里的一样。",
                ),
            ],
            text(
                "nil if the scene has no such point, or if there is no scene of the game.",
                "场景里没有这个点，或者没有载入游戏的场景时是 nil。",
            ),
        ),
        text: text(
            "Tells where the scene says that people start.",
            "取得场景里的入口点，人从那里开始。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.scene.add_shape",
        takes: &[
            field(
                "corners",
                Kind::Numbers(9),
                "Three numbers for a corner, three corners for a triangle.",
                "每个角三个数，三个角一个三角形。",
            ),
            maybe(
                "material",
                Kind::Text,
                "Any name. \"stone\" if left out.",
                "任意名称，不写时是 \"stone\"。",
            ),
        ],
        gives: Gives::One(Kind::Object("shape"), text("", "")),
        text: text(
            "Puts triangles in the way. Both of their sides count. They are not drawn.",
            "加上挡路的三角形，两面都算。它们不会画出来。",
        ),
        changes: true,
    },
    Function {
        path: "shape:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Takes it out of the scene.", "从场景里拿掉。"),
        changes: true,
    },
    Function {
        path: "plugin.body",
        takes: &[field(
            "model",
            Kind::Model,
            "The path of a model in the folder of the plugin, or a table, see [Figures](script.md#model).",
            "插件文件夹里的一个模型文件，或一张表，见[角色](script.md#model)。",
        )],
        gives: Gives::One(
            Kind::Object("body"),
            text(
                "`body.bones` leads from the names of the bones to their numbers, which start at 1, and `body.names` back. `body.rest` lists where each bone starts at rest, as `{ x, y, z }`. The body shows from its first pose on.",
                "`body.bones` 从骨头的名称查到编号，从 1 开始；`body.names` 从编号查到名称。`body.rest` 是每根骨头静止时的起点 `{ x, y, z }`。第一次给出姿势以后才显示。",
            ),
        ),
        text: text("Makes a figure whose bones the plugin moves.", "做一个由插件给出骨头的角色。"),
        changes: true,
    },
    Function {
        path: "body:pose",
        takes: &[
            field(
                "values",
                Kind::Numbers(10),
                "Ten numbers for each bone, in the order of `body.bones`: place x y z, turn x y z w, size x y z. All in the world, and none is handed down to other bones. A bone at its place of `body.rest` with 0 0 0 1 and 1 1 1 is at rest: the model stands at the origin and faces +Y.",
                "按 `body.bones` 的顺序，每根骨头 10 个数：位置 x y z，朝向 x y z w，大小 x y z。都是世界坐标，不传给下级。位置取 `body.rest`、朝向取 0 0 0 1、大小取 1 1 1 就是静止的样子：模型站在原点，面向 +Y。",
            ),
            maybe(
                "cut",
                Kind::Flag,
                "true when the figure did not move there but appears there.",
                "角色不是移动过去，而是直接出现在那里时写 true。",
            ),
        ],
        gives: Gives::Nothing,
        text: text(
            "Says where all bones are at the end of this step. Pictures between two steps show them [in between](script.md#between), unless `cut` is true.",
            "给出这一步结束时全部骨头的样子。两步之间的画面由引擎[补出](script.md#between)，`cut` 为 true 时不补。",
        ),
        changes: true,
    },
    Function {
        path: "body:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Takes the figure away.", "拿掉这个角色。"),
        changes: true,
    },
    Function {
        path: "plugin.shapes",
        takes: &[],
        gives: Gives::One(Kind::Object("shapes"), text("", "")),
        text: text(
            "A place for triangles that are written anew all the time.",
            "用来放每次新写的三角形。",
        ),
        changes: true,
    },
    Function {
        path: "shapes:triangles",
        takes: &[
            field(
                "vertices",
                Kind::Numbers(21),
                "Seven numbers for a corner, three corners for a triangle: x y z in the world, r g b as in a paint program and alpha, from 0 to 1.",
                "每个角 7 个数，三个角一个三角形：世界坐标 x y z，颜色 r g b（和画图软件里一样）和不透明度，从 0 到 1。",
            ),
            maybe(
                "options",
                Kind::Table,
                "`blend` is `\"mix\"` for covering, `\"add\"` for light, `\"mark\"` for what lies on the ground. `\"mix\"` if left out. `soft` goes with the first two: metres over which they fade in front of a surface, 0.1 if left out. `reach` goes with `\"mark\"`: metres to either side of a triangle within which surfaces are painted, 1 if left out.",
                "`blend` 是 `\"mix\"`（盖住）、`\"add\"`（加亮）或 `\"mark\"`（贴在地上），不写时是 `\"mix\"`。前两种可以给 `soft`：离表面多少米开始变淡，不写时是 0.1。`\"mark\"` 可以给 `reach`：三角形两侧多少米以内的表面会被画上，不写时是 1。",
            ),
        ],
        gives: Gives::Nothing,
        text: text(
            "Adds triangles to the next picture, drawn in this order. They are gone after it, so `on_frame` is the place to write them.",
            "给下一张画面加上三角形，按给出的顺序画。画完就没有了，所以要在 `on_frame` 里写。",
        ),
        changes: true,
    },
    Function {
        path: "shapes:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Removes the triangles and the place for them.", "连同放三角形的地方一起拿掉。"),
        changes: true,
    },
    Function {
        path: "plugin.view",
        takes: &[],
        gives: Gives::Fields(
            &VIEW,
            text(
                "In `on_step`, it is the view that the step before gave, or else the last one that was given.",
                "在 `on_step` 里，是上一步给出的镜头；上一步没有给时，是最后一次给出的。",
            ),
        ),
        text: text("Tells where the camera is.", "取得镜头现在的位置和方向。"),
        changes: false,
    },
    Function {
        path: "plugin.set_view",
        takes: &[maybe(
            "view",
            Kind::Table,
            "A table like that of `plugin.view()`. What is left out of it stays as it is. nil gives the camera back to the engine, which then follows the first body.",
            "和 `plugin.view()` 返回的一样的表，没写的几项不变。nil 把镜头还给引擎，引擎会跟着第一个角色。",
        )],
        gives: Gives::Nothing,
        text: text(
            "Points the camera, until the next call. A view that is given in `on_frame` is for that picture as it is. Views that are given in `on_step` are joined like bones for the pictures between two steps.",
            "摆放镜头，直到下一次调用。`on_frame` 里给的原样用于这一帧；`on_step` 里给的，两步之间的画面像骨头一样由引擎补出。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.scene.add_model",
        takes: &[
            field(
                "path",
                Kind::Text,
                "A model in the folder of the plugin.",
                "插件文件夹里的模型文件。",
            ),
            PLACE[0],
            PLACE[1],
            PLACE[2],
            field("yaw", Kind::Number, "Turn to the left, in radians.", "向左转多少，弧度。"),
        ],
        gives: Gives::One(Kind::Object("model"), text("", "")),
        text: text(
            "Puts up a model that stands still. It is only drawn and stops nothing, for which there is `scene.add_shape`.",
            "放一个不动的模型。只管画，不挡路；要挡路另外用 `scene.add_shape`。",
        ),
        changes: true,
    },
    Function {
        path: "model:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Takes the model away.", "拿掉这个模型。"),
        changes: true,
    },
    Function {
        path: "plugin.sound",
        takes: &[field(
            "files",
            Kind::Files,
            "WAV, OGG Vorbis, MP3 or FLAC files in the plugin's folder, 64 at most. Of several, one is picked each time.",
            "插件文件夹里的 WAV、OGG Vorbis、MP3 或 FLAC 文件，最多 64 个。给几个时，每次随机挑一个。",
        )],
        gives: Gives::One(Kind::Object("sound"), text("", "")),
        text: text(
            "Reads sounds, so that they start without a delay. A file that is saved again is heard from the next `sound:play` on.",
            "读入声音，这样播放时不用等。文件重新保存以后，下一次 `sound:play` 就用新的。",
        ),
        changes: true,
    },
    Function {
        path: "sound:play",
        takes: &[maybe(
            "options",
            Kind::Table,
            "`at = { x, y, z }` for a place, or `body` with `bone`, a name or a number, for a bone that carries the sound along. With neither, it comes from everywhere. `volume` is 1 as in the file, and at most 10. `pitch` is 1 as in the file and 2 an octave higher and twice as fast; `{ 0.94, 1.06 }` picks a number in between. `loop = true` starts again at the end until it is stopped. Up to `near` metres it has its full volume, 2 if left out, and twice as far away half of it. From `far` metres on it cannot be heard, 80 if left out. The same `seed` picks the same file and pitch.",
            "`at = { x, y, z }` 是一个位置；`body` 加 `bone`（名称或编号）让声音跟着一根骨头走。都不写时，声音来自四面八方。`volume` 是 1 时和文件里一样响，最大 10。`pitch` 是 1 时和文件里一样，2 高八度、快一倍；`{ 0.94, 1.06 }` 在两者之间挑一个。`loop = true` 放完再从头放，直到停下。`near` 米以内是全部音量，不写时是 2；远一倍就小一半。`far` 米以外听不到，不写时是 80。`seed` 相同，挑到的文件和音高就相同。",
        )],
        gives: Gives::One(Kind::Object("voice"), text("", "")),
        text: text(
            "Plays it once, or in a loop. It is heard with the picture that shows this step or frame.",
            "放一遍，或循环播放。它和显示这一步、这一帧的画面同时响起。",
        ),
        changes: true,
    },
    Function {
        path: "sound:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Forgets the files. What plays goes on.", "不再需要这些文件。正在放的会放完。"),
        changes: true,
    },
    Function {
        path: "voice:set",
        takes: &[field(
            "options",
            Kind::Table,
            "`volume` and `pitch`, as in `sound:play`. What is left out stays as it is.",
            "`volume` 和 `pitch`，和 `sound:play` 里一样。没写的不变。",
        )],
        gives: Gives::Nothing,
        text: text(
            "Changes a sound while it plays, evenly and without a click. Does nothing once it has ended, as do the next two.",
            "改变正在放的声音，变化是平滑的，没有杂音。声音已经放完时什么都不做，下面两个也一样。",
        ),
        changes: true,
    },
    Function {
        path: "voice:move",
        takes: &PLACE,
        gives: Gives::Nothing,
        text: text("Moves it to a place. It then leaves its bone.", "移到一个位置，不再跟着骨头。"),
        changes: true,
    },
    Function {
        path: "voice:stop",
        takes: &[maybe(
            "seconds",
            Kind::Number,
            "How long it takes to fade out, 0.05 if left out.",
            "用多久淡出，不写时是 0.05。",
        )],
        gives: Gives::Nothing,
        text: text("Stops it.", "停下。"),
        changes: true,
    },
    Function {
        path: "plugin.effect",
        takes: &[
            field(
                "path",
                Kind::Text,
                "A file of an effect in the folder of the plugin, such as `effects/landing`. `.lua` may be left out.",
                "插件文件夹里的特效文件，例如 `effects/landing`，`.lua` 可以不写。",
            ),
            maybe(
                "options",
                Kind::Table,
                "`at = { x, y, z }` is the place. Every value that the file takes can be given by its name, such as `drop = 40`; a value beyond its limits counts as the nearest that is allowed. `up` is where the ground faces, straight up if left out, and `way` where particles go that are thrown ahead. The same `seed` gives the same effect.",
                "`at = { x, y, z }` 是位置。文件里登记的每个数值都可以按名称给出，例如 `drop = 40`，超出范围时按最近的允许值算。`up` 是地面朝哪边，不写时朝正上方；`way` 是向前抛的粒子往哪边去。`seed` 相同，特效就相同。",
            ),
        ],
        gives: Gives::One(
            Kind::Object("effect"),
            text("Nothing without `options`.", "没有 `options` 时什么都不返回。"),
        ),
        text: text(
            "Starts an effect: marks, particles, sounds and a shaking camera, as its file says. Without `options` it only gets the file ready, so that the first time takes no longer than the others. A file that is saved again counts from the next call on.",
            "放一个特效：痕迹、粒子、声音和镜头震动，都写在它的文件里。不给 `options` 时只把文件准备好，第一次放就不会更慢。文件重新保存以后，下一次调用就用新的。",
        ),
        changes: true,
    },
    Function {
        path: "effect:set",
        takes: &[field("name", Kind::Text, "", ""), field("value", Kind::Number, "", "")],
        gives: Gives::Nothing,
        text: text(
            "Changes a value of an effect while it runs. What lasts follows it: particles that keep coming, and sounds in a loop. Does nothing once the effect has ended, as do the next two.",
            "改变正在放的特效的一个数值。持续的部分会跟着变：不断冒出的粒子和循环的声音。特效已经结束时什么都不做，下面两个也一样。",
        ),
        changes: true,
    },
    Function {
        path: "effect:move",
        takes: &PLACE,
        gives: Gives::Nothing,
        text: text(
            "Moves it to a place. Particles that are in the air and marks stay where they are.",
            "移到一个位置。已经飞出的粒子和地上的痕迹留在原处。",
        ),
        changes: true,
    },
    Function {
        path: "effect:stop",
        takes: &[],
        gives: Gives::Nothing,
        text: text(
            "Stops it. Particles that are in the air fly on, and marks stay as long as the file says.",
            "停下。已经飞出的粒子会飞完，痕迹按文件里写的时间留着。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.data",
        takes: &[],
        gives: Gives::One(
            Kind::Anything,
            text(
                "A table for numbers, texts, flags and tables of these. Ask for it again after a game was loaded.",
                "一张表，可以放数字、文字、布尔值和由它们组成的表。读档之后要重新取。",
            ),
        ),
        text: text("What the plugin keeps in saved games.", "跟着存档走的数据。"),
        changes: true,
    },
    Function {
        path: "plugin.provide",
        takes: &[field("interface", Kind::Anything, "", "")],
        gives: Gives::Nothing,
        text: text(
            "Offers something to other plugins, usually a table with functions.",
            "提供给别的插件用的东西，通常是一张装着函数的表。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.use",
        takes: &[field(
            "id",
            Kind::Text,
            "Listed in `requires` or `after`, so that it is loaded before.",
            "写在 `requires` 或 `after` 里，这样它会先加载。",
        )],
        gives: Gives::One(
            Kind::Anything,
            text("What that plugin provides, or nil.", "那个插件提供的东西，没有时是 nil。"),
        ),
        text: text("Asks for what another plugin offers.", "取得别的插件提供的东西。"),
        changes: false,
    },
    Function {
        path: "plugin.callback",
        takes: &[field(
            "f",
            Kind::Function,
            "A function that another plugin passed.",
            "别的插件交来的函数。",
        )],
        gives: Gives::One(Kind::Function, text("", "")),
        text: text(
            "Wraps a function before it is kept. An error in it is then reported with the plugin it came from, and it does nothing once that plugin is gone.",
            "存下函数以前先包一层。之后它出错时算在它自己的插件上；那个插件不在了，它就什么都不做。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.log",
        takes: &[
            field("text", Kind::Anything, "", ""),
            maybe(
                "...",
                Kind::More,
                "Put in place of `%s`, `%d` and so on.",
                "填进 `%s`、`%d` 等位置。",
            ),
        ],
        gives: Gives::Nothing,
        text: text(
            "Writes a line to the log. `print` does the same.",
            "往日志里写一行。`print` 也写到那里。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.stopwatch",
        takes: &[],
        gives: Gives::One(
            Kind::Number,
            text(
                "Seconds since the engine started, to a millionth or finer.",
                "引擎启动以来的秒数，精确到百万分之一秒或更细。",
            ),
        ),
        text: text(
            "Reads a fine clock, to measure how long code takes. Nothing in the game may depend on it: the same recording would then play differently every time.",
            "读一个精细的时钟，用来量一段代码要多久。玩法不能依赖它，否则同一份录制每次重放都不一样。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.say",
        takes: &[
            field("zh", Kind::Text, "", ""),
            maybe("en", Kind::Text, "", ""),
            maybe("...", Kind::More, "As in `plugin.log`.", "和 `plugin.log` 一样。"),
        ],
        gives: Gives::One(Kind::Text, text("", "")),
        text: text("Picks the text in the language of the game.", "按游戏的语言取一种文字。"),
        changes: false,
    },
    Function {
        path: "plugin.spaced",
        takes: &[field("text", Kind::Text, "", "")],
        gives: Gives::One(Kind::Text, text("", "")),
        text: text(
            "Puts spaces between Chinese characters, for fonts that have none of their own.",
            "在汉字之间加空格，给没有留字距的字库用。",
        ),
        changes: false,
    },
];

/// The tables that functions of plugins receive.
pub const HANDED: &[Handed] = &[
    Handed {
        name: "step",
        text: text("What `f` receives in `plugin.on_step`.", "`plugin.on_step` 的 `f` 收到的表。"),
        fields: &[
            field("number", Kind::Number, "Counts from 1.", "从 1 开始数。"),
            field(
                "time",
                Kind::Number,
                "Seconds at the end of the step.",
                "这一步结束的时刻，秒。",
            ),
            field("length", Kind::Number, "1/60.", "1/60。"),
            field(
                "events",
                Kind::Table,
                "What happened during the step, in order, see [`event`](#event) and [the names of keys](script.md#events).",
                "这一步里发生的事，按先后排好，见 [`event`](#event) 和[按键的名称](script.md#events)。",
            ),
        ],
    },
    Handed {
        name: "frame",
        text: text(
            "What `f` receives in `plugin.on_frame`.",
            "`plugin.on_frame` 的 `f` 收到的表。",
        ),
        fields: &[
            field(
                "time",
                Kind::Number,
                "The moment that the picture shows, in seconds.",
                "画面显示的时刻，秒。",
            ),
            field(
                "length",
                Kind::Number,
                "Seconds since the picture before. After a pause, only the time that the game makes up for: 0.12 at most.",
                "离上一次出图多少秒。停顿以后，只算游戏补上的那段时间，最多 0.12。",
            ),
            field(
                "part",
                Kind::Number,
                "From 0 to 1, where the picture lies between the step before the last and the last.",
                "0 到 1，画面落在上一步和这一步之间的哪里。",
            ),
            field(
                "mouse",
                Kind::Table,
                "How far the mouse has moved since the picture before: `x` to the right and `y` down, in counts of its sensor. The number of pictures decides how this is split up, so it is only for what does not change the course of the game. [Otherwise](script.md#events) use the events of `on_step`.",
                "上一帧以来鼠标移动了多少：`x` 向右，`y` 向下，是鼠标自己的计数。每帧分到多少取决于帧数，所以只用在不影响玩法的地方。[影响玩法的](script.md#events)用 `on_step` 里的事件。",
            ),
        ],
    },
    Handed {
        name: "event",
        text: text("One of `step.events`.", "`step.events` 里的一项。"),
        fields: &[
            field(
                "key",
                Kind::Text,
                "Which key, button, stick or movement.",
                "哪个按键、按钮、摇杆或移动。",
            ),
            field(
                "at",
                Kind::Number,
                "Seconds since the start of the step.",
                "从这一步的开头算起，秒。",
            ),
            maybe(
                "down",
                Kind::Flag,
                "For keys and buttons: true when pressed, false when let go.",
                "按键和按钮：按下是 true，松开是 false。",
            ),
            maybe(
                "lost",
                Kind::Flag,
                "true when the player did not let go, but the window lost the keyboard or a menu opened.",
                "不是玩家松手，而是窗口失去焦点或打开了菜单时为 true。",
            ),
            maybe(
                "x",
                Kind::Number,
                "For the mouse, the wheel, sticks and triggers.",
                "鼠标、滚轮、摇杆和扳机才有。",
            ),
            maybe("y", Kind::Number, "", ""),
        ],
    },
];

/// What a plugin finds in `plugin` besides the functions.
pub const VALUES: &[Field] = &[
    field(
        "settings",
        Kind::Table,
        "The settings of the [manifest](script.md#others) with their present values.",
        "[清单](script.md#others)里的设置现在的值。",
    ),
    field(
        "folder",
        Kind::Text,
        "The folder of the plugin, for `io.open`.",
        "插件文件夹，给 `io.open` 用。",
    ),
    field("id", Kind::Text, "The name of the plugin.", "插件的名称。"),
    maybe(
        "on_setting",
        Kind::Function,
        "Set it to `function(key, value)`: called after the player changed a setting.",
        "写成 `function(key, value)`：玩家改了设置之后调用。",
    ),
    maybe(
        "on_load",
        Kind::Function,
        "Set it to `function()`: called after a saved game was loaded.",
        "写成 `function()`：读档之后调用。",
    ),
];

impl Function {
    pub fn is_method(&self) -> bool {
        self.path.contains(':')
    }

    /// Lua that checks the arguments, calls whoever does the work and shapes the answer. It returns
    /// a function that takes the worker and what is passed to it first, and gives the function that
    /// plugins see.
    ///
    /// The worker answers `false` and a sentence when it cannot do it. That becomes an error at the
    /// line of the plugin.
    pub(crate) fn wrapper(&self) -> String {
        use std::fmt::Write;
        let path = self.path;
        let mut names: Vec<&str> = self.takes.iter().map(|f| f.name).collect();
        let mut body = String::new();
        let mut line = |text: std::fmt::Arguments| writeln!(body, "{text}").expect("into memory");
        let mut passed = vec!["first".to_owned()];
        if self.is_method() {
            names.insert(0, "self");
            line(format_args!("local handle = handles[self]"));
            line(format_args!("if not handle then no_object('{path}', self) end"));
            passed.push("handle".to_owned());
        }
        for (i, field) in self.takes.iter().enumerate() {
            let name = field.name;
            let maybe = if field.optional { format!("{name} ~= nil and ") } else { String::new() };
            let mut check = |wrong: &str, wanted: Words| {
                line(format_args!(
                    "if {maybe}({wrong}) then wrong('{path}', '{name}', '{wanted}', {name}) end"
                ));
            };
            match field.kind {
                Kind::Number => check(
                    &format!("type({name}) ~= 'number' or {name} - {name} ~= 0"),
                    say!("a number", "数字"),
                ),
                Kind::Size => check(
                    &format!("type({name}) ~= 'number' or {name} - {name} ~= 0 or {name} <= 0"),
                    say!("a number above 0", "大于 0 的数字"),
                ),
                Kind::Flag => check(
                    &format!("type({name}) ~= 'boolean'"),
                    say!("true or false", "true 或 false"),
                ),
                Kind::Text => {
                    check(&format!("type({name}) ~= 'string'"), say!("a text", "一段文字"))
                }
                Kind::Table => {
                    check(&format!("type({name}) ~= 'table'"), say!("a table", "一张表"))
                }
                Kind::Function => {
                    check(&format!("type({name}) ~= 'function'"), say!("a function", "一个函数"))
                }
                Kind::Model => check(
                    &format!("type({name}) ~= 'string' and type({name}) ~= 'table'"),
                    say!("the path of a model or a table", "模型的路径，或者一张表"),
                ),
                Kind::Files => check(
                    &format!("type({name}) ~= 'string' and type({name}) ~= 'table'"),
                    say!("the path of a file or a list of paths", "文件的路径，或者一串路径"),
                ),
                Kind::Material | Kind::Out | Kind::Object(_) => {
                    unreachable!("{path}: {name} is of a kind that is only given")
                }
                Kind::Place | Kind::Texts | Kind::OneOf(_) | Kind::SomeOf(_) => {
                    unreachable!("{path}: {name} is of a kind that only tools take")
                }
                Kind::Anything | Kind::More => {}
                Kind::Numbers(of) => {
                    line(format_args!(
                        "local {name}_at, {name}_count = numbers({i}, '{path}', '{name}', {name}, {of})"
                    ));
                    passed.push(format!("{name}_at"));
                    passed.push(format!("{name}_count"));
                    continue;
                }
            }
            passed.push(name.to_owned());
        }
        let call = format!("work({})", passed.join(", "));
        match self.gives {
            Gives::Nothing => {
                line(format_args!("local failed, problem = {call}"));
                line(format_args!("if failed == false then error('{path}: ' .. problem, 2) end"));
            }
            Gives::One(Kind::Object(kind), _) => {
                line(format_args!("local id, more = {call}"));
                line(format_args!("if id == false then error('{path}: ' .. more, 2) end"));
                line(format_args!("return object('{kind}', id, more)"));
            }
            Gives::One(..) => {
                line(format_args!("local value, problem = {call}"));
                line(format_args!(
                    "if value == false and problem then error('{path}: ' .. problem, 2) end"
                ));
                line(format_args!("return value"));
            }
            Gives::Fields(fields, _) => {
                let list: Vec<String> = fields
                    .iter()
                    .map(|f| match f.kind {
                        Kind::Out => {
                            ["x", "y", "z", "far"].map(|v| format!("{}_{v}", f.name)).join(", ")
                        }
                        _ => format!("{}_", f.name),
                    })
                    .collect();
                let first = &list[0];
                line(format_args!("local {} = {call}", list.join(", ")));
                line(format_args!("if {first} == nil then return nil end"));
                let table = fields.iter().map(|f| match f.kind {
                    Kind::Material if f.optional => {
                        format!("{0} = {0}_ and materials[{0}_]", f.name)
                    }
                    Kind::Material => format!("{0} = materials[{0}_]", f.name),
                    Kind::Out => format!(
                        "{0} = {0}_x and {{ nx = {0}_x, ny = {0}_y, nz = {0}_z, depth = {0}_far }}",
                        f.name
                    ),
                    _ => format!("{0} = {0}_", f.name),
                });
                line(format_args!("return {{ {} }}", table.collect::<Vec<_>>().join(", ")));
            }
        }
        format!(
            "return function(work, first)\nreturn function({})\n{body}end\nend\n",
            names.join(", ")
        )
    }
}
