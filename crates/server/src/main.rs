//! A server without a window for games that several people play.

use anyhow::{Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser, ValueEnum};
use openwarband_play::{Language, Ticks};
use openwarband_server::{House, Setup};
use openwarband_version::VERSION;
use openwarband_words::arguments;
use std::{
    fs,
    io::{BufRead, stdin},
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, ValueEnum)]
enum Speech {
    En,
    Zh,
}

impl From<Speech> for Language {
    fn from(speech: Speech) -> Self {
        match speech {
            Speech::En => Self::English,
            Speech::Zh => Self::Chinese,
        }
    }
}

/// The help in Chinese, by the names of the arguments.
const ABOUT: &str =
    "让别人联机玩游戏的一个模组。先从文件读命令，再从输入读，每行一条，用 help 看有哪些命令。";
const CHINESE: &[(&str, &str)] = &[
    ("game", "游戏的文件夹，里面有 CommonRes 和 Modules"),
    ("module", "要玩的模组"),
    ("commands", "开始时执行的命令文件，例如 set_mission 和 start"),
    ("folder", "服务器保存密钥、玩家名册和禁止名单的文件夹"),
    ("address", "玩家连接的地址"),
    ("port", "端口。这里和文件里的 set_port 都没写时是 7340"),
    ("plugins", "插件所在的文件夹"),
    ("language", "消息的语言，不写时跟随系统"),
];

/// Lets others play a module of the game with each other.
///
/// It reads commands from a file and then from its input, a line for each. `help` lists them.
#[derive(Parser)]
#[command(name = "openwarband-server", version = VERSION)]
struct Arguments {
    /// The folder of the game, with `CommonRes` and `Modules`.
    #[arg(long, env = "OPENWARBAND_GAME")]
    game: PathBuf,
    /// The module that is played.
    #[arg(long, short, default_value = "Native")]
    module: String,
    /// A file with commands that are run at the beginning, such as `set_mission` and `start`.
    #[arg(long, short = 'r', value_name = "FILE")]
    commands: Option<PathBuf>,
    /// Where the server keeps its key, its players and its bans.
    #[arg(long, default_value = "server")]
    folder: PathBuf,
    /// The address that guests reach it at.
    #[arg(long, default_value_t = IpAddr::V4(Ipv4Addr::UNSPECIFIED))]
    address: IpAddr,
    /// The port, which is 7340 if neither this nor `set_port` in the file says anything else.
    #[arg(long)]
    port: Option<u16>,
    /// Folders with plugins.
    #[arg(long)]
    plugins: Vec<PathBuf>,
    /// The language of messages. That of the system if left out.
    #[arg(long)]
    language: Option<Speech>,
}

/// The port that a file of commands wants. It has to be known before the server is there.
fn port_in(lines: &[String]) -> Option<u16> {
    lines.iter().rev().find_map(|line| line.trim().strip_prefix("set_port ")?.trim().parse().ok())
}

/// Lines of the input, which a thread of its own waits for.
fn typed() -> Receiver<String> {
    let (to, from) = channel();
    thread::spawn(move || {
        for line in stdin().lock().lines().map_while(Result::ok) {
            if to.send(line).is_err() {
                return;
            }
        }
    });
    from
}

/// Steps that are made up for if one has taken too long. Behind that, time stands still for a moment.
const MOST_BEHIND: Duration = Duration::from_millis(250);

fn main() -> Result<()> {
    let language = arguments::language(std::env::args_os());
    language.speak();
    let command = match language {
        Language::English => Arguments::command(),
        Language::Chinese => arguments::in_chinese(Arguments::command(), ABOUT, CHINESE),
    };
    let arguments = Arguments::from_arg_matches(&command.get_matches())?;
    let language = arguments.language.map_or(language, Language::from);
    let lines: Vec<String> = match &arguments.commands {
        Some(path) => {
            let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
            text.lines().map(str::to_owned).collect()
        }
        None => vec![],
    };
    let port = arguments.port.or_else(|| port_in(&lines)).unwrap_or(openwarband_play::net::PORT);
    let mut house = House::open(Setup {
        game: arguments.game,
        module: arguments.module,
        keeps: arguments.folder,
        address: Some((arguments.address, port).into()),
        plugins: arguments.plugins,
        language,
    })?;
    if let Some(address) = house.address() {
        println!("{address}");
    }
    let run = |house: &mut House, line: &str| match house.command(line, language) {
        Ok(said) if said.is_empty() => {}
        Ok(said) => println!("{said}"),
        Err(why) => eprintln!("{line}: {why}"),
    };
    lines.iter().for_each(|line| run(&mut house, line));
    let typed = typed();
    let step = Duration::from_secs_f64(Ticks::STEP.seconds());
    let mut due = Instant::now();
    while !house.quits() {
        typed.try_iter().for_each(|line| run(&mut house, &line));
        house.step().iter().for_each(|line| println!("{line}"));
        due += step;
        let now = Instant::now();
        match due.checked_duration_since(now) {
            Some(early) => thread::sleep(early),
            None if now - due > MOST_BEHIND => due = now,
            None => {}
        }
    }
    Ok(())
}
