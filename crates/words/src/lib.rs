//! Texts for people, in English and in Chinese.
//!
//! A text is written in both languages where it arises, and carries both until somebody reads it:
//!
//! ```
//! use openwarband_words::{Language, say};
//!
//! let (name, count) = ("spr_barrel", 3);
//! let text = say!("{name} is there {count} times", "{name} 出现了 {count} 次");
//! assert_eq!(text.to_string(), "spr_barrel is there 3 times");
//! assert_eq!(text.pick(Language::Chinese), "spr_barrel 出现了 3 次");
//! ```
//!
//! Whoever knows its reader picks the language with [`Words::pick`]. Everybody else prints it, and
//! gets the language of the program, see [`Language::speak`].
//!
//! An error holds its text in this way. One that is put into another text is named, and appears in the
//! language of the text around it:
//!
//! ```
//! use openwarband_words::{Words, say};
//!
//! fn count(text: &str) -> Result<u32, Words> {
//!     text.parse().map_err(|_| say!("{text} is no number", "{text} 不是数字"))
//! }
//!
//! let (line, why) = (3, count("many").unwrap_err());
//! let told = say!("line {line}: {why}", "第 {line} 行：{why}", why = why);
//! assert_eq!(told.en, "line 3: many is no number");
//! assert_eq!(told.zh, "第 3 行：many 不是数字");
//! ```

#[cfg(feature = "clap")]
pub mod arguments;

use std::{
    error::Error,
    fmt,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    English,
    Chinese,
}

static CHINESE: AtomicBool = AtomicBool::new(false);

impl Language {
    /// Speaks this language from now on, wherever nobody picks another one.
    pub fn speak(self) {
        CHINESE.store(self == Self::Chinese, Ordering::Relaxed);
    }

    /// The language that the program speaks. English, unless somebody has said something else.
    pub fn spoken() -> Self {
        if CHINESE.load(Ordering::Relaxed) { Self::Chinese } else { Self::English }
    }

    /// The language that the user has chosen for the system.
    pub fn of_the_system() -> Self {
        sys_locale::get_locale().map_or(Self::English, |name| Self::named(&name))
    }

    /// By a name such as `zh-CN`, `zh_TW.UTF-8` or `en`. Chinese for everything that starts with
    /// `zh`, and English for all others.
    pub fn named(name: &str) -> Self {
        let first = name.split(['-', '_', '.']).next().unwrap_or_default();
        if first.eq_ignore_ascii_case("zh") { Self::Chinese } else { Self::English }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Chinese => "zh",
        }
    }
}

/// A text in both languages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Words {
    pub en: String,
    pub zh: String,
}

impl Words {
    pub fn pick(&self, language: Language) -> &str {
        match language {
            Language::English => &self.en,
            Language::Chinese => &self.zh,
        }
    }

    /// The same text in both languages, for names, and for what comes from a system or a library.
    pub fn same(text: impl fmt::Display) -> Self {
        let en = text.to_string();
        Self { zh: en.clone(), en }
    }
}

impl fmt::Display for Words {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.pick(Language::spoken()))
    }
}

impl Error for Words {}

/// A text in both languages, English first. Both are written like the text of `format!`, and can name
/// the same variables. Within `{}` a [`Words`] appears in the language of the text around it.
#[macro_export]
macro_rules! say {
    ($en:literal, $zh:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        #[allow(unused_variables)]
        let en = {
            $(let $name = &$crate::In(&$value, $crate::Language::English);)*
            format!($en)
        };
        #[allow(unused_variables)]
        let zh = {
            $(let $name = &$crate::In(&$value, $crate::Language::Chinese);)*
            format!($zh)
        };
        $crate::Words { en, zh }
    }};
}

/// Something inside of a text in this language.
#[doc(hidden)]
pub struct In<'a, T: ?Sized>(pub &'a T, pub Language);

/// What appears differently in each language.
pub trait Tell {
    fn tell(&self, language: Language, f: &mut fmt::Formatter) -> fmt::Result;
}

impl Tell for Words {
    fn tell(&self, language: Language, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.pick(language))
    }
}

impl<T: Tell + ?Sized> fmt::Display for In<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.tell(self.1, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_within_a_text_has_the_same_language() {
        let inner = say!("the roof", "屋顶");
        let count = 2;
        let text = say!("{what} has {count} holes", "{what}有 {count} 个洞", what = inner);
        assert_eq!((text.en.as_str(), text.zh.as_str()), ("the roof has 2 holes", "屋顶有 2 个洞"));
    }

    #[test]
    fn languages_are_known_by_the_names_that_systems_use() {
        for name in ["zh", "zh-CN", "zh_TW.UTF-8", "ZH-Hans-CN"] {
            assert_eq!(Language::named(name), Language::Chinese, "{name}");
        }
        for name in ["en-US", "de_DE", "", "C", "zhx"] {
            assert_eq!(Language::named(name), Language::English, "{name}");
        }
    }
}
