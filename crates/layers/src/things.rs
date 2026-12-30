//! The things of a module by their names: which table they are in, what stands for them in operations, and what
//! numbers have names.
//!
//! What names begin with, the upper byte of a value and which fields hold the number of something else are those
//! of the public module system: `process_operations.py`, `header_common.py` and the `process_*.py` that write
//! the tables.

use std::{collections::HashMap, sync::LazyLock};

/// A kind of things that have names.
#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub file: &'static str,
    pub list: &'static str,
    /// What its names begin with in the module system.
    pub prefix: &'static str,
    /// The same in the table.
    pub written: &'static str,
    /// The upper byte of a value of an operation that stands for one of them. 0 if there is none.
    pub tag: u8,
    /// Others know them by their number, so that none can be taken away or put between others.
    pub numbered: bool,
}

const fn kind(
    file: &'static str,
    list: &'static str,
    prefix: &'static str,
    written: &'static str,
    tag: u8,
) -> Kind {
    Kind { file, list, prefix, written, tag, numbered: true }
}

/// Names of texts that stand for themselves in operations.
pub const QUICK_STRINGS: &Kind = &KINDS[20];

pub const KINDS: &[Kind] = &[
    kind("item_kinds1.txt", "items", "itm_", "itm_", 4),
    kind("troops.txt", "troops", "trp_", "trp_", 5),
    kind("factions.txt", "factions", "fac_", "fac_", 6),
    kind("quests.txt", "quests", "qst_", "qst_", 7),
    kind("party_templates.txt", "templates", "pt_", "pt_", 8),
    kind("parties.txt", "parties", "p_", "p_", 9),
    kind("scenes.txt", "scenes", "scn_", "scn_", 10),
    kind("mission_templates.txt", "templates", "mt_", "mst_", 11),
    kind("menus.txt", "menus", "mnu_", "menu_", 12),
    kind("scripts.txt", "scripts", "script_", "", 13),
    kind("particle_systems.txt", "systems", "psys_", "psys_", 14),
    kind("scene_props.txt", "props", "spr_", "spr_", 15),
    kind("sounds.txt", "sounds", "snd_", "snd_", 16),
    kind("map_icons.txt", "icons", "icon_", "", 18),
    kind("skills.txt", "skills", "skl_", "skl_", 19),
    kind("meshes.txt", "meshes", "mesh_", "mesh_", 20),
    kind("presentations.txt", "presentations", "prsnt_", "prsnt_", 21),
    kind("music.txt", "tracks", "track_", "", 23),
    kind("tableau_materials.txt", "tableaus", "tableau_", "tab_", 24),
    kind("actions.txt", "actions", "anim_", "", 25),
    kind("quick_strings.txt", "strings", "qstr_", "qstr_", 22),
    kind("strings.txt", "strings", "str_", "str_", 3),
    kind("info_pages.txt", "pages", "ip_", "ip_", 0),
    kind("postfx.txt", "effects", "pfx_", "pfx_", 0),
    kind("skins.txt", "skins", "skin_", "", 0),
    Kind {
        file: "conversation.txt",
        list: "lines",
        prefix: "dlga_",
        written: "dlga_",
        tag: 0,
        numbered: false,
    },
];

/// Lists without names that have a short one of their own in the files of authors.
pub const SHORT: &[(&str, &str, &str)] = &[
    ("dialogs", "conversation.txt", "lines"),
    ("triggers", "triggers.txt", "triggers"),
    ("simple_triggers", "simple_triggers.txt", "triggers"),
];

/// Fields that hold the number of something else: the file, the lists that lead to the row, the field, and what
/// the names begin with.
#[rustfmt::skip]
const REFERENCES: &[(&str, &[&str], &str, &str)] = &[
    ("troops.txt", &["troops"], "faction", "fac_"),
    ("troops.txt", &["troops"], "upgrade", "trp_"),
    ("troops.txt", &["troops"], "other_upgrade", "trp_"),
    ("troops.txt", &["troops"], "scene", "scn_"),
    ("troops.txt", &["troops", "items"], "item", "itm_"),
    ("item_kinds1.txt", &["items", "factions"], "faction", "fac_"),
    ("parties.txt", &["parties"], "menu", "mnu_"),
    ("parties.txt", &["parties"], "template", "pt_"),
    ("parties.txt", &["parties"], "faction", "fac_"),
    ("parties.txt", &["parties"], "target", "p_"),
    ("parties.txt", &["parties", "members"], "troop", "trp_"),
    ("party_templates.txt", &["templates"], "menu", "mnu_"),
    ("party_templates.txt", &["templates"], "faction", "fac_"),
    ("party_templates.txt", &["templates", "members"], "troop", "trp_"),
    ("scenes.txt", &["scenes", "passages"], "scene", "scn_"),
    ("scenes.txt", &["scenes", "chests"], "troop", "trp_"),
    ("mission_templates.txt", &["templates", "entries", "items"], "item", "itm_"),
    ("conversation.txt", &["lines"], "speaker", "trp_"),
    ("map_icons.txt", &["icons"], "sound", "snd_"),
    ("actions.txt", &["actions", "parts"], "sound", "snd_"),
    ("presentations.txt", &["presentations"], "mesh", "mesh_"),
    ("skins.txt", &["skins"], "blood", "psys_"),
    ("skins.txt", &["skins"], "other_blood", "psys_"),
];

