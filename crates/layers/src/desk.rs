//! What the player has in front of him to choose plugins: which ones there are, in which order, what they
//! change, and the setups. The command line, plugins and agents all use the same commands, which are lines of
//! text.

use crate::{
    Change, Effect, Found, Laid, Order, Setup, Version, compare, conflicts,
    export::export,
    lay::lay,
    log::within,
    look::{self, Root},
    patch::import,
    setup::{Wish, check_name},
    tables::Tables,
    things,
    went::Went,
};
use openwarband_module::{Folder, Layer, Layers, Translation, modules};
use openwarband_table::{Problem, meant};
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    fmt,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

/// Letters of a value that an answer shows, unless it was asked for that value alone.
const MOST_SHOWN: usize = 300;
const MOST_FOUND: usize = 60;
/// Changes that an answer lists.
const MOST_LISTED: usize = 200;

/// What a command is called, what comes behind it, and what it does.
pub struct Command {
    pub name: &'static str,
    pub takes: &'static str,
    /// What it does, in English and in Chinese.
    pub does: [&'static str; 2],
    pub needs: Needs,
}

/// What somebody has to be allowed for a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Needs {
    Look,
    /// Switches plugins, and makes setups.
    Choose,
    /// Writes a module into the folder of the game.
    Export,
    /// Says yes to what a plugin has asked for.
    Agree,
}

/// What a command would leave behind.
struct Plan {
    setup: Setup,
    order: Order,
}

/// What a game loads.
#[derive(PartialEq)]
struct Loads {
    loads: Vec<String>,
    /// Whether these are loaded only shows when their code runs.
    open: Vec<String>,
}

/// Who gives a command. What it changes is written down with this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Player,
    /// An agent, which the player has let in for more than playing. Code of others that did not run before needs
    /// his consent all the same.
    Agent {
        exports: bool,
    },
    /// The code of a plugin. It can look, and ask the player for more.
    Plugin(String),
}

impl Who {
    fn may(&self, needs: Needs) -> bool {
        match self {
            Self::Player => true,
            Self::Agent { exports: true } => needs <= Needs::Export,
            Self::Agent { exports: false } => needs <= Needs::Choose,
            Self::Plugin(_) => needs == Needs::Look,
        }
    }
}

impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Player => f.write_str("player"),
            Self::Agent { .. } => f.write_str("agent"),
            Self::Plugin(id) => write!(f, "plugin {id}"),
        }
    }
}

const fn command(
    name: &'static str,
    takes: &'static str,
    needs: Needs,
    en: &'static str,
    zh: &'static str,
) -> Command {
    Command { name, takes, does: [en, zh], needs }
}

pub const COMMANDS: &[Command] = &[
    command(
        "list",
        "",
        Needs::Look,
        "The plugins in their order, whether each is on, what it changes, and why one is left out.",
        "按先后列出插件：开没开，改了多少处，没有用上的写明原因。",
    ),
    command(
        "conflicts",
        "",
        Needs::Look,
        "Where plugins want different things: who they are, what each one says, and whose word counts.",
        "哪些插件改了同一处：是哪几个，各改成什么，现在用的是谁的。",
    ),
    command(
        "who",
        "PATH",
        Needs::Look,
        "Who has changed a value such as `itm_sword.value`, from the original to the last plugin.",
        "一个值是谁改的，例如 `itm_sword.value`，从原版到最后一个插件。",
    ),
    command(
        "show",
        "PATH",
        Needs::Look,
        "A thing or a value as it is now, written in the way in which `changes.lua` takes it.",
        "一样东西或一个值现在的内容，写法和 `changes.lua` 一样。",
    ),
    command(
        "find",
        "TEXT",
        Needs::Look,
        "Things with this text in their name, or in what the player calls them.",
        "名称里有这段文字的东西，也找玩家看到的叫法。",
    ),
    command("on", "PLUGIN", Needs::Choose, "Switches a plugin on.", "打开一个插件。"),
    command("off", "PLUGIN", Needs::Choose, "Switches a plugin off.", "关掉一个插件。"),
    command(
        "before",
        "PLUGIN OTHER",
        Needs::Choose,
        "Puts a plugin right before another one. The later one counts where both change the same.",
        "把一个插件排到另一个前面。两个改了同一处时，用后面那个的。",
    ),
    command(
        "after",
        "PLUGIN OTHER",
        Needs::Choose,
        "Puts a plugin right behind another one.",
        "把一个插件排到另一个后面。",
    ),
    command(
        "setups",
        "",
        Needs::Look,
        "The setups of this module. Each has its own plugins, order, settings and saved games.",
        "这个模组的几套配置。每套有自己的插件、次序、设置和存档。",
    ),
    command(
        "new",
        "SETUP",
        Needs::Choose,
        "Makes another setup with the plugins and settings of the present one.",
        "照现在这套配置的插件和设置再做一套。",
    ),
    command(
        "use",
        "SETUP",
        Needs::Choose,
        "Goes on with this setup from the next start.",
        "下次启动用这套配置。",
    ),
    command(
        "changed",
        "",
        Needs::Look,
        "Who has switched plugins or changed their order in this setup, the last one first.",
        "这套配置里是谁开关过插件、改过次序，最近的在前。",
    ),
    command(
        "since",
        "",
        Needs::Look,
        "What is different from when the game last got going: plugins that were switched, and files that are not the same.",
        "和上次进得去游戏时相比，哪些插件开关过，哪些文件变了。",
    ),
    command(
        "back",
        "",
        Needs::Choose,
        "Switches and orders the plugins as they were when the game last got going.",
        "把插件的开关和次序恢复成上次进得去游戏时的样子。",
    ),
    command(
        "asked",
        "",
        Needs::Look,
        "What plugins and AI would like to change. Nothing of it happens before the player agrees.",
        "插件和 AI 想改什么。玩家同意以前都不会改。",
    ),
    command(
        "agree",
        "NUMBER",
        Needs::Agree,
        "Does what has been asked for, by its number in `asked`. Only the player can.",
        "同意一个请求，写它在 `asked` 里的编号。只有玩家能用。",
    ),
    command(
        "refuse",
        "NUMBER",
        Needs::Agree,
        "Takes a request away. Only the player can.",
        "去掉一个请求。只有玩家能用。",
    ),
    command(
        "saves",
        "",
        Needs::Look,
        "The saved games of the setup, which plugins each one had, and what is different now.",
        "这套配置的存档，各自带着哪些插件，和现在有什么不同。",
    ),
    command(
        "export",
        "MODULE",
        Needs::Export,
        "Writes a module of its own with everything in it, which also runs in WSE2.",
        "全部合在一起，写成一个普通的模组，WSE2 也能用。",
    ),
    command(
        "import",
        "FOLDER",
        Needs::Export,
        "Makes a plugin of files that are meant to be copied over the module, such as another troops.txt.",
        "把要拿去覆盖剧本的文件（例如改过的 troops.txt）变成一个插件。",
    ),
];

