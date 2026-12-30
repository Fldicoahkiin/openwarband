//! The texts of a module in another language.

use crate::{Folder, Row, Table, Text, Texts, Value};
use std::collections::HashMap;

/// Where the tables have texts that can be translated: the file, the list, and the list in its rows if it is one of
/// those, then the field, and what the names of its translations have behind the one of the row.
#[rustfmt::skip]
const TEXTS: &[(&str, [&str; 2], &str, &str)] = &[
    ("strings.txt", ["strings", ""], "text", ""),
    ("quick_strings.txt", ["strings", ""], "text", ""),
    ("troops.txt", ["troops", ""], "name", ""),
    ("troops.txt", ["troops", ""], "plural", "_pl"),
    ("item_kinds1.txt", ["items", ""], "name", ""),
    ("item_kinds1.txt", ["items", ""], "plural", "_pl"),
    ("parties.txt", ["parties", ""], "name", ""),
    ("party_templates.txt", ["templates", ""], "name", ""),
    ("factions.txt", ["factions", ""], "name", ""),
    ("skills.txt", ["skills", ""], "name", ""),
    ("skills.txt", ["skills", ""], "text", "_desc"),
    ("quests.txt", ["quests", ""], "title", ""),
    ("quests.txt", ["quests", ""], "text", "_text"),
    ("info_pages.txt", ["pages", ""], "title", ""),
    ("info_pages.txt", ["pages", ""], "text", "_text"),
    ("menus.txt", ["menus", ""], "text", ""),
    ("menus.txt", ["menus", "options"], "text", ""),
    ("menus.txt", ["menus", "options"], "door", "_door"),
    ("conversation.txt", ["lines", ""], "text", ""),
    ("skins.txt", ["skins", "keys"], "name", ""),
];

/// The name that translations of a field have, if it has any. `id` is the name of the row that has the field, and
/// the second list is empty for a row of the first one.
pub fn text_name(file: &str, lists: [&str; 2], field: &str, id: &str) -> Option<String> {
    let known = TEXTS.iter().find(|text| (text.0, text.1, text.2) == (file, lists, field))?;
    Some(format!("{id}{}", known.3))
}

/// Texts by the names of what they belong to, such as `trp_player` and `trp_player_pl`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translation {
    /// The name of its folder.
    pub language: String,
    texts: HashMap<String, String>,
}

/// Adds the lines of a file: a name, `|` and the text. What is there already stays.
fn add(texts: &mut HashMap<String, String>, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some((name, text)) = line.split_once('|') {
            texts.entry(name.to_owned()).or_insert_with(|| text.to_owned());
        }
    }
}

impl Translation {
    /// Reads all `.csv` files that a module has for a language, which has the name of its folder in `languages`,
    /// and behind them those of the game that the module is in. Without such files nothing is translated. What
    /// lies over the module comes before all of them.
    pub fn open(module: impl Into<Folder>, language: &str) -> Self {
        let module = module.into();
        let mut texts = HashMap::new();
        for over in &*module.texts {
            match over {
                Texts::Lines { language: own, lines }
                    if own.as_ref().is_none_or(|own| own.eq_ignore_ascii_case(language)) =>
                {
                    for (name, text) in lines {
                        texts.entry(name.clone()).or_insert_with(|| text.clone());
                    }
                }
                Texts::File { language: own, path } if own.eq_ignore_ascii_case(language) => {
                    std::fs::read(path).iter().for_each(|bytes| add(&mut texts, bytes));
                }
                _ => {}
            }
        }
        for folder in [module.path(), &module.game()] {
            let folder = folder.join("languages").join(language);
            let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
            let mut files: Vec<_> = files.map(|file| file.path()).collect();
            files.retain(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")));
            files.sort();
            files.iter().flat_map(std::fs::read).for_each(|bytes| add(&mut texts, &bytes));
        }
        Self { language: language.to_owned(), texts }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.texts.get(name).map(String::as_str)
    }

    /// Puts its texts into a table of the module. What it does not have stays as it is.
    pub fn apply(&self, file: &str, table: &mut Table) {
        for (_, [list, inner], field, behind) in TEXTS.iter().filter(|text| text.0 == file) {
            for row in table.rows_mut(list) {
                if inner.is_empty() {
                    self.put(row, field, behind);
                } else if let Some(Value::Rows(rows)) = row.get_mut(inner) {
                    rows.iter_mut().for_each(|row| self.put(row, field, behind));
                }
            }
        }
    }

    fn put(&self, row: &mut Row, field: &str, behind: &str) {
        let name = row.text("id").map(|id| format!("{}{behind}", id.show()));
        if let Some(text) = name.and_then(|name| self.texts.get(&name))
            && let Some(value) = row.get_mut(field)
        {
            *value = Value::Text(Text(text.as_bytes().into()));
        }
    }
}

impl FromIterator<(String, String)> for Translation {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(texts: T) -> Self {
        Self { language: String::new(), texts: texts.into_iter().collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read;

    fn translated(file: &str, table: &str, lines: &str) -> Table {
        let mut table = read(file, table.as_bytes().to_vec()).unwrap();
        let mut texts = HashMap::new();
        add(&mut texts, lines.as_bytes());
        Translation { texts, ..Translation::default() }.apply(file, &mut table);
        table
    }

    #[test]
    fn a_text_is_taken_by_its_name_and_stays_without_one() {
        let strings = "stringsfile version 1\n2\nstr_yes Yes.\nstr_no No.\n";
        let table = translated("strings.txt", strings, "\u{feff}\r\nstr_yes|是 的 。\r\n");
        let texts = table.rows("strings").iter().map(|row| row.text("text").unwrap().show());
        assert_eq!(texts.collect::<Vec<_>>(), ["是 的 。", "No."]);
    }

    #[test]
    fn the_choices_of_a_menu_are_translated_as_well() {
        let menus = "menusfile version 1\n 1\nmenu_a 0 Text none 0 1\n mno_go  0  Go  0  . \n";
        let table = translated("menus.txt", menus, "menu_a|文 字\nmno_go|走\n");
        let menu = &table.rows("menus")[0];
        assert_eq!(menu.text("text").unwrap().show(), "文 字");
        assert_eq!(menu.rows("options")[0].text("text").unwrap().show(), "走");
    }
}