impl Kind {
    /// The name that the table has for a name of the module system. The names of the table are fine as well.
    pub fn written(&self, name: &str) -> Option<String> {
        let rest = name.strip_prefix(self.prefix);
        let own = || name.strip_prefix(self.written).filter(|_| !self.written.is_empty());
        rest.or_else(own).map(|rest| format!("{}{rest}", self.written))
    }

    /// The name that authors write for one of the table.
    pub fn name(&self, id: &str) -> String {
        format!("{}{}", self.prefix, id.strip_prefix(self.written).unwrap_or(id))
    }
}

/// The kinds that a name can belong to.
pub fn kinds_of(name: &str) -> impl Iterator<Item = &'static Kind> {
    KINDS.iter().filter(move |kind| kind.written(name).is_some())
}

pub fn kind_of(name: &str) -> Option<&'static Kind> {
    // `p_` is also how `pt_` could begin, but no name fits both.
    kinds_of(name).next()
}

pub fn of_table(file: &str, list: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.file == file && kind.list == list)
}

pub fn of_tag(tag: u8) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.tag == tag && tag != 0)
}

/// The kind whose numbers a field holds.
pub fn reference(file: &str, lists: &[&str], field: &str) -> Option<&'static Kind> {
    let is_it = |known: &&(&str, &[&str], &str, &str)| {
        known.0 == file && known.1 == lists && known.2 == field
    };
    let prefix = REFERENCES.iter().find(is_it)?.3;
    KINDS.iter().find(|kind| kind.prefix == prefix)
}

static CONSTANTS: LazyLock<HashMap<&str, i128>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let (name, number) = line.split_once(' ')?;
        whole(number).map(|number| (name, number))
    };
    let lines = include_str!("constants.txt").lines().filter(|line| !line.starts_with('#'));
    lines.filter_map(read).collect()
});

/// A number that the module system has a name for, such as `itp_merchandise`.
pub fn constant(name: &str) -> Option<i128> {
    CONSTANTS.get(name).copied()
}

pub fn constants() -> impl Iterator<Item = &'static str> {
    CONSTANTS.keys().copied()
}

/// A whole number of up to 64 bits in tens or, with `0x`, in sixteens. Those that need all 64 are flags.
pub fn whole(text: &str) -> Option<i128> {
    let (sign, digits) = text.strip_prefix('-').map_or((1, text), |digits| (-1, digits));
    let hex = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X"));
    let (digits, base) = hex.map_or((digits, 10), |hex| (hex, 16));
    let number = i128::from(u64::from_str_radix(digits, base).ok()?) * sign;
    (number >= i64::MIN.into() && !digits.starts_with('+')).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_leads_to_its_table() {
        let file = |name| kind_of(name).map(|kind| (kind.file, kind.written(name).unwrap()));
        assert_eq!(file("mnu_town"), Some(("menus.txt", "menu_town".into())));
        assert_eq!(file("menu_town"), Some(("menus.txt", "menu_town".into())));
        assert_eq!(file("script_game_start"), Some(("scripts.txt", "game_start".into())));
        assert_eq!(file("pt_looters"), Some(("party_templates.txt", "pt_looters".into())));
        assert_eq!(file("p_town_1"), Some(("parties.txt", "p_town_1".into())));
        assert_eq!(file("sword"), None);
        assert_eq!(kind_of("mt_town").unwrap().name("mst_town"), "mt_town");
        assert_eq!(QUICK_STRINGS.prefix, "qstr_");
    }

    #[test]
    fn large_numbers_keep_all_of_their_bits() {
        assert_eq!(whole("0x8000f000058000f0"), Some(0x8000_f000_0580_00f0));
        assert_eq!(whole("9223635954727845903"), Some(9_223_635_954_727_845_903));
        assert_eq!(whole("-12"), Some(-12));
        for wrong in ["", "x", "1.5", "+1", "0x", "-9223372036854775809", "18446744073709551616"] {
            assert_eq!(whole(wrong), None, "{wrong}");
        }
        assert_eq!(constant("itp_merchandise"), Some(0x10000));
        assert_eq!(constant("itc_longsword"), Some(0x8000_0f00_0180_000f));
    }

    #[test]
    fn every_kind_and_every_reference_is_in_a_layout() {
        for kind in KINDS {
            let layout = openwarband_module::layout(kind.file).unwrap();
            assert!(layout.contains(&format!("[{}:", kind.list)), "{kind:?}");
        }
        for (file, lists, field, prefix) in REFERENCES {
            let layout = openwarband_module::layout(file).unwrap();
            assert!(layout.contains(&format!("{{{field}}}")), "{file} {field}");
            assert!(
                lists.iter().all(|list| layout.contains(&format!("[{list}"))),
                "{file} {lists:?}"
            );
            assert!(KINDS.iter().any(|kind| kind.prefix == *prefix), "{prefix}");
        }
    }
}