/// Where everything is.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// The folder of the game, with `Modules` in it.
    pub game: PathBuf,
    /// The name of the module.
    pub module: String,
    /// Folders that hold plugins, each in a folder of its own. A later one wins.
    pub plugins: Vec<PathBuf>,
    /// If there are any, only these plugins are looked at.
    pub only: Vec<String>,
    /// The folder of all setups. Without it, nobody can switch anything.
    pub setups: Option<PathBuf>,
    /// The setup, or the one that was used last.
    pub setup: Option<String>,
}

impl Places {
    /// Those for a module, for every program that plays one or tells about it: the ones that the player has named, and
    /// for all others the usual ones. `own` is the folder that the engine has for this player.
    pub fn of(own: &Path, game: &Path, module: &str) -> Self {
        Self {
            game: game.to_owned(),
            module: module.to_owned(),
            plugins: vec![own.join("plugins")],
            only: vec![],
            setups: Some(own.join("setups")),
            setup: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Desk {
    places: Places,
    setup: Option<Setup>,
    /// What the saved game says that goes on.
    saved: Option<Layers>,
    /// All plugins that are there, whether this game may use them or not.
    found: Found,
    laid: Option<Arc<Laid>>,
    /// The order and what came of it when the module was laid first, which is what a game runs with.
    running: Option<(Order, Arc<Laid>)>,
    /// The tables of that which somebody has looked at. Reading a large one takes a while.
    tables: Option<Tables>,
    /// What a game starts with that has not got going yet.
    starts: Option<Went>,
}

/// Letters that show nothing, or turn around what stands beside them.
fn is_hidden(letter: char) -> bool {
    matches!(letter,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

fn sentence(words: Words) -> Value {
    words.to_string().into()
}

/// The start of a long text.
fn short(text: &str) -> String {
    match text.char_indices().nth(MOST_SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// What a change does, for an answer.
fn told(change: &Change) -> Map<String, Value> {
    let does = match &change.effect {
        Effect::Set(value) => {
            let value = short(value);
            return map(json!({
                "plugin": change.plugin, "value": value, "file": change.file, "line": change.line,
            }));
        }
        Effect::New(None) => say!("new", "新加的"),
        Effect::New(Some(like)) => say!("new, like {like}", "新加的，照着 {like}"),
        Effect::Removed => say!("takes it away", "删掉"),
        Effect::Added(row) => say!("adds {row}", "加上 {row}"),
        Effect::Dropped(row) => say!("takes out {row}", "拿掉 {row}"),
        Effect::Before(count) => {
            say!("puts {count} operations in front", "在前面插了 {count} 个操作")
        }
        Effect::After(count) => {
            say!("puts {count} operations behind", "在后面加了 {count} 个操作")
        }
    };
    map(json!({
        "plugin": change.plugin, "does": sentence(does), "file": change.file, "line": change.line,
    }))
}

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl Desk {
    pub fn open(places: Places) -> Result<Self, Problem> {
        let setup = (places.setups.as_ref())
            .map(|root| Setup::of(root, &places.module, places.setup.as_deref()))
            .transpose()?;
        let folder = Folder::of(&places.game, &places.module);
        if !folder.has("module.ini") {
            let shown = folder.path().display();
            let what = say!(
                "{shown} is no module: it has no module.ini",
                "{shown} 不是模组：里面没有 module.ini"
            );
            let there = modules(&places.game);
            let named = there.iter().find(|own| own.name == places.module);
            let hint = match named {
                Some(own) => {
                    let number = &own.module;
                    say!(
                        "It is from the Workshop. Take its number: `{number}`.",
                        "它来自创意工坊，要写编号 `{number}`。"
                    )
                    .to_string()
                }
                None => meant(&places.module, there.iter().map(|own| &*own.module)),
            };
            return Err(Problem::new(0, what).hint(hint));
        }
        let found = Found::within(&places.plugins);
        Ok(Self {
            places,
            setup,
            saved: None,
            found,
            laid: None,
            running: None,
            tables: None,
            starts: None,
        })
    }

    pub fn setup(&self) -> Option<&Setup> {
        self.setup.as_ref()
    }

    pub fn module(&self) -> &str {
        &self.places.module
    }

    /// The names of all things of a kind, by what they begin with, such as `trp_`.
    pub fn names(&mut self, kind: &str) -> Result<Vec<String>, Problem> {
        let mut tables = self.tables()?;
        let known = things::KINDS.iter().find(|own| own.prefix == kind);
        let names = known.filter(|own| tables.has(own.file)).map(|own| tables.names(own));
        self.tables = Some(tables);
        names.unwrap_or(Ok(vec![]))
    }

    /// The tables with what lies over them. Whoever has looked at them puts them back.
    fn tables(&mut self) -> Result<Tables, Problem> {
        let folder = self.laid()?.folder.clone();
        Ok(self.tables.take().unwrap_or_else(|| Tables::of(folder)))
    }

    /// The module as it lies on the disk.
    fn base(&self) -> Folder {
        Folder::of(&self.places.game, &self.places.module)
    }

    /// What the player has listed: in the setup, or else beside the plugins.
    pub fn order(&self) -> Order {
        self.order_of(self.setup.as_ref())
    }

    fn order_of(&self, setup: Option<&Setup>) -> Order {
        if let Some(order) = setup.and_then(Setup::order) {
            return order;
        }
        let texts = self.places.plugins.iter();
        let texts =
            texts.filter_map(|folder| std::fs::read_to_string(folder.join("plugins.txt")).ok());
        Order { listed: texts.flat_map(|text| Order::parse(&text).listed).collect() }
    }

    /// Whether this game was started with this plugin among others.
    fn may_use(&self, id: &str) -> bool {
        self.places.only.is_empty() || self.places.only.iter().any(|own| own == id)
    }

    /// An order for this game: plugins that it was not started with are off.
    fn used(&self, order: &Order) -> Order {
        let mut listed = order.listed.clone();
        listed.iter_mut().for_each(|(id, on)| *on &= self.may_use(id));
        let others = self.found.ids().filter(|id| !self.may_use(id));
        listed.extend(others.map(|id| (id.clone(), false)));
        Order { listed }
    }

    /// The module with all plugins that are on.
    pub fn laid(&mut self) -> Result<Arc<Laid>, Problem> {
        if let Some(laid) = &self.laid {
            return Ok(laid.clone());
        }
        let order = self.order();
        let used = self.used(&order);
        let (sorted, refused) = self.found.sorted(&used, &self.places.module);
        let mut laid = lay(&self.base(), &self.found, &sorted, self.saved.as_ref())?;
        laid.refused.extend(refused);
        // A saved game says that these were on as well.
        let coded = self.found.coded.iter().filter(|id| used.wants(id));
        let coded = coded.map(|id| Layer { id: id.clone(), ..Layer::default() });
        Arc::make_mut(&mut laid.folder.layers).list.extend(coded);
        let laid = Arc::new(laid);
        self.running.get_or_insert_with(|| (order, laid.clone()));
        Ok(self.laid.insert(laid).clone())
    }

    /// The order of the plugins that a game runs with, and what lies over its module. Whatever is switched
    /// meanwhile is for the next start.
    pub fn running(&mut self) -> Result<(Order, Arc<Laid>), Problem> {
        if self.running.is_none() {
            self.laid()?;
        }
        Ok(self.running.clone().expect("it was just laid"))
    }

    /// Reads a saved game. From now on, the module is laid as this game needs it, so that every number in it
    /// means what it did. With the bytes come sentences about what is different from then.
    pub fn go_on(&mut self, name: &str) -> Result<(Vec<u8>, Vec<Words>), Problem> {
        let Some(setup) = &self.setup else { return Err(no_setups()) };
        let bytes = setup.read_save(name)?;
        let saved =
            openwarband_script::layers_of(&bytes).map_err(|problem| problem.in_file(name))?;
        self.saved = Some(saved.clone());
        // Somebody may have put one there that was missing.
        self.look_again();
        self.running = None;
        (self.laid, self.tables) = (None, None);
        let now = self.laid()?;
        let mut told = compare(&saved, &now.folder.layers);
        told.extend(
            now.refused.iter().filter(|(id, _)| saved.list.iter().all(|l| l.id != **id)).map(
                |(id, problem)| {
                    let problem = problem.to_string();
                    say!("`{id}` is left out: {problem}", "没有用上 `{id}`：{problem}")
                },
            ),
        );
        Ok((bytes, told))
    }

    /// Reads the folders of the plugins once more.
    fn look_again(&mut self) {
        self.found = Found::within(&self.places.plugins);
        (self.laid, self.tables) = (None, None);
    }

    /// Does what a line says, if whoever gives it may do that. What a plugin wants to change waits until the
    /// player agrees, and so does code of others that an agent wants to run.
    pub fn ask(&mut self, line: &str, who: &Who) -> Result<Map<String, Value>, Problem> {
        let line = line.trim();
        // It is written down as one line.
        if line.contains(char::is_control) {
            let what = say!("a command is one line of text", "一条命令就是一行文字");
            return Err(Problem::new(0, what));
        }
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let known = COMMANDS.iter().map(|command| command.name);
        let command = COMMANDS.iter().find(|command| command.name == name).ok_or_else(|| {
            let what = say!("there is no command `{name}`", "没有 `{name}` 这个命令");
            Problem::new(0, what).hint(meant(name, known))
        })?;
        let asks = match who {
            Who::Player => false,
            // It reads a folder anywhere, and the player has to see which one before anything looks at it.
            Who::Agent { .. } => name == "import" && who.may(command.needs),
            Who::Plugin(_) => command.needs == Needs::Choose,
        };
        if !who.may(command.needs) && !asks {
            let what = say!("`{name}` is not allowed from here", "这里不能用 `{name}`");
            return Err(Problem::new(0, what).hint(say!(
                "The player can do it in a terminal: `openwarband layers {line}`.",
                "玩家可以在终端里做：`openwarband layers {line}`。"
            )));
        }
        let wanted = command.takes.split_whitespace().count();
        let there = rest.split_whitespace().count();
        // One name may have spaces in it.
        if there < wanted || (wanted == 0 && there > 0) || (wanted == 2 && there > 2) {
            let takes = command.takes;
            let what = say!("`{name}` is written differently", "`{name}` 不是这样写");
            return Err(Problem::new(0, what)
                .hint(say!("Write `{name} {takes}`.", "写成 `{name} {takes}`。")));
        }
        // What is decided and what is done come from the same look at the plugins.
        let plan = self.plan(name, rest)?;
        let woken = match (&plan, who) {
            (Some(plan), Who::Agent { .. } | Who::Plugin(_)) => self.wakes(plan)?,
            _ => BTreeSet::new(),
        };
        if asks || !woken.is_empty() {
            // The player decides by what he reads.
            if line.contains(is_hidden) {
                let what =
                    say!("there are letters in it that nobody can see", "里面有看不见的字符");
                return Err(Problem::new(0, what));
            }
            if name == "import" {
                // The same words have to mean the same folder wherever the player says yes.
                let folder = Path::new(rest);
                let up = folder.components().any(|part| part == Component::ParentDir);
                if !folder.is_absolute() || up {
                    let what =
                        say!("this is not the whole path of a folder", "这不是文件夹的完整路径");
                    return Err(Problem::new(0, what).in_file(rest));
                }
            }
            let print = self.found.print_of(&woken);
            let wish =
                Wish { by: who.to_string(), line: line.to_owned(), runs: woken.clone(), print };
            let number = self.need_setup()?.add_wish(wish)?;
            let next = say!(
                "the player has to agree: `openwarband layers agree {number}`",
                "要玩家同意：`openwarband layers agree {number}`"
            );
            let mut answer = map(json!({ "asked": line, "next": sentence(next) }));
            if !woken.is_empty() {
                answer.insert("runs".into(), json!(woken));
            }
            return Ok(answer);
        }
        let answer = self.carry_out(name, rest, plan)?;
        if matches!(command.needs, Needs::Choose | Needs::Export) {
            self.need_setup()?.write_down(&who.to_string(), line)?;
        }
        Ok(answer)
    }

    /// What a command would make of the order, or of the setup. Nothing if it leaves both alone.
    fn plan(&mut self, name: &str, rest: &str) -> Result<Option<Plan>, Problem> {
        if !matches!(name, "on" | "off" | "before" | "after" | "use" | "back") {
            return Ok(None);
        }
        self.look_again();
        let (id, other) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let own = self.need_setup()?.clone();
        Ok(Some(match name {
            "on" | "off" => Plan { order: self.switched(rest, name == "on")?, setup: own },
            "use" => {
                let setup = own.other(rest)?;
                Plan { order: self.order_of(Some(&setup)), setup }
            }
            "back" => {
                let went = Went::read(&own.went_file()).ok_or_else(never)?;
                Plan { order: went.order(&self.whole_order()?), setup: own }
            }
            _ => Plan { order: self.moved(id, other.trim(), name == "before")?, setup: own },
        }))
    }

    /// The plugins with code that a command switches on, whether they could be loaded or not, and those that could not
    /// be loaded before.
    fn wakes(&self, plan: &Plan) -> Result<BTreeSet<String>, Problem> {
        let (before, after) = (self.order(), &plan.order);
        // Some may be put there later. They count as if they had code, as does everything that cannot be told.
        let listed = before.listed.iter().chain(&after.listed).map(|(id, _)| id);
        let names = listed.chain(self.found.ids());
        let on = names.filter(|id| after.wants(id) && !before.wants(id));
        let mut woken: BTreeSet<String> = on.cloned().collect();
        // Once for all plugins, and once for those that this game was started with.
        let games = [(before.clone(), after.clone()), (self.used(&before), self.used(after))];
        let count = if self.places.only.is_empty() { 1 } else { 2 };
        for (before, after) in &games[..count] {
            let (now, later) = (self.runs_with(before)?, self.runs_with(after)?);
            woken.extend(later.loads.iter().filter(|id| !now.loads.contains(id)).cloned());
            // Any change may be what one of these has waited for.
            if now != later {
                woken.extend(later.open);
            }
        }
        woken.retain(|id| self.found.has_code(id));
        Ok(woken)
    }

    /// What a game would load with an order.
    fn runs_with(&self, order: &Order) -> Result<Loads, Problem> {
        let (mut loads, refused) = self.found.sorted(order, &self.places.module);
        let laid = lay(&self.base(), &self.found, &loads, None)?;
        let open = self
            .found
            .ids()
            .filter(|id| order.wants(id) && !refused.contains_key(*id) && !loads.contains(id));
        let open = open.cloned().collect();
        loads.retain(|id| !laid.refused.contains_key(id));
        Ok(Loads { loads, open })
    }

    /// Does what somebody has asked for, or nothing if the player does not agree.
    fn decide(&mut self, number: &str, agrees: bool) -> Result<Map<String, Value>, Problem> {
        let setup = self.need_setup()?.clone();
        let wish = number.parse().ok().and_then(|number: u64| {
            setup.wishes().waiting.remove(&number).map(|wish| (number, wish))
        });
        let Some((number, wish)) = wish else {
            let what = say!("there is no request {number}", "没有第 {number} 个请求");
            let hint = say!("`asked` lists them.", "用 `asked` 列出来。");
            return Err(Problem::new(0, what).hint(hint));
        };
        let line = wish.line.clone();
        if !agrees {
            setup.drop_wish(number)?;
            return Ok(map(json!({ "refused": line })));
        }
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
        let rest = rest.trim();
        let plan = self.plan(name, rest)?;
        let runs = plan.as_ref().map(|plan| self.wakes(plan)).transpose()?.unwrap_or_default();
        let which = runs.iter().cloned().collect::<Vec<_>>().join(", ");
        let Some(print) = self.found.print_of(&runs) else {
            let what = say!(
                "not all files of {which} are there and can be read, so nobody can tell whether they stay the same",
                "{which} 的文件不全、读不了或者太多，没法知道内容变没变"
            );
            let hint = say!(
                "Do it yourself if you trust them: `openwarband layers {line}`.",
                "信得过的话自己来做：`openwarband layers {line}`。"
            );
            return Err(Problem::new(0, what).hint(hint));
        };
        if (&wish.runs, wish.print.as_ref()) != (&runs, Some(&print)) {
            let number = setup.add_wish(Wish { runs, print: Some(print), ..wish })?;
            let what = say!(
                "what would run is not what it was when this was asked for: {which}",
                "要运行的插件和提出请求时不一样了：{which}"
            );
            let hint = say!(
                "Look at it. If you still want it, the request has the number {number} now: `agree {number}`.",
                "看过以后还同意，这个请求现在是 {number} 号：`agree {number}`。"
            );
            return Err(Problem::new(0, what).hint(hint));
        }
        let answer = match name {
            // Code of others may wait for it. Whoever has asked can ask for that as well.
            "import" => self.import(rest, true)?,
            _ => self.carry_out(name, rest, plan)?,
        };
        // Another setup may be the present one now, but this one was meant.
        setup.write_down(&format!("{}, with the player's consent", wish.by), &line)?;
        setup.drop_wish(number)?;
        Ok(answer)
    }

    fn carry_out(
        &mut self,
        name: &str,
        rest: &str,
        plan: Option<Plan>,
    ) -> Result<Map<String, Value>, Problem> {
        if let Some(plan) = plan {
            return self.follow(name, rest, &plan);
        }
        match name {
            "list" => self.list(),
            "conflicts" => self.conflicts(),
            "who" => self.who(rest),
            "show" => self.show(rest),
            "find" => self.find(rest),
            "setups" => {
                let setup = self.need_setup()?;
                Ok(map(json!({ "setup": setup.name, "setups": setup.names() })))
            }
            "new" => {
                let made = self.need_setup()?.copy(rest, &self.whole_order()?)?;
                let name = made.name;
                let next = say!("`use {name}` goes on with it", "用 `use {name}` 换过去");
                Ok(map(json!({ "made": name, "next": sentence(next) })))
            }
            "since" => self.since(),
            "changed" => {
                let setup = self.need_setup()?;
                Ok(map(json!({ "setup": setup.name, "changed": setup.written_down() })))
            }
            "asked" => {
                let about = |(number, wish): (u64, Wish)| {
                    let mut about = json!({ "number": number, "by": wish.by, "wants": wish.line });
                    if !wish.runs.is_empty() {
                        about["runs"] = json!(wish.runs);
                        // Enough of it to see whether it is still the same.
                        let print = wish.print.as_deref().and_then(|print| print.get(..12));
                        about["print"] = print.unwrap_or("?").into();
                    }
                    about
                };
                let wishes = self.need_setup()?.wishes().waiting.into_iter();
                Ok(map(json!({ "asked": wishes.map(about).collect::<Vec<_>>() })))
            }
            "agree" | "refuse" => self.decide(rest, name == "agree"),
            "saves" => self.saves(),
            "import" => self.import(rest, false),
            _ => {
                check_name(rest)?;
                let laid = self.laid()?;
                if self.saved.is_some() {
                    let what = say!("a game goes on at present", "现在正接着玩一局");
                    return Err(Problem::new(0, what));
                }
                export(&self.places.game, &laid, &self.found, rest)
            }
        }
    }

    /// Makes a plugin of files in a folder. It is on like any other, or else off in every setup before it is there.
    fn import(&mut self, folder: &str, off: bool) -> Result<Map<String, Value>, Problem> {
        if !Path::new(folder).is_dir() {
            let what = say!("there is no such folder", "没有这个文件夹");
            return Err(Problem::new(0, what).in_file(folder));
        }
        let Some(plugins) = self.places.plugins.last() else {
            let what = say!("there is no folder for plugins", "没有放插件的文件夹");
            return Err(Problem::new(0, what));
        };
        let setup = self.need_setup()?;
        let before = |id: &str| {
            for name in setup.names().iter().filter(|_| off) {
                let own = setup.other(name)?;
                let mut order = self.order_of(Some(&own));
                order.listed.retain(|(own, _)| own != id);
                order.listed.push((id.to_owned(), false));
                own.write_order(&order)?;
            }
            Ok(())
        };
        let mut answer = import(&self.base(), Path::new(folder), plugins, before)?;
        if off {
            let id = answer["plugin"].as_str().unwrap_or_default();
            let next = say!("it is off; `on {id}` switches it on", "它现在关着，用 `on {id}` 打开");
            answer.insert("next".into(), sentence(next));
        }
        self.look_again();
        Ok(answer)
    }

    fn went_now(&self) -> Result<Went, Problem> {
        Ok(Went::now(&self.whole_order()?, &self.found.folders, self.base().path()))
    }

    /// A game of the player starts. Gives what he should know: that the last start did not get as far as the game and
    /// what is different from when one did, or that the module has changed.
    pub fn starts(&mut self) -> Result<Vec<Words>, Problem> {
        let Some(setup) = &self.setup else { return Ok(vec![]) };
        let (is_stuck, went) = (setup.is_stuck(), Went::read(&setup.went_file()));
        setup.write_start(true)?;
        let now = self.went_now()?;
        let since = went.map(|went| went.since(&now)).unwrap_or_default();
        self.starts = Some(now);
        let mut told = vec![];
        if is_stuck {
            told.push(say!("the last start did not get as far as the game", "上次没能进入游戏"));
            let can_go_back = !since.plugins.is_empty();
            told.extend(since.plugins);
            if can_go_back {
                let module = &self.places.module;
                told.push(say!(
                    "back to what worked: openwarband layers --module \"{module}\" back",
                    "恢复成能进的样子：openwarband layers --module \"{module}\" back"
                ));
            }
        }
        told.extend(since.module);
        Ok(told)
    }

    /// The game that [`Self::starts`] has told about is there.
    pub fn got_going(&mut self) -> Result<(), Problem> {
        let (Some(setup), Some(went)) = (&self.setup, self.starts.take()) else { return Ok(()) };
        went.write(&setup.went_file())?;
        setup.write_start(false)
    }

    fn since(&mut self) -> Result<Map<String, Value>, Problem> {
        self.look_again();
        let setup = self.need_setup()?;
        let went = Went::read(&setup.went_file()).ok_or_else(never)?;
        let since = went.since(&self.went_now()?);
        let lines = since.plugins.into_iter().chain(since.module).map(sentence);
        let (lines, got_going) = (lines.collect::<Vec<_>>(), !setup.is_stuck());
        Ok(map(json!({ "last_start_got_going": got_going, "since": lines })))
    }

    fn need_setup(&self) -> Result<&Setup, Problem> {
        self.setup.as_ref().ok_or_else(no_setups)
    }

    /// All plugins that are there, in the order in which they are used, with whether each is on.
    fn whole_order(&self) -> Result<Order, Problem> {
        let order = self.order();
        let (sorted, _) = self.found.sorted(&order, &self.places.module);
        let mut listed: Vec<(String, bool)> = sorted.into_iter().map(|id| (id, true)).collect();
        // Those that are off, cannot be used or are not there stay near where the player has put them.
        for (at, (id, on)) in order.listed.iter().enumerate() {
            if listed.iter().any(|(own, _)| own == id) {
                continue;
            }
            let before = order.listed[..at].iter().rev();
            let place = before
                .filter_map(|(other, _)| listed.iter().position(|(own, _)| own == other))
                .next();
            listed.insert(place.map_or(0, |place| place + 1), (id.clone(), *on));
        }
        for id in self.found.ids() {
            if !listed.iter().any(|(own, _)| own == id) {
                listed.push((id.clone(), order.wants(id)));
            }
        }
        Ok(Order { listed })
    }

    fn list(&mut self) -> Result<Map<String, Value>, Problem> {
        let laid = self.laid()?;
        let order = self.whole_order()?;
        let mut plugins = vec![];
        for (id, on) in &order.listed {
            if !self.found.folders.contains_key(id) || !self.may_use(id) {
                continue;
            }
            let mut about = Map::new();
            about.insert("id".into(), id.clone().into());
            if let Some(plugin) = self.found.plugins.get(id) {
                let manifest = &plugin.manifest;
                about.insert("name".into(), manifest.name.to_string().into());
                if let Some(version) = &manifest.version {
                    about.insert("version".into(), Version::to_string(version).into());
                }
            }
            about.insert("on".into(), (*on).into());
            let own = laid.changes.iter().filter(|change| change.plugin == *id).count();
            if own > 0 {
                about.insert("changes".into(), own.into());
            }
            let layer = laid.folder.layers.list.iter().find(|layer| layer.id == *id);
            if let Some(layer) = layer.filter(|layer| !layer.adds.is_empty()) {
                let adds: Vec<_> = layer.adds.iter().take(MOST_LISTED).collect();
                about.insert("adds".into(), json!(adds));
            }
            if let Some(problem) = laid.refused.get(id).filter(|_| *on) {
                about.insert("left_out".into(), problem.to_string().into());
            }
            let notes =
                laid.notes.iter().filter(|(own, _)| own == id).map(|(_, note)| note.clone());
            let coded = self.found.coded.contains(id).then(|| {
                let note = say!(
                    "its plugin.lua is code, so what it needs shows when the game runs",
                    "它的 plugin.lua 是代码，需要什么要等游戏运行时才知道"
                );
                note.to_string()
            });
            let notes: Vec<_> = notes.chain(coded).collect();
            if !notes.is_empty() {
                about.insert("notes".into(), json!(notes));
            }
            plugins.push(Value::Object(about));
        }
        let mut answer = map(json!({ "module": self.places.module, "plugins": plugins }));
        if let Some(setup) = &self.setup {
            answer.insert("setup".into(), setup.name.clone().into());
        }
        let conflicts = conflicts(&laid.changes).len();
        if conflicts > 0 {
            answer.insert("conflicts".into(), conflicts.into());
        }
        Ok(answer)
    }

    fn conflicts(&mut self) -> Result<Map<String, Value>, Problem> {
        let laid = self.laid()?;
        let all = conflicts(&laid.changes);
        let some = all.iter().take(MOST_LISTED).map(|conflict| {
            let changes: Vec<_> = conflict.changes.iter().map(told).collect();
            json!({ "path": conflict.path, "changes": changes, "counts": conflict.counts })
        });
        let some: Vec<_> = some.collect();
        let mut answer = map(json!({ "conflicts": some }));
        if all.len() > MOST_LISTED {
            answer.insert("more".into(), (all.len() - MOST_LISTED).into());
        }
        Ok(answer)
    }

    /// Where a path leads in the module as it is now.
    fn root<'a>(&mut self, path: &'a str) -> Result<(Tables, Root, &'a str), Problem> {
        let mut tables = self.tables()?;
        match look::root(&mut tables, path)? {
            Some((root, rest)) => Ok((tables, root, rest)),
            None => {
                let hint = look::meant(&mut tables, path);
                let what = say!("nothing is called `{path}`", "没有叫 `{path}` 的东西");
                Err(Problem::new(0, what).hint(hint))
            }
        }
    }

    fn missing(tables: &mut Tables, root: &Root, path: &str, rest: &str) -> Problem {
        let fields = look::fields(tables, root);
        let field = rest.split('.').next().unwrap_or_default();
        let what = say!("there is no `{path}`", "没有 `{path}`");
        Problem::new(0, what).hint(meant(field, fields.iter().map(String::as_str)))
    }

    fn show(&mut self, path: &str) -> Result<Map<String, Value>, Problem> {
        let (mut tables, root, rest) = self.root(path)?;
        match look::at(&mut tables, &root, rest)? {
            Some(value) => {
                self.tables = Some(tables);
                Ok(map(json!({ "path": path, "is": value })))
            }
            None => Err(Self::missing(&mut tables, &root, path, rest)),
        }
    }

    fn who(&mut self, path: &str) -> Result<Map<String, Value>, Problem> {
        let (mut tables, root, rest) = self.root(path)?;
        let now = look::at(&mut tables, &root, rest)?;
        let laid = self.laid()?;
        // Under the name that the changes have it.
        let start = match &root {
            Root::Thing(kind, own) => kind.name(own),
            Root::List(name, ..) => (*name).to_owned(),
            Root::Table(file) | Root::Settings(file) => (*file).to_owned(),
            Root::File(name) => {
                let is_it = |change: &&Change| change.path.eq_ignore_ascii_case(name);
                laid.changes.iter().find(is_it).map_or(name.clone(), |change| change.path.clone())
            }
        };
        let full = if rest.is_empty() { start } else { format!("{start}.{rest}") };
        let changes = laid.changes.iter();
        // What was done to the whole of something was done to all that is in it.
        let touches = |change: &&Change| within(&change.path, &full) || within(&full, &change.path);
        let changes: Vec<_> = changes.filter(touches).collect();
        if now.is_none() && changes.is_empty() {
            return Err(Self::missing(&mut tables, &root, path, rest));
        }
        self.tables = Some(tables);
        let mut steps = vec![];
        // A module that was made out of the original has most of its things under the same names.
        let modules = self.places.game.join("Modules");
        let original =
            (self.places.module != "Native").then(|| Folder::new(modules.join("Native")));
        let original = original.filter(|folder| folder.has("module.ini"));
        for folder in original.into_iter().chain([self.base()]) {
            let by = folder.name();
            if let Some(value) = look::at(&mut Tables::of(folder), &root, rest)? {
                let last = steps.last().and_then(|step: &Value| step.get("value"));
                if last != Some(&Value::from(short(&value))) || by == self.places.module {
                    steps.push(json!({ "module": by, "value": short(&value) }));
                }
            }
        }
        for change in changes.iter().take(MOST_LISTED) {
            let mut step = told(change);
            if change.path != full {
                step.insert("path".into(), change.path.clone().into());
            }
            steps.push(Value::Object(step));
        }
        let mut answer = map(json!({ "path": full, "steps": steps }));
        if changes.len() > MOST_LISTED {
            answer.insert("more".into(), (changes.len() - MOST_LISTED).into());
        }
        match now {
            Some(now) => answer.insert("now".into(), short(&now).into()),
            None => answer.insert("now".into(), Value::Null),
        };
        Ok(answer)
    }

    fn find(&mut self, text: &str) -> Result<Map<String, Value>, Problem> {
        let mut tables = self.tables()?;
        // The language of the player, by the name of its folder in the game.
        let language = match Language::spoken() {
            Language::English => "en",
            Language::Chinese => "cns",
        };
        let words = Translation::open(&tables.folder, language);
        let (found, more) = look::find(&mut tables, &words, text, MOST_FOUND);
        self.tables = Some(tables);
        let found: Vec<_> =
            found.iter().map(|(name, text)| json!({ "name": name, "text": short(text) })).collect();
        let mut answer = map(json!({ "found": found }));
        if more > 0 {
            answer.insert("more".into(), more.into());
        }
        Ok(answer)
    }

    fn known(&self, id: &str) -> Result<(), Problem> {
        let known = self.found.ids();
        if known.clone().any(|own| own == id) {
            return Ok(());
        }
        let what = say!("there is no plugin `{id}`", "没有叫 `{id}` 的插件");
        Err(Problem::new(0, what).hint(meant(id, known.map(String::as_str))))
    }

    /// Does what a command has been planned to do.
    fn follow(
        &mut self,
        name: &str,
        rest: &str,
        plan: &Plan,
    ) -> Result<Map<String, Value>, Problem> {
        if name == "use" {
            plan.setup.switch(rest)?;
            let when = say!("it counts from the next start", "下次启动生效");
            return Ok(map(json!({ "setup": plan.setup.name, "when": sentence(when) })));
        }
        plan.setup.write_order(&plan.order)?;
        (self.laid, self.tables) = (None, None);
        let mut answer = self.list()?;
        let when =
            say!("a game that runs has it from the next start", "正在运行的游戏下次启动生效");
        answer.insert("when".into(), sentence(when));
        let place = |order: &Order, id: &str| order.listed.iter().position(|(own, _)| own == id);
        if let Some((id, other)) = rest.split_once(char::is_whitespace) {
            // What one of them needs counts more than the wish.
            let now = self.whole_order()?;
            let before = |order: &Order| place(order, id) < place(order, other.trim());
            if before(&now) != before(&plan.order) {
                let why = say!(
                    "what these plugins say about each other keeps them in this order",
                    "这两个插件的清单写明了先后，只能是现在这个次序"
                );
                answer.insert("but".into(), sentence(why));
            }
        }
        Ok(answer)
    }

    /// The order with a plugin on or off.
    fn switched(&self, id: &str, on: bool) -> Result<Order, Problem> {
        self.known(id)?;
        let mut order = self.whole_order()?;
        for (own, is_on) in &mut order.listed {
            if own == id {
                *is_on = on;
            }
        }
        Ok(order)
    }

    /// The order with a plugin right before or behind another one.
    fn moved(&self, id: &str, other: &str, before: bool) -> Result<Order, Problem> {
        self.known(id)?;
        self.known(other)?;
        if id == other {
            let what = say!("these are the same", "这是同一个");
            return Err(Problem::new(0, what));
        }
        let mut order = self.whole_order()?;
        let place = |order: &Order, id: &str| {
            order.listed.iter().position(|(own, _)| own == id).expect("all of them are listed")
        };
        let own = order.listed.remove(place(&order, id));
        let at = place(&order, other) + usize::from(!before);
        order.listed.insert(at, own);
        Ok(order)
    }

    fn saves(&mut self) -> Result<Map<String, Value>, Problem> {
        let setup = self.need_setup()?.clone();
        let now = self.laid()?.folder.layers.clone();
        let saves = setup.saves().into_iter().map(|name| {
            let layers =
                setup.read_save(&name).and_then(|bytes| openwarband_script::layers_of(&bytes));
            match layers {
                Ok(saved) => {
                    let plugins: Vec<_> = saved
                        .list
                        .iter()
                        .map(|layer| json!({ "id": layer.id, "version": layer.version }))
                        .collect();
                    let different: Vec<_> =
                        compare(&saved, &now).iter().map(Words::to_string).collect();
                    json!({ "name": name, "plugins": plugins, "different": different })
                }
                Err(problem) => json!({ "name": name, "wrong": problem.to_string() }),
            }
        });
        let saves: Vec<_> = saves.collect();
        Ok(map(json!({ "setup": setup.name, "saves": saves })))
    }
}

fn never() -> Problem {
    Problem::new(0, say!("no game has got going with this setup yet", "这套配置还没有进过游戏"))
}

fn no_setups() -> Problem {
    let what = say!("there is no folder for setups", "没有存放配置的文件夹");
    Problem::new(0, what)
}
