//! Operations with factions, quests and notes, and with where the player goes next.

use crate::{
    campaign::{About, Data, Faction, Item, Note, Quest, Visiting},
    chance::MERCHANDISE,
    machine::{Does, Event, Given, Machine},
    shown::or,
    state::Kind,
};
use openwarband_words::say;
use std::mem::take;

/// Records that a mission template may have for people who come in.
const RECORDS: std::ops::Range<i64> = 0..256;

/// Bytes that one person of a mission takes, more or less.
const AGENT: usize = 1 << 12;

/// Groups of visitors that may wait in all scenes together.
const MOST_VISITORS: usize = 1 << 14;

/// Lets more people wait for a record in the scene whose visitors are being changed. `dna` is for all visitors of the
/// record, and 0 leaves it as it is.
fn visit(m: &mut Machine, record: i64, (troop, count): (i64, i64), dna: Option<i64>) -> bool {
    let place = (m.state.campaign.visited, record);
    if RECORDS.contains(&record) {
        m.invite(place, Visiting { troop, count, ..Visiting::default() });
        match dna {
            Some(0) => (),
            Some(dna) => m.look_alike(place, dna),
            None => _ = m.state.campaign.visitor_dna.remove(&place),
        }
    }
    true
}

/// Whether something holds for a quest. For one that is not there nothing does.
fn quest(m: &Machine, v: Given, holds: fn(&Quest) -> bool) -> bool {
    let quest = usize::try_from(m.get(v, 0)).ok().and_then(|at| m.state.campaign.quests.get(at));
    quest.is_some_and(holds)
}

fn put_quest(m: &mut Machine, v: Given, how: impl FnOnce(&mut Quest)) -> bool {
    let at = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
    if let Some(quest) = m.state.campaign.quests.get_mut(at) {
        how(quest);
    }
    true
}

fn note(m: &mut Machine, v: Given, about: About) -> bool {
    let hours = (m.get(v, 3) != 0).then_some(m.state.campaign.hours);
    let note = Note { text: m.text(v, 2), hours };
    m.keep_note(about, m.get(v, 0), m.get(v, 1), note)
}

impl Machine {
    /// Lets more people wait for a record of a mission in a scene. Nobody does not wait.
    pub(crate) fn invite(&mut self, place: (i64, i64), who: Visiting) {
        if who.count <= 0 {
            return;
        }
        let waits: usize = self.state.campaign.visitors.values().map(|own| own.groups.len()).sum();
        self.look(waits);
        let visitors = &mut self.state.campaign.visitors;
        if waits < MOST_VISITORS {
            visitors.entry(place).or_default().groups.push(who);
        } else {
            self.wrong(say!(
                "{MOST_VISITORS} groups of visitors wait already",
                "已经有 {MOST_VISITORS} 批访客等着进场"
            ));
        }
    }

    /// Gives all visitors of a record the same face and the same things.
    fn look_alike(&mut self, place: (i64, i64), dna: i64) {
        let known = &mut self.state.campaign.visitor_dna;
        if known.len() < MOST_VISITORS || known.contains_key(&place) {
            known.insert(place, dna);
        }
    }

    /// Whether there are notes about this one. If not, that is written down.
    pub(crate) fn has_page(&mut self, about: About, which: i64) -> bool {
        let has = match about {
            About::Info => usize::try_from(which).is_ok_and(|at| at < self.data.pages.len()),
            _ => self.state.campaign.has(about, which),
        };
        if !has {
            self.wrong(say!("there are no notes about number {which}", "编号 {which} 没有笔记"));
        }
        has
    }

    pub(crate) fn keep_note(&mut self, about: About, which: i64, number: i64, note: Note) -> bool {
        let campaign = &mut self.state.campaign;
        if !campaign.has(about, which) || campaign.notes.set(about, which, number, note) {
            return true;
        }
        self.stop_for(say!("the notes have no room for more", "笔记放不下更多"))
    }
}

