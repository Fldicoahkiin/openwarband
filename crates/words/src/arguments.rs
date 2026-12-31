//! The arguments of programs that are started from a command line, and the help about them.
//!
//! The English texts are those that `clap` finds beside the arguments. A program gives the Chinese ones
//! as a list.

use crate::{Language, Words, say};
use clap::{Arg, ArgAction, Command};
use std::{ffi::OsString, fs::File, io::Read, path::Path};

/// Bytes of a file with arguments.
const LONGEST: u64 = 1 << 16;
const FILE: &str = "arguments";

/// What the argument does that [`from_files`] takes, in Chinese.
pub const FILE_IN_CHINESE: (&str, &str) =
    (FILE, "再从这个文件读参数，一行一个，不加引号。给启动游戏的程序用");

/// The commands in the pages of this repository that start a program, for its tests: each with its arguments, without
/// remarks and without what a shell does with the answer. `within` is a folder of the repository.
pub fn in_pages(within: &str, program: &str) -> Vec<Vec<String>> {
    let is_root = |folder: &&Path| folder.join("docs/zh-CN").is_dir();
    let root = Path::new(within).ancestors().find(is_root).expect("it is in the repository");
    let pages = [root.to_owned(), root.join("docs"), root.join("docs/zh-CN")].into_iter();
    let pages = pages.flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten());
    let pages = pages.map(|entry| entry.path());
    let from_source = match program {
        "openwarband" => "cargo run --release -- ".to_owned(),
        program => format!("cargo run --release --bin {program} -- "),
    };
    let mut found = vec![];
    for page in pages.filter(|path| path.extension().is_some_and(|ending| ending == "md")) {
        let text = std::fs::read_to_string(&page).unwrap_or_default().replace('\r', "");
        for block in text.split("```sh\n").skip(1).filter_map(|rest| rest.split("```").next()) {
            for line in block.lines() {
                let own = line.strip_prefix(&*from_source);
                let own = own.or_else(|| line.strip_prefix(program)?.strip_prefix(' '));
                let Some(line) = own else { continue };
                // What a reader fills in.
                let line =
                    line.replace("<游戏文件夹>", "GAME").replace("<folder of the game>", "GAME");
                let mut words = vec![program.to_owned(), String::new()];
                let mut is_quoted = false;
                for letter in line.chars() {
                    match letter {
                        '"' => is_quoted = !is_quoted,
                        ' ' if !is_quoted => words.push(String::new()),
                        _ => words.last_mut().expect("there is one").push(letter),
                    }
                }
                let end = words.iter().position(|word| word == "#" || word == ">");
                words.truncate(end.unwrap_or(words.len()));
                words.retain(|word| !word.is_empty());
                if !found.contains(&words) {
                    found.push(words);
                }
            }
        }
    }
    found
}

/// Tells the help about the argument that [`from_files`] takes.
pub fn with_file(command: Command) -> Command {
    let help = "Takes more arguments from this file, one in each line and without quotes. For programs that start the game";
    command.arg(Arg::new(FILE).long(FILE).value_name("FILE").global(true).help(help))
}

/// Puts the lines of a file in the place of `--arguments FILE`.
pub fn from_files(arguments: impl IntoIterator<Item = OsString>) -> Result<Vec<OsString>, Words> {
    let (mut all, mut arguments) = (vec![], arguments.into_iter());
    while let Some(argument) = arguments.next() {
        let file = match argument.to_str().and_then(|text| text.strip_prefix("--arguments")) {
            Some("") => arguments.next(),
            Some(text) => text.strip_prefix('=').map(OsString::from),
            None => None,
        };
        match file {
            Some(file) => all.extend(lines(Path::new(&file))?),
            None => all.push(argument),
        }
    }
    Ok(all)
}

fn lines(file: &Path) -> Result<Vec<OsString>, Words> {
    let shown = file.display();
    let mut text = String::new();
    let read = File::open(file).and_then(|file| file.take(LONGEST + 1).read_to_string(&mut text));
    read.map_err(|error| say!("{shown} cannot be read: {error}", "读不了 {shown}：{error}"))?;
    if text.len() as u64 > LONGEST {
        return Err(say!("{shown} is too long", "{shown} 太长"));
    }
    let lines = text.trim_start_matches('\u{feff}').lines().filter(|line| !line.is_empty());
    Ok(lines.map(OsString::from).collect())
}

/// The language of a program: that of `--language` if it is there, or else that of the system.
pub fn language(arguments: impl IntoIterator<Item = OsString>) -> Language {
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let Some(argument) = argument.to_str() else { continue };
        if argument == "--language" {
            return arguments
                .next()
                .and_then(|name| name.to_str().map(Language::named))
                .unwrap_or_default();
        }
        if let Some(name) = argument.strip_prefix("--language=") {
            return Language::named(name);
        }
    }
    Language::of_the_system()
}

