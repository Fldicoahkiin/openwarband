//! The module that is played: its operations, scripts, registers and variables.

use crate::{Access, Done, Failure, list, number, object, words};
use openwarband_layers::{Desk, Who};
use openwarband_mission::{About, RULES};
use openwarband_play::{Handle, Play, Reading};
use openwarband_script::{Aim, DEEDS, Decider, Handed, Machine, Seen, operations};
use openwarband_table::meant;
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};

/// Operations and scripts that are listed at once.
const MOST_FOUND: usize = 60;

const MOST_HOURS: f64 = 72.0;

/// Parties that are listed at once.
const MOST_NEAR: usize = 40;

fn bad(why: Words, help: Words) -> Failure {
    Failure::new("bad_argument", why, help)
}

/// A screen as somebody reads it who does not see it.
fn told_of(reading: &Reading) -> Value {
    let handle = |handle: &Handle| {
        let mut told = Map::new();
        let texts = [("press", &handle.name), ("text", &handle.text), ("beside", &handle.beside)];
        for (name, text) in texts {
            if !text.is_empty() {
                // What is written into has a name of its own.
                let name = if handle.kind == "field" && name == "press" { "write" } else { name };
                told.insert(name.into(), text.clone().into());
            }
        }
        if handle.kind != "button" {
            told.insert("kind".into(), handle.kind.into());
        }
        if ["check", "choice", "number"].contains(&handle.kind) {
            told.insert("value".into(), json!(handle.value));
        }
        if !handle.items.is_empty() {
            told.insert("items".into(), json!(handle.items));
        }
        if handle.line > 1 {
            told.insert("line".into(), json!(handle.line));
        }
        if !handle.is_on {
            told.insert("off".into(), json!(true));
        }
        Value::Object(told)
    };
    let buttons: Vec<Value> = reading.handles.iter().map(handle).collect();
    json!({ "name": reading.name, "texts": reading.texts, "buttons": buttons })
}

fn no_module() -> Failure {
    Failure::new(
        "no_module",
        say!("no module is being played", "现在没有载入模组"),
        say!("start the game with --campaign and --game", "启动时加上 --campaign 和 --game"),
    )
}

/// The numbers and texts of a list.
fn values(arguments: &Map<String, Value>) -> Result<Vec<Handed>, Failure> {
    let values = arguments.get("values").and_then(Value::as_array).into_iter().flatten();
    let handed = values.map(|value| match value {
        Value::String(text) => Ok(Handed::Text(text.clone())),
        value => value.as_i64().map(Handed::Number).ok_or_else(|| {
            bad(
                say!("scripts only know whole numbers, not {value}", "脚本只认整数，不认 {value}"),
                say!(
                    "multiply it by the fixed point multiplier, which is mostly 100",
                    "先乘上 fixed point multiplier，通常是 100"
                ),
            )
        }),
    });
    handed.collect()
}

/// What the engine decides in a mission, and who decides it now.
pub fn rules(play: &Play, language: Language) -> Done {
    let world = play.plugins.world();
    let Some(module) = &world.module else { return Err(no_module()) };
    let told = |values: &[openwarband_mission::Value]| -> Vec<Value> {
        let value = |own: &openwarband_mission::Value| json!({ "name": own.name, "says": (own.says)().pick(language) });
        values.iter().map(value).collect()
    };
    let by = |decider: Decider| match decider {
        Decider::Engine => "engine".to_owned(),
        Decider::Script(name) => format!("script_{name}"),
        Decider::Plugin(id) => id,
    };
    let rule = |about: &About| {
        let deciders = module.machine.deciders(about.rule);
        json!({
            "name": about.name,
            "says": (about.says)().pick(language),
            "takes": told(about.takes),
            "gives": told(about.gives),
            "by": deciders.into_iter().map(by).collect::<Vec<_>>(),
        })
    };
    let rules: Vec<Value> = RULES.iter().map(rule).collect();
    Ok(object(json!({ "module": module.name, "rules": rules })))
}

/// A register or a global variable by its name.
fn shown(machine: &Machine, name: &str) -> Result<Value, Failure> {
    let state = &machine.state;
    let register = |start: &str| name.strip_prefix(start)?.parse::<usize>().ok();
    let found = if let Some(at) = register("reg") {
        state.registers.get(at).map(|number| json!(number))
    } else if let Some(at) = register("s") {
        state.strings.get(at).map(|text| json!(text))
    } else {
        let names = &machine.data().names.globals;
        let wanted = name.strip_prefix('$').unwrap_or(name);
        let place = names.iter().position(|known| known == wanted);
        place.map(|at| json!(state.globals.get(at).copied().unwrap_or(0)))
    };
    found.ok_or_else(|| {
        let names = machine.data().names.globals.iter().map(String::as_str);
        let hint = meant(name.trim_start_matches('$'), names);
        bad(
            say!(
                "there is no register or global variable {name}. {hint}",
                "没有叫 {name} 的寄存器或全局变量。{hint}"
            ),
            say!(
                "write it like `reg0`, `s1` or `$g_talk_troop`",
                "写成 `reg0`、`s1` 或 `$g_talk_troop` 这样"
            ),
        )
    })
}