/// Fills in what the player reads about a quest.
fn write_quest(m: &mut Machine, number: i64) {
    let Ok(at) = usize::try_from(number) else { return };
    let data = m.data.clone();
    let Some([title, text]) =
        data.quests.get(at).map(|texts| texts.each_ref().map(|text| m.fill(text)))
    else {
        return;
    };
    if let Some(quest) = m.state.campaign.quests.get_mut(at) {
        (quest.title, quest.text) = (title, text);
    }
}

fn change_faction(m: &mut Machine, v: Given, how: impl FnOnce(&mut Faction)) -> bool {
    let at = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
    if let Some(faction) = m.state.campaign.factions.get_mut(at) {
        how(faction);
    }
    true
}

fn faction_name(m: &mut Machine, v: Given) -> bool {
    let faction =
        usize::try_from(m.get(v, 1)).ok().and_then(|at| m.state.campaign.factions.get(at));
    let name = faction.map(|faction| faction.name.clone()).unwrap_or_default();
    m.put_text(v, 0, name);
    true
}

fn picture(m: &mut Machine, v: Given, about: About) -> bool {
    let (which, tableau) = (m.get(v, 0), m.get(v, 1));
    if m.state.campaign.has(about, which) {
        m.state.campaign.notes.set_picture(about, which, tableau);
    }
    true
}

/// Numbers that may be kept for achievements.
const MOST_STATS: usize = 1 << 12;

fn between(m: &mut Machine, v: Given) -> bool {
    let (low, high) = (m.get(v, 1), m.get(v, 2));
    let drawn = m.state.random_between(low, high);
    m.put(v, 0, drawn);
    true
}

/// Any item of these kinds, or -1.
/// One of the things that merchants sell, by chance. Nothing if there is none of these.
fn any_item(m: &mut Machine, v: Given, fits: fn(&Item) -> bool) -> bool {
    let items = m.data().items.iter().zip(0i64..);
    let fitting: Vec<_> = items
        .filter(|(item, _)| item.flags & MERCHANDISE != 0 && fits(item))
        .map(|(_, number)| number)
        .collect();
    m.look(m.data().items.len());
    let drawn = m.state.random_between(0, fitting.len() as i64);
    m.put(v, 0, fitting.get(drawn as usize).copied().unwrap_or(-1));
    true
}

fn nothing(m: &mut Machine, v: Given) -> bool {
    m.put(v, 0, 0);
    true
}

fn text_of(m: &mut Machine, v: Given, of: fn(&Data, usize) -> Option<&String>) -> bool {
    let at = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
    let name = of(m.data(), at).cloned().unwrap_or_default();
    m.put_text(v, 0, name);
    true
}

fn quest_name(m: &mut Machine, v: Given) -> bool {
    text_of(m, v, |data, at| data.quests.get(at).map(|[title, _]| title))
}