/// The arguments that have no Chinese text, so that a test can ask for them.
pub fn untranslated<'a>(command: &'a Command, texts: &[(&str, &str)]) -> Vec<&'a str> {
    let ids = command.get_arguments().map(|argument| argument.get_id().as_str());
    ids.filter(|id| !texts.iter().any(|(known, _)| known == id)).collect()
}

/// Puts Chinese texts in place of the English ones. `texts` has the name of each argument with what it
/// does, and `about` what the program does.
pub fn in_chinese(
    command: Command,
    about: &'static str,
    texts: &'static [(&str, &str)],
) -> Command {
    let usage = command.clone().render_usage().to_string();
    let usage = usage.trim_start_matches("Usage: ").replace("[OPTIONS]", "[选项]");
    let usage = usage.replace("[COMMAND]", "[命令]").replace("<COMMAND>", "<命令>");
    let mut command = command
        .about(about)
        .long_about(about)
        .override_usage(usage)
        .help_template("{about}\n\n用法：{usage}\n\n{all-args}")
        .subcommand_help_heading("命令")
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .arg(Arg::new("help").short('h').long("help").action(ArgAction::Help).help("显示这份说明"));
    if command.get_version().is_some() {
        let version = Arg::new("version").short('V').long("version");
        command = command
            .disable_version_flag(true)
            .arg(version.action(ArgAction::Version).help("显示版本和编译它的提交"));
    }
    let ids: Vec<String> = command.get_arguments().map(|a| a.get_id().to_string()).collect();
    for id in ids {
        let text = texts.iter().find(|(known, _)| *known == id).map(|(_, text)| *text);
        command = command.mut_arg(id, |argument| {
            let heading = if argument.is_positional() { "参数" } else { "选项" };
            let argument = argument.help_heading(heading);
            let Some(text) = text else { return argument };
            let values = argument.get_possible_values();
            let named: Vec<&str> =
                values.iter().map(clap::builder::PossibleValue::get_name).collect();
            let default: Vec<_> =
                argument.get_default_values().iter().map(|value| value.to_string_lossy()).collect();
            let mut more = vec![];
            // A flag has the values true and false, and nobody writes them.
            if argument.get_action().takes_values() {
                if !named.is_empty() {
                    more.push(format!("可以是 {}", named.join("、")));
                }
                if !default.is_empty() {
                    more.push(format!("不写是 {}", default.join(" ")));
                }
            }
            let text = match more.is_empty() {
                true => text.to_owned(),
                false => format!("{text}（{}）", more.join("；")),
            };
            let argument = argument.help(text.clone()).long_help(text);
            match argument.get_action().takes_values() {
                true => argument.hide_default_value(true).hide_possible_values(true).hide_env(true),
                false => argument,
            }
        });
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(arguments: &[&str]) -> Language {
        language(arguments.iter().map(OsString::from))
    }

    #[test]
    fn the_language_can_be_said_in_two_ways() {
        assert_eq!(asked(&["openwarband", "--language", "zh"]), Language::Chinese);
        assert_eq!(asked(&["openwarband", "--language=en", "--language", "zh"]), Language::English);
    }

    #[test]
    fn a_file_stands_for_its_lines() {
        let file =
            std::env::temp_dir().join(format!("openwarband-arguments-{}.txt", std::process::id()));
        std::fs::write(&file, "\u{feff}--module\r\nProphesy of Pendor\r\n\r\n--arguments\r\n")
            .unwrap();
        let path = file.to_str().unwrap();
        let read = |arguments: &[&str]| from_files(arguments.iter().map(OsString::from));
        let all = ["game", "--module", "Prophesy of Pendor", "--arguments", "list"];
        assert_eq!(read(&["game", "--arguments", path, "list"]).unwrap(), all);
        assert_eq!(read(&["game", &format!("--arguments={path}"), "list"]).unwrap(), all);
        std::fs::remove_file(&file).unwrap();
        let told = read(&["game", "--arguments", path]).unwrap_err();
        assert!(told.to_string().contains(path), "{told}");
        // Without a file, clap says what is wrong.
        assert_eq!(read(&["game", "--arguments"]).unwrap(), ["game", "--arguments"]);
    }

    #[test]
    fn a_help_in_chinese_has_every_argument_with_its_values() {
        let size =
            Arg::new("size").long("size").default_value("small").value_parser(["small", "large"]);
        let command = Command::new("try").version("1").arg(size.help("How large"));
        let command = command.arg(Arg::new("plain").long("plain").action(ArgAction::SetTrue));
        let texts: &[(&str, &str)] = &[("size", "有多大")];
        assert_eq!(untranslated(&command, texts), ["plain"]);
        let help = in_chinese(command, "试一试", texts).render_help().to_string();
        for part in [
            "试一试",
            "用法：try [选项]",
            "有多大（可以是 small、large；不写是 small）",
            "显示这份说明",
        ] {
            assert!(help.contains(part), "{part} is not in:\n{help}");
        }
        assert!(!help.contains("How large") && !help.contains("Options"), "{help}");
    }
}