/// What the player has in front of him.
fn shown_now(machine: &Machine) -> Map<String, Value> {
    let shown = &machine.state.campaign.shown;
    let name = |list: &[String], number: i64| {
        usize::try_from(number).ok().and_then(|at| list.get(at).cloned())
    };
    let names = &machine.data().names;
    // What a window or a presentation lies over is not seen.
    if let Some(talk) = shown.talk.as_ref().filter(|_| machine.is_talk_seen()) {
        let answers: Vec<_> = talk.answers.iter().map(|answer| &answer.text).collect();
        return object(json!({ "talk": {
            "with": name(&names.troops, talk.with.troop),
            "speaker": name(&names.troops, talk.speaker.troop),
            "text": talk.text,
            "answers": answers,
        }}));
    }
    let menu = shown.menu.as_ref().filter(|_| machine.is_menu_seen());
    let Some(menu) = menu else { return Map::new() };
    let choices: Vec<_> = menu.choices.iter().map(|choice| &choice.text).collect();
    let id = usize::try_from(menu.number).ok().and_then(|at| names.menus.get(at));
    object(json!({ "menu": { "id": id, "text": menu.text, "choices": choices } }))
}

/// Where the player is to go: a party by its name or number, or a place.
fn aim(machine: &Machine, text: &str) -> Result<Aim, Failure> {
    let numbers: Option<Vec<f32>> = (text.split([',', ' ']).filter(|word| !word.is_empty()))
        .map(|word| word.parse().ok().filter(|number: &f32| number.is_finite()))
        .collect();
    if let Some([x, y]) = numbers.as_deref() {
        return Ok(Aim::Place([*x, *y]));
    }
    let names = &machine.data().names.parties;
    let named = names.iter().position(|name| name == text).map(|at| at as i64);
    let party = named.or_else(|| text.parse().ok());
    // The player cannot go to himself.
    let is_there = |party: &i64| {
        *party != machine.state.campaign.main_party
            && machine.state.campaign.party(*party).is_some_and(|party| party.is_enabled())
    };
    party.filter(is_there).map(Aim::Party).ok_or_else(|| {
        let hint = meant(text, names.iter().map(String::as_str));
        bad(
            say!("there is no party {text} on the map. {hint}", "大地图上没有 {text} 这支队伍。{hint}"),
            say!(
                "write a name such as `p_town_6`, a number, or a place such as `12.5 -40`; `near` lists parties",
                "写 `p_town_6` 这样的名称、编号，或者 `12.5 -40` 这样的位置；用 `near` 可以列出队伍"
            ),
        )
    })
}

/// The map as the player sees it, with the parties that are not further away than that.
fn map(machine: &mut Machine, near: Option<f64>) -> Value {
    let round = |number: f32| (f64::from(number) * 100.0).round() / 100.0;
    let speed = round(machine.speed_of(machine.state.campaign.main_party));
    let machine = &*machine;
    let campaign = &machine.state.campaign;
    let Some(player) = campaign.main() else { return Value::Null };
    let [x, y, _] = player.place;
    let mut told = object(json!({
        "place": [round(x), round(y)],
        "hour": (machine.hour_of_day() * 100.0).floor() / 100.0,
        "night": machine.is_night(),
        "speed": speed,
    }));
    if let Some(near) = near {
        let far = |seen: &Seen| (seen.place.place[0] - x).hypot(seen.place.place[1] - y);
        let mut seen: Vec<_> = (machine.seen().filter(|seen| seen.number != campaign.main_party))
            .map(|seen| (far(&seen), seen))
            .filter(|(far, _)| f64::from(*far) <= near)
            .collect();
        seen.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let names = &machine.data().names.parties;
        let about = |(far, seen): &(f32, Seen)| {
            let id = usize::try_from(seen.number).ok().and_then(|at| names.get(at));
            let faction = campaign.party(seen.number).map_or(0, |party| party.faction);
            json!({
                "party": id.map_or_else(|| json!(seen.number), |id| json!(id)),
                "name": seen.name,
                "far": round(*far),
                "people": seen.people,
                "relation": campaign.relation(player.faction, faction),
            })
        };
        told.insert("parties".into(), seen.iter().take(MOST_NEAR).map(about).collect());
    }
    Value::Object(told)
}

