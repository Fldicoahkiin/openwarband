//! What scripts know of whoever changes a scene, `edit_mode_…`, and tables that are read again while a game runs.

use crate::{
    campaign::{Campaign, Data},
    machine::{Does, Given, Machine},
    shown::or,
};
use openwarband_words::{Words, say};

const MOST_SELECTED: usize = 1 << 16;

/// The editor of scenes, as far as scripts have to do with it. Whoever runs an editor keeps it up to date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Editing {
    /// The small window for objects is open.
    pub window_open: bool,
    /// The player moves objects now, and does not walk about.
    pub in_objects: bool,
    /// 0 objects, 1 the texture of the ground, 2 its height, 3 its colour, 4 where soldiers walk, 5 weather.
    pub mode: i64,
    /// Props by their numbers.
    pub selected: Vec<i64>,
    pub highlighted: Option<i64>,
}

fn store(m: &mut Machine, v: Given, value: i64) -> bool {
    m.put(v, 0, value);
    true
}

/// The file that a script wants, or the usual one. Only files in the folder of the module count.
fn file(m: &mut Machine, v: Given, usual: &str) -> Result<String, Words> {
    if or(m, v, 0, 0) == 0 || v.count < 2 {
        return Ok(usual.to_owned());
    }
    let name = m.text(v, 1);
    let is_plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "..";
    if is_plain {
        Ok(name)
    } else {
        Err(say!(
            "`{name}` is not a file in the folder of the module",
            "`{name}` 不是模组文件夹里的文件"
        ))
    }
}

/// Reads a table again and puts something of it into the game.
fn reload(
    m: &mut Machine,
    v: Given,
    usual: &str,
    take: fn(&mut Machine, Campaign, Data) -> Result<(), Words>,
) -> bool {
    let read = file(m, v, usual).and_then(|name| {
        let Some(folder) = m.folder.clone() else {
            return Err(say!("this module was not read from a folder", "这个模组不是从文件夹读的"));
        };
        // Reading costs about as much as all scripts of a second.
        m.look(1_000_000);
        let read = Campaign::open_with(&folder, &m.words, [usual, &name]);
        read.map_err(|problem| {
            let why = problem.to_string();
            say!("the table cannot be read again: {why}", "不能重新读这张表：{why}")
        })
    });
    if let Err(why) = read.and_then(|(campaign, data)| take(m, campaign, data)) {
        m.wrong(why);
    }
    true
}

fn fits(new: usize, old: usize) -> Result<(), Words> {
    if new >= old {
        return Ok(());
    }
    Err(say!(
        "the file has {new} rows and the game {old}, and numbers in the game would mean nothing",
        "文件只有 {new} 行，游戏里有 {old} 行，游戏里的编号会没有对应"
    ))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("edit_mode_get_num_selected_prop_instances", |m, v| {
        store(m, v, m.editing.selected.len() as i64)
    }),
    ("edit_mode_get_selected_prop_instance", |m, v| {
        let at = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
        store(m, v, m.editing.selected.get(at).copied().unwrap_or(-1))
    }),
    ("edit_mode_select_prop_instance", |m, v| {
        let prop = m.get(v, 0);
        m.look(m.editing.selected.len());
        if !m.editing.selected.contains(&prop) && m.editing.selected.len() < MOST_SELECTED {
            m.editing.selected.push(prop);
        }
        true
    }),
    ("edit_mode_deselect_prop_instance", |m, v| {
        let prop = m.get(v, 0);
        m.look(m.editing.selected.len());
        m.editing.selected.retain(|own| *own != prop);
        true
    }),
    ("edit_mode_get_highlighted_prop_instance", |m, v| {
        store(m, v, m.editing.highlighted.unwrap_or(-1))
    }),
    ("edit_mode_set_highlighted_prop_instance", |m, v| {
        m.editing.highlighted = Some(or(m, v, 0, -1)).filter(|prop| *prop >= 0);
        true
    }),
    ("edit_mode_set_enabled", |m, v| {
        m.options.edit_mode = i64::from(m.get(v, 0) != 0);
        true
    }),
    ("edit_mode_in_edit_objects_mode", |m, _| m.editing.in_objects),
    ("edit_mode_get_mode", |m, v| store(m, v, m.editing.mode)),
    ("edit_mode_window_open", |m, _| m.editing.window_open),
    ("reload_item_kinds", |m, v| {
        reload(m, v, "item_kinds1.txt", |m, _, data| {
            fits(data.items.len(), m.data.items.len())?;
            let own = std::sync::Arc::make_mut(&mut m.data);
            (own.items, own.names.items) = (data.items, data.names.items);
            Ok(())
        })
    }),
    // What the table says about a troop counts again. What it has gained in the campaign stays: money, experience,
    // wounds and what a script has allowed the player to read.
    ("reload_troops", |m, v| {
        reload(m, v, "troops.txt", |m, campaign, _| {
            let own = &mut m.state.campaign.troops;
            fits(campaign.troops.len(), own.len())?;
            for (own, mut new) in own.iter_mut().zip(campaign.troops).skip(1) {
                (new.gold, new.experience, new.hurt) = (own.gold, own.experience, own.hurt);
                (new.known, new.points) = (own.known, own.points);
                *own = new;
            }
            Ok(())
        })
    }),
    // The parties of the module get their names, flags and places back. Who is in them stays.
    ("reload_parties", |m, v| {
        reload(m, v, "parties.txt", |m, campaign, _| {
            let count = m.state.campaign.own_parties;
            fits(campaign.parties.len(), count)?;
            for (own, new) in m.state.campaign.parties.iter_mut().zip(campaign.parties).take(count)
            {
                if own.active {
                    (own.name, own.flags, own.icon) = (new.name, new.flags, new.icon);
                    (own.place, own.faction) = (new.place, new.faction);
                }
            }
            Ok(())
        })
    }),
];
