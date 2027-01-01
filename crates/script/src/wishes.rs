//! What scripts ask of the computer of the player: to open an address, to keep a picture, to show a film. A module may
//! come from anybody, so what could do harm is refused here, and whoever shows the game asks the player about the rest.

use crate::{
    machine::{Does, Given, Machine},
    state::Kind,
};
use openwarband_words::say;

/// What an address has to begin with.
const ADDRESSES: [&str; 4] = ["http://", "https://", "ftp://", "ts3server://"];
/// Bytes of an address, and of the name of a file.
const LONGEST: usize = 2048;
const LONGEST_FILE: usize = 128;
/// Kinds of files for pictures, by the number that scripts give.
const PICTURES: i64 = 4;
/// The hints of `tooltip_` in the additions of WSE2 to `header_common.py`.
const HINTS: i64 = 11;
/// Bones of a skeleton, and parts of the body that they can belong to.
const BONES: i64 = 64;
const SECTIONS: i64 = 4;

/// Whether an address is one that a browser may be given. Spaces in it stand for underscores or for `%20`.
pub fn is_address(address: &str) -> bool {
    let begins = ADDRESSES.iter().any(|begins| {
        address.get(..begins.len()).is_some_and(|own| own.eq_ignore_ascii_case(begins))
            && address.len() > begins.len()
    });
    begins && address.len() <= LONGEST && !address.chars().any(char::is_control)
}

/// Whether a file of this name stays in its folder on every system.
pub fn is_file_name(name: &str) -> bool {
    !name.trim_matches([' ', '.']).is_empty()
        && name.len() <= LONGEST_FILE
        && !name.contains("..")
        && !name.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

/// Whether a path leads to something inside of the folder that it begins at.
fn is_inside(path: &str) -> bool {
    path.len() <= LONGEST && path.split(['/', '\\']).all(is_file_name)
}

/// Tells of it if it holds, and otherwise writes down why not.
fn only_if(
    m: &mut Machine,
    v: Given,
    operation: &'static str,
    (at, holds): (usize, fn(&str) -> bool),
) -> bool {
    let Some(text) = m.known_text(v, at) else { return true };
    if holds(&text) {
        return m.wish(operation, v);
    }
    let start: String = text.chars().take(60).collect();
    m.wrong(say!("{start:?} is not allowed here", "这里不能用 {start:?}"));
    true
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("set_camera_follow_party", |m, v| {
        !m.has(Kind::Party, v, 0) || m.wish("set_camera_follow_party", v)
    }),
    ("shell_open_url", |m, v| only_if(m, v, "shell_open_url", (0, is_address))),
    ("play_bink_file", |m, v| only_if(m, v, "play_bink_file", (0, is_inside))),
    ("make_screenshot", |m, v| {
        let format = m.get(v, 0);
        if !(0..PICTURES).contains(&format) {
            m.wrong(say!("there is no kind of picture {format}", "没有编号是 {format} 的图片格式"));
            return true;
        }
        only_if(m, v, "make_screenshot", (1, is_file_name))
    }),
    ("set_show_use_tooltip", |m, v| {
        !(0..HINTS).contains(&m.get(v, 0)) || m.wish("set_show_use_tooltip", v)
    }),
    ("item_set_horse_skeleton_model", |m, v| {
        !m.has(Kind::Item, v, 0) || m.wish("item_set_horse_skeleton_model", v)
    }),
    ("skin_set_blood_color", |m, v| {
        let skin = m.get(v, 0);
        if !usize::try_from(skin).is_ok_and(|skin| skin < m.data().skins.len()) {
            m.wrong(say!("there is no skin {skin}", "没有编号是 {skin} 的 skin"));
            return true;
        }
        m.wish("skin_set_blood_color", v)
    }),
    ("skeleton_model_set_bone_body_section", |m, v| {
        let fits = (0..BONES).contains(&m.get(v, 1)) && (0..SECTIONS).contains(&m.get(v, 2));
        !fits || m.wish("skeleton_model_set_bone_body_section", v)
    }),
];
