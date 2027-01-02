//! The one list of what the engine offers to plugins.
//!
//! The functions that Lua sees, the checks of what is passed to them and the reference in
//! `docs/script-api.md` are all made from it.

use openwarband_words::{Words, say};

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
    /// A person or a target. Agents get a number for it.
    Who,
    /// A list of numbers that the function fills. The count is that of all bones times this.
    Room(usize),
    /// A list of x, y and z. This and what follows is only for tools of agents.
    Place,
    /// A list of texts.
    Texts,
    /// A list of numbers and texts.
    Values,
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
    /// The same, made by whoever does the work, who may use one that it was given.
    Filled(&'static [Field], Text),
    /// A list of such tables.
    List(&'static [Field], Text),
    /// Several values, one after the other.
    Values(&'static [Field], Text),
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

const SURFACE: [Field; 2] = [
    field(
        "path",
        Kind::Text,
        "A [surface](surfaces.md) in the folder of the plugin, such as `surfaces/black_matter`. `.wgsl` may be left out.",
        "插件文件夹里的一个[表面函数](surfaces.md)，例如 `surfaces/black_matter`，`.wgsl` 可以不写。",
    ),
    maybe(
        "material",
        Kind::Text,
        "The material of the model that gets it. Without a name, all get it that have none of their own.",
        "换给模型的哪个材质。不写时，没有单独指定的材质全部换上。",
    ),
];

const SURFACE_TEXT: Text = text(
    "Gives a material a surface that you have written: it can swell, glow and change its colour. One that the material has already is replaced, with its values. A file that is saved while the game runs is used at once.",
    "给一个材质换上自己写的表面：能鼓起、发光、变色。这个材质原来的表面连同它的数值被替换。游戏运行时保存文件，立刻用新的一版。",
);

const SURFACE_VALUE: [Field; 2] = [
    field(
        "name",
        Kind::Text,
        "A value that the file of the surface declares.",
        "表面文件里登记的一个数值。",
    ),
    field(
        "value",
        Kind::Anything,
        "A number, or a list for a value of several numbers, such as `{ 1, 0.1, 0 }`. A number beyond its limits counts as the nearest that is allowed.",
        "一个数字；由几个数组成的写成一列，例如 `{ 1, 0.1, 0 }`。超出范围时按最近的允许值算。",
    ),
];

const SURFACE_SET: Text = text(
    "Changes a value of its surfaces, for this one alone. Pictures between two steps show it in between, as they do with bones.",
    "改变它的表面的一个数值，只改这一个。两步之间的画面像骨头一样补出中间的值。",
);

const CALLED: &[Field] = &[field("f", Kind::Function, "", "")];

const EVENT: Field = field(
    "event",
    Kind::Text,
    "A name that a rule of his graph waits for with `on`.",
    "他的动画图里某条规则的 `on` 写的名字。",
);

const BONE_PLACE: [Field; 7] = [
    field("x", Kind::Number, "Metres, in the world.", "米，世界坐标。"),
    field("y", Kind::Number, "", ""),
    field("z", Kind::Number, "", ""),
    field(
        "qx",
        Kind::Number,
        "How it is turned since the model stood at rest, as in `body:pose`.",
        "从模型静止的样子算起的朝向，和 `body:pose` 里一样。",
    ),
    field("qy", Kind::Number, "", ""),
    field("qz", Kind::Number, "", ""),
    field("qw", Kind::Number, "", ""),
];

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
            "Calls `f(frame)` after the steps that are due and before they are shown, about 60 times a second. The engine makes the pictures in between. For what is only looked at: the camera, trails, sparks.",
            "走完该走的步、交给画面之前调用 `f(frame)`，每秒大约 60 次，其间的画面由引擎补出。只影响观看的东西写在这里：镜头、拖尾、火花。",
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
            "Calls `f()` at the same moments as [`plugin.on_frame`](#plugin-on-frame). The name that both engines know.",
            "和 [`plugin.on_frame`](#plugin-on-frame) 在同样的时刻调用 `f()`。两个引擎共用的写法。",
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
        path: "plugin.scene.surface",
        takes: &[
            PLACE[0],
            PLACE[1],
            PLACE[2],
            maybe(
                "reach",
                Kind::Size,
                "How far down to look, in metres. 1 if it is left out.",
                "往下最多找多少米，不写是 1。",
            ),
        ],
        gives: Gives::Fields(
            &[
                field("z", Kind::Number, "Its height.", "它的高度。"),
                maybe(
                    "soil",
                    Kind::Material,
                    "The kind of ground that is painted there, such as `turf`, also under a plant or a prop. nil where there is no such ground, as in rooms.",
                    "那里刷的地面种类，例如 `turf`。上面有植物或物件时也给出。没有这种地面的地方是 nil，例如室内。",
                ),
                maybe(
                    "surface",
                    Kind::Material,
                    "The material that is seen there. On a prop that of its mesh, and on the ground the same as `soil`. On a model that a plugin has put up it is that of the model. nil where nothing is seen, as on a shape without a model.",
                    "看到的材质。物件上是网格的材质，地面上和 `soil` 一样。在插件放进来的模型上是模型的材质。那里没有画出来的表面时是 nil，例如只加了形状、没有放模型。",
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
                "What the highest surface at or below the place looks like, or nil.",
                "这个位置和它下面最高的表面看上去是什么；没有时是 nil。",
            ),
        ),
        text: text(
            "Asks what the ground below a place looks like, so that dust and splinters fit it. This takes some 30 microseconds, as long as dozens of calls of `plugin.scene.ground`, so ask at the moment when it is needed and not in every step. The first question at a model of a plugin also reads the images of the model.",
            "问一个位置下面的地面看上去是什么，尘土和碎屑就能和它相配。一次约 30 微秒，抵得上几十次 `plugin.scene.ground`，所以只在需要的那一下问，不要每步都问。第一次问到插件放进来的某个模型时，还要读这个模型的贴图。",
        ),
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
            "Moves something that walks. It slides along walls and edges, goes up and down steps and slopes, stays on the ground in between, and goes nowhere where its head has no room. Every wall stays `radius` away from its middle, so a gap has to be twice as wide. People of the original have a radius of 0.3, and a height of 1.75 if they are of the usual size. With these it gets up steps of 52 cm and slopes of 66 degrees, and the more the higher it is.",
            "移动一个会走路的东西。它沿着墙和棱滑，上下台阶和斜坡，途中一直贴着地面，头顶不够高的地方过不去。墙离它的中心始终有 `radius` 远，所以缝要有两倍宽才过得去。原版的人半径 0.3，普通体型高 1.75。用这两个数时，能上 52 厘米的台阶和 66 度的斜坡；越高的东西能上的越多。",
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
        path: "body:set_surface",
        takes: &SURFACE,
        gives: Gives::Nothing,
        text: SURFACE_TEXT,
        changes: true,
    },
    Function {
        path: "body:set",
        takes: &SURFACE_VALUE,
        gives: Gives::Nothing,
        text: SURFACE_SET,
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
        path: "plugin.person",
        takes: &[
            field(
                "graph",
                Kind::Text,
                "The path of a [graph](motion.md#file) in the folder of the plugin. The graph names the model.",
                "插件文件夹里一个[动画图](motion.md#file)的路径，模型写在动画图里。",
            ),
            PLACE[0],
            PLACE[1],
            PLACE[2],
            field(
                "yaw",
                Kind::Number,
                "Where he looks, as in `plugin.view()`.",
                "他朝哪里，和 `plugin.view()` 里的一样。",
            ),
            maybe(
                "options",
                Kind::Table,
                "`model` is the path of another model with the same bones, instead of the one that the graph names.",
                "`model` 是另一个骨头相同的模型的路径，用来代替动画图里写的那个。",
            ),
        ],
        gives: Gives::One(
            Kind::Object("person"),
            text(
                "`person.bones`, `person.names` and `person.rest` are the same as those of a [`body`](#plugin-body), and `sound:play` takes a person as its `body`. A person is always the same object, wherever a plugin gets him from: `who == enemy` compares two, and `health[who]` keeps something for him.",
                "`person.bones`、`person.names` 和 `person.rest` 与 [`body`](#plugin-body) 的一样，`sound:play` 的 `body` 也可以是一个人。同一个人始终是同一个对象，不管从哪里拿到：可以用 `who == enemy` 比较，也可以用 `health[who]` 给他存东西。",
            ),
        ),
        text: text(
            "Puts somebody there who follows a [graph of movements](motion.md). The engine joins the movements, keeps the feet on the ground, lets people fly and get up, and draws them. A graph that is saved while the game runs is followed at once.",
            "放一个按[动画图](motion.md)行动的人。引擎负责让动作相接、让脚踩住地面、打飞和爬起来，并把他画出来。游戏运行时保存动画图，他立刻用新的一版。",
        ),
        changes: true,
    },
    Function {
        path: "person:set",
        takes: &[
            field(
                "name",
                Kind::Text,
                "One of the `takes` of his graph, `alive`, or a value of a [surface](surfaces.md) on him.",
                "他的动画图里 `takes` 的一个名字、`alive`，或他身上[表面](surfaces.md)的一个数值。",
            ),
            field(
                "value",
                Kind::Anything,
                "A number, and true or false for `alive`. A value of a surface may be a list of numbers.",
                "数字；`alive` 是 true 或 false。表面的数值可以是一列数字。",
            ),
        ],
        gives: Gives::Nothing,
        text: text(
            "Sets a value of his graph, such as `set(\"speed\", 3)`. After `set(\"alive\", false)`, rules that ask for `alive` do not apply any more, and he stays where he falls. A name that both his graph and a surface have is set in both.",
            "设置动画图的一个数值，例如 `set(\"speed\", 3)`。`set(\"alive\", false)` 以后，要求 `alive` 的规则不再成立，他倒下就不再起来。动画图和表面都有的名字，两边一起设置。",
        ),
        changes: true,
    },
    Function {
        path: "person:get",
        takes: &[field(
            "name",
            Kind::Text,
            "One of the `takes` of his graph.",
            "他的动画图里 `takes` 的一个名字。",
        )],
        gives: Gives::One(Kind::Number, text("", "")),
        text: text(
            "Reads a value of his graph as it is now. A value with a `change` gets to what was set little by little.",
            "读出动画图的一个数值现在是多少。写了 `change` 的数值，是逐渐变到设置的值的。",
        ),
        changes: false,
    },
    Function {
        path: "person:face",
        takes: &[field(
            "yaw",
            Kind::Number,
            "As in `plugin.view()`: 0 looks along +Y, and to the left is more.",
            "和 `plugin.view()` 里一样：0 朝 +Y，向左转为正。",
        )],
        gives: Gives::Nothing,
        text: text(
            "Lets him turn to a direction, as fast as `turns` in his graph allows. He does not turn while he flies.",
            "让他转向一个方向，快慢由动画图的 `turns` 决定。被打飞时不转。",
        ),
        changes: true,
    },
    Function {
        path: "person:send",
        takes: &[
            EVENT,
            maybe(
                "blow",
                Kind::Table,
                "What strikes him, see [`blow`](#blow).",
                "打在他身上的一击，见 [`blow`](#blow)。",
            ),
        ],
        gives: Gives::One(
            Kind::Flag,
            text(
                "false if he has already felt a blow of this number.",
                "这个编号的一击他已经挨过时是 false。",
            ),
        ),
        text: text(
            "Sends an event to his graph, such as `send(\"attack\")`. The rules of the graph decide what follows.",
            "给他的动画图发一个事件，例如 `send(\"attack\")`。接下来做什么由动画图的规则决定。",
        ),
        changes: true,
    },
    Function {
        path: "person:hold",
        takes: &[field("seconds", Kind::Number, "", "")],
        gives: Gives::Nothing,
        text: text(
            "Stops him and everything that he does for so long. Then he goes on from the same pose at the same speed. It is for the moment in which a blow lands.",
            "让他连同正在做的一切停住这么久，然后从同样的姿势和速度接着动。用在打中的那一刻。",
        ),
        changes: true,
    },
    Function {
        path: "person:can",
        takes: &[EVENT],
        gives: Gives::One(Kind::Flag, text("", "")),
        text: text(
            "Asks whether an event would do something right now, for example whether the next strike can follow.",
            "问现在发一个事件会不会立刻起作用，例如能不能接下一招。",
        ),
        changes: false,
    },
    Function {
        path: "person:state",
        takes: &[
            maybe(
                "into",
                Kind::Table,
                "A table that is filled and given back, instead of making another one.",
                "写进这张表并返回它，不另做一张。",
            ),
            maybe(
                "layer",
                Kind::Text,
                "A [layer](motion.md#layers) of his graph instead of the whole body.",
                "动画图里的一[层](motion.md#layers)，不写就是全身。",
            ),
        ],
        gives: Gives::Filled(
            &[
                field("name", Kind::Text, "The state.", "状态的名称。"),
                field("time", Kind::Number, "Seconds since it began.", "它开始了多少秒。"),
                field("done", Kind::Flag, "Whether its movement is over.", "动作放完了。"),
                field(
                    "strikes",
                    Kind::Flag,
                    "Whether he can hit somebody at this moment.",
                    "这一刻打不打得中人。",
                ),
                field(
                    "flies",
                    Kind::Flag,
                    "Whether his body is loose: it flies, rolls or lies there.",
                    "身体是不是松开的：在飞、在滚或躺着。",
                ),
            ],
            text("nil if the layer does nothing.", "这一层没有事做时是 nil。"),
        ),
        text: text("Tells what he does at the moment.", "取得他现在在做什么。"),
        changes: false,
    },
    Function {
        path: "person:place",
        takes: &[],
        gives: Gives::Values(
            &[
                PLACE[0],
                PLACE[1],
                PLACE[2],
                field("yaw", Kind::Number, "Where he looks.", "他朝哪里。"),
            ],
            text(
                "Write `local x, y, z, yaw = who:place()`.",
                "写成 `local x, y, z, yaw = who:place()`。",
            ),
        ),
        text: text(
            "Tells where he stands. It follows his body while he flies.",
            "取得他站在哪里。被打飞时跟着身体走。",
        ),
        changes: false,
    },
    Function {
        path: "person:bone",
        takes: &[
            field("bone", Kind::Anything, "Its name or its number.", "名称或编号。"),
            maybe(
                "into",
                Kind::Table,
                "A table that is filled and given back.",
                "写进这张表并返回它。",
            ),
        ],
        gives: Gives::Filled(&BONE_PLACE, text("", "")),
        text: text(
            "Tells where one of his bones is at the end of the last step.",
            "取得他的一根骨头在上一步结束时的位置和朝向。",
        ),
        changes: false,
    },
    Function {
        path: "person:get_pose",
        takes: &[maybe(
            "values",
            Kind::Room(10),
            "A table or an array of `ffi` that is filled and given back.",
            "写进这张表或这个 `ffi` 数组，并返回它。",
        )],
        gives: Gives::One(
            Kind::Numbers(10),
            text(
                "Ten for each bone, just as [`body:pose`](#body-pose) takes them.",
                "每根骨头 10 个，和 [`body:pose`](#body-pose) 收的完全一样。",
            ),
        ),
        text: text("Reads all of his bones at once.", "一次读出他的全部骨头。"),
        changes: false,
    },
    Function {
        path: "person:move",
        takes: &[
            PLACE[0],
            PLACE[1],
            PLACE[2],
            maybe("yaw", Kind::Number, "The same as before if left out.", "不写就和原来一样。"),
        ],
        gives: Gives::Nothing,
        text: text(
            "Puts him somewhere else at once, to bring him back or to take him to another place. He begins anew, as if he had just been placed: in the state of `start`, at rest, and not in the air. What was `set` stays. Pictures show nothing in between.",
            "直接换到一个地方，用来重生和传送。动作从头开始，和刚放下时一样：回到 `start` 的状态，站着不动，不再飞。`set` 过的留着。画面不补中间的路。",
        ),
        changes: true,
    },
    Function {
        path: "person:set_surface",
        takes: &SURFACE,
        gives: Gives::Nothing,
        text: SURFACE_TEXT,
        changes: true,
    },
    Function {
        path: "person:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Takes him away.", "拿掉他。"),
        changes: true,
    },
    Function {
        path: "plugin.on_hit",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f(who, other, hit)` when somebody hits somebody. `who` strikes, `other` is the person or the [`target`](#plugin-target) that is hit, and [`hit`](#hit) says how. A blow is told once for each one whom it hits, before the next `on_step`. Every plugin hears of all blows, also of those of people that other plugins have placed. The engine only tells: whether anybody is pushed, stopped or hurt is up to plugins.",
            "有人打中别人时调用 `f(who, other, hit)`。`who` 是出手的人，`other` 是被打中的人或 [`target`](#plugin-target)，[`hit`](#hit) 写着怎样打中的。同一击打中同一个人只报一次，在下一次 `on_step` 之前。每个插件都收到所有的打击，包括别的插件放的人。引擎只报告：推不推、停不停、扣多少血由插件决定。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.on_bump",
        takes: CALLED,
        gives: Gives::Nothing,
        text: text(
            "Calls `f(who, other, bump)` when a loose body flies into something. `who` is the one who flies, and `other` is the person or the [`target`](#plugin-target) that he hits, or nil if it is the scene. [`bump`](#bump) says how. It is told before the next `on_step`, after `on_hit`, and every plugin hears of all of them. In one flight, each person and each target is told once; a new blow begins a new flight. Whoever is slower than 1 m/s against somebody, or 3 m/s against the scene, only touches, and that is not told: 3 m/s is a fall from half a metre. What the one who is hit does is up to his graph, which gets the event [`bumped`](motion.md#blows), whether a plugin listens or not.",
            "松开的身体撞上东西时调用 `f(who, other, bump)`。`who` 是飞着的人；`other` 是被撞的人或 [`target`](#plugin-target)，撞到场景时是 nil；[`bump`](#bump) 写着怎样撞的。在 `on_hit` 之后、下一次 `on_step` 之前调用，每个插件都收到全部。一次飞行里，同一个人或同一个 target 只报一次；再挨一下就算新的飞行。撞人的速度不到每秒 1 米，撞场景不到每秒 3 米，只算碰到，不报。每秒 3 米大约是从半米高掉下来。被撞的人怎样反应由他的动画图决定，那里会收到事件 [`bumped`](motion.md#blows)，和有没有插件在听无关。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.target",
        takes: &[
            field(
                "x",
                Kind::Number,
                "The lowest point of the capsule, in metres.",
                "胶囊的最低点，米。",
            ),
            field("y", Kind::Number, "", ""),
            field("z", Kind::Number, "", ""),
            field("radius", Kind::Size, "", ""),
            field(
                "height",
                Kind::Size,
                "Of the whole capsule, which is always upright.",
                "整个胶囊的高度。胶囊总是竖直的。",
            ),
        ],
        gives: Gives::One(Kind::Object("target"), text("", "")),
        text: text(
            "Puts up something that people can hit, and that is not drawn. It is for whoever is no `person`, such as a hero whose bones the plugin moves.",
            "放一个打得中的东西，不画出来。给不是 `person` 的角色用，例如由插件给出骨头的主角。",
        ),
        changes: true,
    },
    Function {
        path: "target:move",
        takes: &[
            PLACE[0],
            PLACE[1],
            PLACE[2],
            maybe(
                "height",
                Kind::Size,
                "How high it is from now on, for example during a roll.",
                "从现在起有多高，例如翻滚的时候。",
            ),
        ],
        gives: Gives::Nothing,
        text: text("Moves it to a place.", "移到一个位置。"),
        changes: true,
    },
    Function {
        path: "target:remove",
        takes: &[],
        gives: Gives::Nothing,
        text: text("Takes it away.", "拿掉它。"),
        changes: true,
    },
    Function {
        path: "plugin.set_parameter",
        takes: &[
            field(
                "name",
                Kind::Text,
                "One of [`plugin.parameters()`](#plugin-parameters), such as `walk.brakes`.",
                "[`plugin.parameters()`](#plugin-parameters) 里的一个，例如 `walk.brakes`。",
            ),
            field(
                "value",
                Kind::Anything,
                "A number, or true or false for what is on or off. The nearest number that is allowed is taken.",
                "数字；只有开和关的是 true 或 false。超出范围时取最近的。",
            ),
        ],
        gives: Gives::Nothing,
        text: text(
            "Changes one of the [parameters](parameters.md) of the engine for everybody, from the next step on, such as how fast [people turn while they walk](motion.md#walking). If several plugins set the same one, the last counts, and the player counts before all of them. When a plugin ends, what it has set ends with it.",
            "改变引擎的一个[参数](parameters.md)，下一步起对所有人起作用，例如人[边走边转](motion.md#walking)有多快。几个插件都设了同一个时，最后设的算；玩家设的排在所有插件前面。插件停止时，它设的也一起失效。",
        ),
        changes: true,
    },
    Function {
        path: "plugin.parameters",
        takes: &[],
        gives: Gives::List(
            &[
                field("name", Kind::Text, "", ""),
                field(
                    "value",
                    Kind::Anything,
                    "What it is at present: a number, or true or false.",
                    "现在的值：数字，或 true、false。",
                ),
                field(
                    "start",
                    Kind::Anything,
                    "What it is if nobody changes it.",
                    "没有人改时的值。",
                ),
                maybe("from", Kind::Number, "The limits of a number.", "数字的范围。"),
                maybe("to", Kind::Number, "", ""),
                field(
                    "text",
                    Kind::Text,
                    "What it does, in the language of the player.",
                    "它的作用，用玩家的语言写。",
                ),
                field(
                    "origin",
                    Kind::Text,
                    "Where `start` comes from: the original, a file of it, or this engine.",
                    "`start` 从哪里来：原版、原版的某个文件，或引擎自己。",
                ),
                maybe(
                    "by",
                    Kind::Text,
                    "Who has changed it: a module, a plugin or the player.",
                    "谁改的：模组、插件或玩家。",
                ),
            ],
            text("", ""),
        ),
        text: text(
            "Lists the [parameters](parameters.md) of the engine as they are at present.",
            "列出引擎的[参数](parameters.md)和现在的值。",
        ),
        changes: false,
    },
    Function {
        path: "plugin.scene.people",
        takes: &[
            field("x", Kind::Number, "The middle of a ball, in metres.", "球心，米。"),
            field("y", Kind::Number, "", ""),
            field("z", Kind::Number, "", ""),
            field("radius", Kind::Size, "", ""),
            field(
                "dx",
                Kind::Number,
                "How far the ball goes, in metres. 0, 0, 0 for one that stays where it is.",
                "球走多远，米。不动的球写 0, 0, 0。",
            ),
            field("dy", Kind::Number, "", ""),
            field("dz", Kind::Number, "", ""),
            maybe(
                "options",
                Kind::Table,
                "`except` is a person, a target or a list of them that do not count, such as the one who strikes. `into` is a list from before, which is filled again and given back.",
                "`except` 是不算在内的人或 target，一个或一个列表，例如出手的人自己。`into` 是以前返回的列表，写进去并返回它。",
            ),
        ],
        gives: Gives::List(
            &[
                field("who", Kind::Who, "", ""),
                field("x", Kind::Number, "Where the ball touches him.", "碰到的位置。"),
                field("y", Kind::Number, "", ""),
                field("z", Kind::Number, "", ""),
                maybe(
                    "bone",
                    Kind::Text,
                    "The name of the bone that is there. A shield and a weapon have their own. nil for a target.",
                    "碰到的骨头的名称，盾和武器有自己的骨头。target 没有。",
                ),
                field(
                    "share",
                    Kind::Number,
                    "From 0 to 1, how much of its way the ball has gone.",
                    "0 到 1，球走了全程的多少。",
                ),
            ],
            text("Those whom it meets first come first.", "先碰到的排在前面。"),
        ),
        text: text(
            "Finds everybody whom a ball touches: whom a claw or an arrow hits, or who is near. It goes by the shape of the bodies, and not by one wide cylinder around each.",
            "找出一个球碰到的所有人：爪子或箭打中了谁，或者谁在附近。按身体的形状判断，不是每人一个大圆柱。",
        ),
        changes: false,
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
            "Adds triangles to what is shown until the next `on_frame`, drawn in this order. After that they are gone, so `on_frame` is the place to write them.",
            "给画面加上三角形，按给出的顺序画，显示到下一次 `on_frame`。之后就没有了，所以要在 `on_frame` 里写。",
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
            "Points the camera, until the next call. For the pictures in between, views are joined like bones.",
            "摆放镜头，直到下一次调用。两次之间的画面，镜头像骨头一样由引擎补出。",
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
        path: "model:set_surface",
        takes: &SURFACE,
        gives: Gives::Nothing,
        text: SURFACE_TEXT,
        changes: true,
    },
    Function {
        path: "model:set",
        takes: &SURFACE_VALUE,
        gives: Gives::Nothing,
        text: SURFACE_SET,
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
        path: "plugin.layers",
        takes: &[field(
            "line",
            Kind::Text,
            "A command with what belongs to it, such as `who itm_sword.value`. [Plugins that change a module](plugins.md#commands) has all of them. What it changes happens only after the player has agreed on the command line, and `export` is not for plugins.",
            "一条命令和它的内容，例如 `who itm_sword.value`。全部命令见[改动模组的插件](plugins.md#commands)。要改什么，得玩家在命令行里同意才生效；插件不能用 `export`。",
        )],
        gives: Gives::One(
            Kind::Table,
            text(
                "The answer, as the command line and agents get it.",
                "回答，和命令行、AI 得到的一样。",
            ),
        ),
        text: text(
            "Asks which plugins lie over the module and who has changed what. A plugin can also ask to switch others or to change their order; the player decides. The first question about a large module takes some tenths of a second.",
            "问哪些插件叠在模组上面、谁改了什么。插件也可以请求开关别的插件或改次序，由玩家决定。大模组第一次问要零点几秒。",
        ),
        changes: true,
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
        name: "hit",
        text: text("What `f` receives in `plugin.on_hit`.", "`plugin.on_hit` 的 `f` 收到的表。"),
        fields: &[
            field("x", Kind::Number, "Where the blow lands.", "打在哪里。"),
            field("y", Kind::Number, "", ""),
            field("z", Kind::Number, "", ""),
            field(
                "dx",
                Kind::Number,
                "Which way the weapon or the fist goes there, one metre long.",
                "武器或拳头当时往哪边走，长度为 1。",
            ),
            field("dy", Kind::Number, "", ""),
            field("dz", Kind::Number, "", ""),
            field("speed", Kind::Number, "Metres a second.", "米每秒。"),
            maybe(
                "bone",
                Kind::Text,
                "The name of the bone that is hit. If it is that of a shield or of a weapon, the blow was caught. nil for a target.",
                "被打中的骨头的名称。是盾或武器的骨头，就是被挡住了。target 没有。",
            ),
            field("with", Kind::Text, "The name of the bone that strikes.", "用来打的骨头的名称。"),
            field(
                "state",
                Kind::Text,
                "The state of the one who strikes, so that each strike can do its own harm.",
                "出手的人在哪个状态，不同的招数可以给不同的伤害。",
            ),
            field(
                "blow",
                Kind::Number,
                "The number of this blow, which `person:send` takes as it is.",
                "这一击的编号，可以原样交给 `person:send`。",
            ),
        ],
    },
    Handed {
        name: "bump",
        text: text("What `f` receives in `plugin.on_bump`.", "`plugin.on_bump` 的 `f` 收到的表。"),
        fields: &[
            field("x", Kind::Number, "Where they touch.", "碰在哪里。"),
            field("y", Kind::Number, "", ""),
            field("z", Kind::Number, "", ""),
            field(
                "dx",
                Kind::Number,
                "Which way he flew, one metre long.",
                "他往哪边飞，长度为 1。",
            ),
            field("dy", Kind::Number, "", ""),
            field("dz", Kind::Number, "", ""),
            field(
                "speed",
                Kind::Number,
                "How fast he came towards the other one or the surface, in metres a second.",
                "他朝对方或表面去的速度，米每秒。",
            ),
            maybe(
                "push",
                Kind::Number,
                "How hard the other one is hit: as many metres as somebody flies who is thrown so. It is what the graph gets with `bumped`. nil for the scene.",
                "对方被撞得多重：以这样的速度被扔出去的人能飞多少米，和动画图随 `bumped` 收到的一样。撞场景时没有。",
            ),
            field(
                "with",
                Kind::Text,
                "The name of the bone with which he hits first.",
                "他先用哪根骨头撞上。",
            ),
            maybe(
                "bone",
                Kind::Text,
                "The name of the bone that is hit. nil for a target and the scene.",
                "被撞的骨头的名称。target 和场景没有。",
            ),
            maybe(
                "by",
                Kind::Who,
                "Who has thrown him. Whoever is knocked over by him and flies into somebody else passes it on. nil if nobody knows, or if that one is gone.",
                "是谁把他打飞的。被他撞飞的人再撞到别人，也还是这个人。不知道是谁、或者那个人已经移除时没有。",
            ),
            maybe(
                "blow",
                Kind::Number,
                "The number of the blow that has thrown him.",
                "把他打飞的那一击的编号。",
            ),
            maybe(
                "nx",
                Kind::Number,
                "Which way the surface faces. `nz` is close to 1 for a floor and close to 0 for a wall. nil for people and targets.",
                "表面朝哪边。地面的 `nz` 接近 1，墙的接近 0。撞人和 target 时没有。",
            ),
            maybe("ny", Kind::Number, "", ""),
            maybe("nz", Kind::Number, "", ""),
            maybe(
                "material",
                Kind::Text,
                "The name of the surface, as `plugin.scene.ground` gives it. nil for people and targets.",
                "表面的名称，和 `plugin.scene.ground` 给出的一样。撞人和 target 时没有。",
            ),
        ],
    },
    Handed {
        name: "blow",
        text: text(
            "What `person:send` takes as its second value. Everything may be left out.",
            "`person:send` 的第二个参数，都可以不写。",
        ),
        fields: &[
            maybe(
                "dx",
                Kind::Number,
                "Which way it pushes him over the ground, however long that is.",
                "沿地面往哪边推，长短没有关系。",
            ),
            maybe("dy", Kind::Number, "", ""),
            maybe(
                "push",
                Kind::Number,
                "How many metres. The rules of the graph say from how many on he staggers, slides or flies.",
                "推多少米。推多远算踉跄、滑退还是打飞，写在动画图的规则里。",
            ),
            maybe(
                "lift",
                Kind::Number,
                "How many metres higher a loose body gets than it was. `push` still says how far away it lands. Without it, the push decides how high the arc is.",
                "松开的身体比原来高出多少米，落在多远还是由 `push` 决定。不写时，弧高由 `push` 决定。",
            ),
            maybe(
                "x",
                Kind::Number,
                "Where it lands. A loose body spins if that is above or below its middle.",
                "打在哪里。高于或低于身体中间时，松开的身体会转。",
            ),
            maybe("y", Kind::Number, "", ""),
            maybe("z", Kind::Number, "", ""),
            maybe(
                "hold",
                Kind::Number,
                "Seconds for which he stops, as in `person:hold`.",
                "他停住多少秒，和 `person:hold` 一样。",
            ),
            maybe(
                "blow",
                Kind::Number,
                "The number of the blow. Only the first one with the same number counts.",
                "这一击的编号，同一个编号只有第一次算。",
            ),
            maybe(
                "by",
                Kind::Who,
                "Who strikes, for [`bump.by`](#bump). With `blow = hit.blow` it can be left out: the engine knows who has struck that blow.",
                "是谁打的，给 [`bump.by`](#bump) 用。写了 `blow = hit.blow` 时可以不写，引擎知道那一击是谁打的。",
            ),
        ],
    },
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
                "Seconds since the call before. After a pause, only the time that the game makes up for: 0.12 at most.",
                "离上一次调用多少秒。停顿以后，只算游戏补上的那段时间，最多 0.12。",
            ),
            field(
                "part",
                Kind::Number,
                "From 0 to 1, where that moment lies between the step before the last and the last. It is 1 in a window.",
                "0 到 1，那个时刻落在上一步和这一步之间的哪里。在窗口里是 1。",
            ),
            field(
                "mouse",
                Kind::Table,
                "How far the mouse has moved since the call before: `x` to the right and `y` down, in counts of its sensor. The number of calls decides how this is split up, so it is only for what does not change the course of the game. [Otherwise](script.md#events) use the events of `on_step`.",
                "上次调用以来鼠标移动了多少：`x` 向右，`y` 向下，是鼠标自己的计数。每次分到多少取决于调用的次数，所以只用在不影响玩法的地方。[影响玩法的](script.md#events)用 `on_step` 里的事件。",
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
                Kind::Room(_) => check(
                    &format!("type({name}) ~= 'table' and type({name}) ~= 'cdata'"),
                    say!("a table or an array of ffi", "一张表，或 ffi 的数组"),
                ),
                Kind::Material | Kind::Out | Kind::Object(_) | Kind::Who => {
                    unreachable!("{path}: {name} is of a kind that is only given")
                }
                Kind::Place | Kind::Texts | Kind::Values | Kind::OneOf(_) | Kind::SomeOf(_) => {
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
            Gives::Values(fields, _) => {
                let list: Vec<String> = fields.iter().map(|f| format!("{}_", f.name)).collect();
                let list = list.join(", ");
                line(format_args!("local {list} = {call}"));
                let [first, second] = [0, 1].map(|n| format!("{}_", fields[n].name));
                line(format_args!("if {first} == false then error('{path}: ' .. {second}, 2) end"));
                line(format_args!("return {list}"));
            }
            Gives::One(..) | Gives::Filled(..) | Gives::List(..) => {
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
