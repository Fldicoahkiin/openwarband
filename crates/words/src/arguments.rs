//! The help of programs that are started from a command line.
//!
//! The English texts are those that `clap` finds beside the arguments. A program gives the Chinese ones
//! as a list.

use crate::Language;
use clap::{Arg, ArgAction, Command};
use std::ffi::OsString;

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
