//! What scripts know of whoever changes a scene, `edit_mode_…`, and tables that are read again while a game runs.

use crate::{
    campaign::{Campaign, Data},
    machine::{Does, Given, Machine},
    shown::or,
    state::{Kind, Slots},
};
use openwarband_words::{Words, say};

const MOST_SELECTED: usize = 1 << 16;

/// The editor of scenes, as far as scripts have to do with it. Whoever runs an editor keeps it up to date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Editing {
    /// The scene is being changed. Otherwise nothing of it can be selected.
    pub is_on: bool,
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

/// The file that a script wants, or the one that was read the last time. Only files in the folder of the module count.
fn file(m: &mut Machine, v: Given, usual: &'static str) -> Result<String, Words> {
    let before = m.reloaded.get(usual).cloned().unwrap_or_else(|| usual.to_owned());
    if m.get(v, 0) == 0 {
        return Ok(before);
    }
    let Some(name) = m.known_text(v, 1) else { return Ok(before) };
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
    usual: &'static str,
    take: fn(&mut Machine, Campaign, Data) -> Result<(), Words>,
) -> bool {
    let read = file(m, v, usual).and_then(|name| {
        let Some(folder) = m.folder.clone() else {
            return Err(say!("this module was not read from a folder", "这个模组不是从文件夹读的"));
        };
        // Reading costs about as much as all scripts of a second.
        m.look(1_000_000);
        let read = Campaign::open_with(&folder, &m.words, [usual, &name]);
        if read.is_ok() {
            m.reloaded.insert(usual, name);
        }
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

impl Machine {
    /// Lets all things of a kind have no slots, and so many of them be there.
    fn forget_slots(&mut self, kind: Kind, count: usize) {
        let mut slots = Slots::default();
        slots.room(count);
        *self.state.slots_mut(kind) = slots;
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("edit_mode_get_num_selected_prop_instances", |m, v| {
        let count = m.editing.selected.len() as i64;
        store(m, v, if m.editing.is_on { count } else { -1 })
    }),
    ("edit_mode_get_selected_prop_instance", |m, v| {
        let at = usize::try_from(m.get(v, 1)).ok().filter(|_| m.editing.is_on);
        let prop = at.and_then(|at| m.editing.selected.get(at)).copied();
        store(m, v, prop.unwrap_or(-1))
    }),
    ("edit_mode_select_prop_instance", |m, v| {
        let prop = m.get(v, 0);
        m.look(m.editing.selected.len());
        if m.prop(v, 0).is_some()
            && m.editing.is_on
            && !m.editing.selected.contains(&prop)
            && m.editing.selected.len() < MOST_SELECTED
        {
            m.editing.selected.push(prop);
        }
        true
    }),
    ("edit_mode_deselect_prop_instance", |m, v| {
        let prop = m.get(v, 0);
        m.look(m.editing.selected.len());
        if m.prop(v, 0).is_some() && m.editing.is_on {
            m.editing.selected.retain(|own| *own != prop);
            m.editing.highlighted = m.editing.highlighted.filter(|own| *own != prop);
        }
        true
    }),
    ("edit_mode_get_highlighted_prop_instance", |m, v| {
        store(m, v, m.editing.highlighted.filter(|_| m.editing.is_on).unwrap_or(-1))
    }),
    ("edit_mode_set_highlighted_prop_instance", |m, v| {
        let prop = or(m, v, 0, -1);
        m.look(m.editing.selected.len());
        if m.editing.is_on {
            m.editing.highlighted = Some(prop).filter(|prop| m.editing.selected.contains(prop));
        }
        true
    }),
    ("edit_mode_set_enabled", |m, v| {
        m.options.edit_mode = i64::from(m.get(v, 0) != 0);
        true
    }),
    ("edit_mode_in_edit_objects_mode", |m, _| m.editing.is_on && m.editing.in_objects),
    ("edit_mode_get_mode", |m, v| store(m, v, m.editing.mode)),
    ("edit_mode_window_open", |m, _| m.editing.window_open),
    ("reload_item_kinds", |m, v| {
        reload(m, v, "item_kinds1.txt", |m, _, data| {
            fits(data.items.len(), m.data.items.len())?;
            let own = std::sync::Arc::make_mut(&mut m.data);
            (own.items, own.names.items) = (data.items, data.names.items);
            m.changed_items.clear();
            m.forget_slots(Kind::Item, m.data.items.len());
            Ok(())
        })
    }),
    // Nothing that has happened to them stays: neither what they have and have learned nor their slots, and the player is
    // one of them.
    ("reload_troops", |m, v| {
        reload(m, v, "troops.txt", |m, campaign, _| {
            fits(campaign.troops.len(), m.state.campaign.troops.len())?;
            m.forget_slots(Kind::Troop, campaign.troops.len());
            m.state.campaign.troops = campaign.troops;
            Ok(())
        })
    }),
    // Only those of the module are there then, as at the beginning.
    ("reload_parties", |m, v| {
        reload(m, v, "parties.txt", |m, campaign, _| {
            fits(campaign.parties.len(), m.state.campaign.own_parties)?;
            m.forget_slots(Kind::Party, campaign.parties.len());
            let own = &mut m.state.campaign;
            (own.parties, own.own_parties) = (campaign.parties, campaign.own_parties);
            (own.aim, own.rest) = (None, None);
            own.battles.clear();
            Ok(())
        })
    }),
];