/// Takes a choice of the menu, or answers in the talk. Without answers, any number goes on.
fn choose(machine: &mut Machine, choice: f64) -> Result<(), Failure> {
    let choice = choice as usize;
    let (sees_talk, sees_menu) = (machine.is_talk_seen(), machine.is_menu_seen());
    let shown = &machine.state.campaign.shown;
    let talk = shown.talk.as_ref().filter(|_| sees_talk);
    let menu = shown.menu.as_ref().filter(|_| sees_menu);
    let answers = talk.map(|talk| talk.answers.len());
    let count = answers.or(menu.map(|menu| menu.choices.len()));
    let done = match answers {
        Some(0) => machine.proceed(),
        Some(_) => choice > 0 && machine.answer(choice - 1),
        None => choice > 0 && sees_menu && machine.choose(choice - 1),
    };
    if done {
        return Ok(());
    }
    Err(match count {
        Some(_) if machine.is_menu_stuck() => Failure::new(
            "menu_stands_still",
            say!(
                "a script has asked this menu for something that no menu opens, so it does not answer any more",
                "脚本要这个菜单打开一种菜单打不开的窗口，所以菜单不再响应"
            ),
            say!("call `jump_to_menu`, or load a saved game", "调用 `jump_to_menu`，或者读取存档"),
        ),
        Some(count) => bad(
            say!("there is no choice {choice}", "没有第 {choice} 个选项"),
            say!("they are counted from 1 to {count}", "选项从 1 数到 {count}"),
        ),
        None => Failure::new(
            "nothing_to_choose",
            say!("no menu and no talk is open", "现在没有打开的菜单和对话"),
            say!("let hours pass, or call an operation", "让时间过去，或者调用操作"),
        ),
    })
}

/// Before the names of [`DEEDS`].
const MANAGE: &str = "manage.";

fn find_helps() -> Words {
    say!("`find` lists operations and what they take", "用 `find` 可以查操作和它的参数")
}

/// Does something that the player can decide.
fn manage(machine: &mut Machine, name: &str, given: &[Handed]) -> Done {
    let number = |value: &Handed| match value {
        Handed::Number(number) => Ok(*number),
        Handed::Text(text) => {
            Err(bad(say!("`{text}` is no number", "`{text}` 不是数"), find_helps()))
        }
    };
    let numbers = given.iter().map(number).collect::<Result<Vec<_>, _>>()?;
    let done = machine.manage(name, &numbers).map_err(|why| bad(why, find_helps()))?;
    Ok(object(json!({ "holds": true, "stored": [done] })))
}

/// Carries out an operation or a script.
fn call(machine: &mut Machine, name: &str, mut given: Vec<Handed>) -> Done {
    let name = if name.starts_with("script_") {
        given.insert(0, Handed::Text(name.to_owned()));
        "call_script"
    } else {
        name
    };
    let called = machine.call(name, &given).map_err(|why| bad(why, find_helps()))?;
    let mut told = object(json!({ "holds": called.holds }));
    if !called.values.is_empty() {
        told.insert("stored".into(), json!(called.values));
    }
    Ok(told)
}

/// Operations and scripts with this in their name.
fn find(machine: &Machine, part: &str) -> Map<String, Value> {
    let wanted = part.strip_prefix("script_").unwrap_or(part);
    let found = operations().iter().filter(|operation| operation.name.contains(part));
    let found: Map<_, _> = found
        .take(MOST_FOUND)
        .map(|operation| {
            let takes: Vec<_> = (operation.takes.iter())
                .map(|taken| {
                    let (stored, optional) = (taken.written, taken.optional);
                    let mark = |on, mark| if on { mark } else { "" };
                    format!("{}{}{}", mark(stored, "="), taken.name, mark(optional, "?"))
                })
                .collect();
            let missing =
                if machine.can(operation.code) { "" } else { " (the engine does not have it yet)" };
            (operation.name.to_owned(), format!("{}{missing}", takes.join(", ")).into())
        })
        .collect();
    let scripts = machine.program().scripts().filter(|name| name.contains(wanted));
    let scripts: Vec<_> = scripts.take(MOST_FOUND).map(|name| format!("script_{name}")).collect();
    let deeds = DEEDS.iter().map(|deed| (format!("{MANAGE}{}", deed.name), deed.takes.join(", ")));
    let deeds: Map<_, _> =
        deeds.filter(|(name, _)| name.contains(part)).map(|(n, takes)| (n, takes.into())).collect();
    object(json!({ "operations": found, "scripts": scripts, "manage": deeds }))
}

/// What lies over the module, by the same commands as on the command line.
pub fn layers(play: &mut Play, arguments: &Map<String, Value>, access: Access) -> Done {
    let mut world = play.plugins.world_mut();
    let Some(desk) = &mut world.desk else { return Err(no_module()) };
    let who = Who::Agent { exports: access == Access::Editor };
    let line = words(arguments, "line").unwrap_or("list");
    desk.ask(line, &who).map_err(|problem| {
        let help = match problem.hint.is_empty() {
            true => say!("`list` is a good start", "先用 `list` 看看"),
            false => Words::same(&problem.hint),
        };
        let what = openwarband_table::Problem { hint: String::new(), ..problem };
        bad(Words::same(what), help)
    })
}