fn page_name(m: &mut Machine, v: Given) -> bool {
    text_of(m, v, |data, at| data.pages.get(at))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("check_quest_active", |m, v| quest(m, v, |quest| quest.active)),
    ("check_quest_succeeded", |m, v| quest(m, v, |quest| quest.succeeded)),
    ("check_quest_failed", |m, v| quest(m, v, |quest| quest.failed)),
    ("check_quest_concluded", |m, v| quest(m, v, |quest| quest.concluded)),
    ("check_quest_finished", |m, v| quest(m, v, |quest| quest.finished)),
    ("unlock_achievement", |m, v| m.tell(Event::Achievement(m.get(v, 0)), 0)),
    ("faction_set_note_available", |m, v| {
        let (at, known) = (usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX), m.get(v, 1) != 0);
        let faction = m.state.campaign.factions.get_mut(at);
        faction.into_iter().for_each(|faction| faction.known = known);
        true
    }),
    ("get_achievement_stat", |m, v| {
        let stat = m.state.campaign.achievements.get(&(m.get(v, 1), m.get(v, 2))).copied();
        m.put(v, 0, stat.unwrap_or(0));
        true
    }),
    ("set_achievement_stat", |m, v| {
        let (stat, value) = ((m.get(v, 0), m.get(v, 1)), m.get(v, 2));
        let stats = &mut m.state.campaign.achievements;
        if stats.len() < MOST_STATS || stats.contains_key(&stat) {
            stats.insert(stat, value);
        }
        true
    }),
    // Nobody can see how far a quest is, and who gives it is said when it begins.
    ("set_quest_progression", |m, v| {
        let progression = m.get(v, 1).clamp(0, 100);
        m.has(Kind::Quest, v, 0);
        put_quest(m, v, |quest| quest.progression = progression)
    }),
    ("setup_quest_giver", |_, _| true),
    ("store_partner_quest", |m, v| {
        let campaign = &m.state.campaign;
        let giver = campaign.shown.talk.as_ref().map(|talk| talk.with.troop);
        let quest = giver.and_then(|giver| {
            campaign.quests.iter().position(|quest| quest.active && quest.giver == giver)
        });
        m.put(v, 0, quest.map_or(-1, |quest| quest as i64));
        true
    }),
    ("store_random_quest_in_range", between),
    ("store_random_troop_to_raise", between),
    ("store_random_troop_to_capture", between),
    ("store_random_horse", |m, v| any_item(m, v, |item| item.kind() == 1)),
    // Weapons for one hand, for two, and polearms that do some damage.
    ("store_random_equipment", |m, v| {
        any_item(m, v, |item| {
            (2..=4).contains(&item.kind()) && (item.swing & 0xff).max(item.thrust & 0xff) > 10
        })
    }),
    ("store_random_armor", |m, v| {
        any_item(m, v, |item| {
            let armor = item.head_armor + item.body_armor + item.leg_armor;
            (12..=15).contains(&item.kind()) && armor >= 5
        })
    }),
    // Quests have kept these in slots since Warband.
    ("store_quest_number", nothing),
    ("store_quest_item", nothing),
    ("store_quest_troop", nothing),
    ("store_last_sound_channel", |m, v| {
        m.put(v, 0, -1);
        true
    }),
    ("str_store_quest_name", quest_name),
    ("str_store_quest_name_link", quest_name),
    ("str_store_info_page_name", page_name),
    ("str_store_info_page_name_link", page_name),
    ("quest_set_note_available", |m, v| {
        let known = m.get(v, 1) != 0;
        put_quest(m, v, |quest| quest.known = known)
    }),
    ("add_info_page_note_tableau_mesh", |m, v| picture(m, v, About::Info)),
    ("add_info_page_note_from_sreg", |m, v| note(m, v, About::Info)),
    ("add_quest_note_tableau_mesh", |m, v| picture(m, v, About::Quest)),
    ("add_troop_note_tableau_mesh", |m, v| picture(m, v, About::Troop)),
    ("add_faction_note_tableau_mesh", |m, v| picture(m, v, About::Faction)),
    ("add_party_note_tableau_mesh", |m, v| picture(m, v, About::Party)),
    ("add_quest_note_from_sreg", |m, v| note(m, v, About::Quest)),
    ("add_faction_note_from_sreg", |m, v| note(m, v, About::Faction)),
    ("add_party_note_from_sreg", |m, v| note(m, v, About::Party)),
    ("add_troop_note_from_sreg", |m, v| note(m, v, About::Troop)),
    ("modify_visitors_at_site", |m, v| {
        m.state.campaign.visited = m.get(v, 0);
        true
    }),
    ("reset_visitors", |m, _| {
        let scene = m.state.campaign.visited;
        m.look(m.state.campaign.visitors.len());
        m.state.campaign.visitors.retain(|(of, _), _| *of != scene);
        m.look(m.state.campaign.visitor_dna.len());
        m.state.campaign.visitor_dna.retain(|(of, _), _| *of != scene);
        true
    }),
    ("set_visitor", |m, v| {
        let dna = or(m, v, 2, 0);
        visit(m, m.get(v, 0), (m.get(v, 1), 1), Some(dna))
    }),
    ("set_visitors", |m, v| {
        let (troop, count) = (m.get(v, 1), m.get(v, 2).max(0));
        if m.claim(&[usize::try_from(count).unwrap_or(usize::MAX)], AGENT).is_none() {
            return false;
        }
        visit(m, m.get(v, 0), (troop, count), None)
    }),
    ("set_relation", |m, v| {
        let (one, other, value) = (m.get(v, 0), m.get(v, 1), m.get(v, 2));
        m.state.campaign.relate(one, other, value);
        true
    }),
    ("start_quest", |m, v| {
        let giver = m.get(v, 1);
        write_quest(m, m.get(v, 0));
        let at = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
        if let Some(quest) = m.state.campaign.quests.get_mut(at) {
            let (title, text) = (take(&mut quest.title), take(&mut quest.text));
            let known = quest.known;
            *quest = Quest { title, text, giver, active: true, known, ..Quest::default() };
        }
        true
    }),
    ("setup_quest_text", |m, v| {
        write_quest(m, m.get(v, 0));
        true
    }),
    ("faction_set_name", |m, v| {
        let name = m.short_text(v, 1);
        change_faction(m, v, |faction| faction.name = name)
    }),
    ("faction_set_color", |m, v| {
        let color = m.get(v, 1);
        change_faction(m, v, |faction| faction.color = color)
    }),
    ("store_current_day", |m, v| {
        m.put(v, 0, (m.state.campaign.hours / 24.0) as i64);
        true
    }),
    ("str_store_date", |m, v| {
        // The module says how a day is written.
        let hours = m.state.campaign.hours as i64 + m.get(v, 1);
        m.result_text = None;
        m.consult("game_get_date_text", &[hours / 24, hours]);
        let text = m.result_text.take().unwrap_or_default();
        m.put_text(v, 0, text);
        true
    }),
    ("set_result_string", |m, v| {
        m.result_text = Some(m.text(v, 0));
        true
    }),
    ("complete_quest", |m, v| {
        put_quest(m, v, |quest| (quest.active, quest.finished) = (false, true))
    }),
    ("succeed_quest", |m, v| {
        put_quest(m, v, |quest| (quest.succeeded, quest.concluded) = (true, true))
    }),
    ("fail_quest", |m, v| put_quest(m, v, |quest| (quest.failed, quest.concluded) = (true, true))),
    ("cancel_quest", |m, v| put_quest(m, v, |quest| quest.active = false)),
    ("conclude_quest", |m, v| put_quest(m, v, |quest| quest.concluded = true)),
    ("reset_item_probabilities", |m, v| {
        let value = m.get(v, 0);
        m.state.campaign.offered.fill(value);
        true
    }),
    ("set_item_probability_in_merchandise", |m, v| {
        let (at, value) = (usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX), m.get(v, 1));
        m.state.campaign.offered.get_mut(at).into_iter().for_each(|offered| *offered = value);
        true
    }),
    // It may be given an entry point, but that one has no effect.
    ("jump_to_scene", |m, v| {
        m.state.campaign.next.scene = m.get(v, 0);
        true
    }),
    ("set_jump_mission", |m, v| {
        let mission = m.get(v, 0);
        if !usize::try_from(mission).is_ok_and(|at| at < m.data().missions.len()) {
            m.wrong(say!(
                "there is no mission template {mission}",
                "没有编号是 {mission} 的 mission template"
            ));
            return true;
        }
        m.state.campaign.next.mission = mission;
        // What scripts have changed in a template counts until it is chosen the next time.
        m.look(m.state.campaign.overrides.len());
        m.state.campaign.overrides.retain(|(template, _), _| *template != mission);
        true
    }),
    ("set_jump_entry", |m, v| {
        m.state.campaign.next.entry = m.get(v, 0);
        true
    }),
    ("store_relation", |m, v| {
        let relation = m.state.campaign.relation(m.get(v, 1), m.get(v, 2));
        m.put(v, 0, relation);
        true
    }),
    ("store_current_hours", |m, v| {
        m.put(v, 0, m.state.campaign.hours as i64);
        true
    }),
    ("str_store_faction_name", faction_name),
    ("str_store_faction_name_link", faction_name),
];