pub fn ask(play: &mut Play, arguments: &Map<String, Value>, language: Language) -> Done {
    let mut world = play.plugins.world_mut();
    let world = &mut *world;
    let Some(module) = &mut world.module else {
        return Err(no_module());
    };
    let mut told = object(json!({ "module": module.name }));
    if let Some(part) = words(arguments, "find") {
        told.extend(find(&module.machine, part));
    }
    // What was said before belongs to the log.
    module.told();
    if let Some(name) = words(arguments, "call") {
        let given = values(arguments)?;
        told.extend(match name.strip_prefix(MANAGE) {
            Some(name) => manage(&mut module.machine, name, &given)?,
            None => call(&mut module.machine, name, given)?,
        });
    }
    let reads =
        || say!("`screen` in the answer says what is there", "回答里的 `screen` 写着上面有什么");
    if let Some(fields) = arguments.get("write").and_then(Value::as_object) {
        for (field, text) in fields {
            let text = text.as_str().map_or_else(|| text.to_string(), str::to_owned);
            module.write_on_screen(field, &text).map_err(|why| bad(why, reads()))?;
        }
    }
    let presses = words(arguments, "press");
    if let Some(what) = presses {
        let line = number(arguments, "line").map_or(1, |line| line as usize);
        let pressed = module.press_on_screen(what, line, number(arguments, "value"));
        pressed.map_err(|why| bad(why, reads()))?;
    }
    if let Some(choice) = number(arguments, "choose") {
        choose(&mut module.machine, choice)?;
        module.settle();
    }
    let aim = words(arguments, "go").map(|text| aim(&module.machine, text)).transpose()?;
    if aim.is_some() {
        module.machine.send(aim);
    }
    if let Some(hours) = number(arguments, "hours").or(aim.map(|_| MOST_HOURS)) {
        let hours = module.machine.travel(hours.min(MOST_HOURS));
        told.insert("hours".into(), json!(hours));
    }
    module.look_again();
    let near = number(arguments, "near");
    if aim.is_some() || near.is_some() {
        told.insert("map".into(), map(&mut module.machine, near));
    }
    told.extend(shown_now(&module.machine));
    // The bar below the map is always there, and menus and talks have been told already.
    let asks = presses.is_some() || arguments.contains_key("write");
    let reading = module
        .reading()
        .filter(|reading| asks || !["map", "menu", "talk"].contains(&reading.name.as_str()));
    if let Some(reading) = reading {
        told.insert("screen".into(), told_of(&reading));
    }
    let mistakes = module.machine.new_mistakes();
    let said = module.told();
    if !said.is_empty() {
        told.insert("said".into(), json!(said));
    }
    if !mistakes.is_empty() {
        let mistakes: Vec<_> =
            mistakes.iter().map(|mistake| mistake.said().pick(language).to_owned()).collect();
        told.insert("mistakes".into(), json!(mistakes));
    }
    if let Some(names) = list(arguments, "show") {
        let shown =
            names.iter().map(|name| Ok(((*name).to_owned(), shown(&module.machine, name)?)));
        told.insert("shown".into(), Value::Object(shown.collect::<Result<_, Failure>>()?));
    }
    if let Some(name) = words(arguments, "save") {
        if module.machine.dealing().is_some() {
            return Err(bad(
                say!(
                    "a window is open in which something changes hands",
                    "有一个正在交换东西的窗口还开着"
                ),
                say!("close it first: press `done`", "先关掉它：按 `done`"),
            ));
        }
        let setup = world.desk.as_ref().and_then(Desk::setup).ok_or_else(|| {
            bad(
                say!("there is no setup to keep it in", "没有可以存放的配置"),
                say!("start the game with --module", "启动时加上 --module"),
            )
        })?;
        // The player's own games are not for an agent to save over.
        let campaign = &module.machine.state.campaign;
        let title = campaign.troops.first().map(|player| player.name.clone());
        // What the player reads in the list of his games.
        let first = json!({ "title": title.unwrap_or_default(), "hours": campaign.hours });
        let mut file = format!("{first}\n").into_bytes();
        file.append(&mut module.machine.save());
        let kept = setup.write_new_save(name, &file);
        kept.map_err(|problem| {
            let what = openwarband_table::Problem { hint: String::new(), ..problem };
            bad(Words::same(what), say!("take another name", "换一个名称"))
        })?;
        told.insert("saved".into(), name.into());
    }
    if told.contains_key("hours") {
        world.look_at_party();
    }
    Ok(told)
}
