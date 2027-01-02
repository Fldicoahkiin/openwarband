//! Operations with the map: time, rest, weather, and parties that move, meet and fight.

use crate::{
    campaign::{MOST_STACKS, Party, Stack},
    looks,
    machine::{Does, Given, MOST_NAME, Machine},
    scenes::Added,
    state::{Kind, Position},
    steps::{FASTEST_REST, USUAL_REST},
    text::within,
    travel::Rest,
};
use openwarband_mission::Able;
use openwarband_words::say;
use std::collections::HashMap;

/// Effects that a party may have at once, and lines of the menu that opens at a party on the map.
const MOST_EFFECTS: usize = 64;
const MOST_LINES: usize = 100;

/// So many units of `get_campaign_time` are one hour.
const HOUR: f64 = 100_000.0;

impl Machine {
    /// What the player can do with a party that he points at: a text, and the number that its script gets.
    pub fn context_menu(&mut self, party: i64) -> Vec<(String, i64)> {
        self.context_lines.clear();
        if let Some(script) = self.program().named("game_context_menu_get_buttons") {
            self.run(script, &[party]);
        }
        std::mem::take(&mut self.context_lines)
    }

    /// The player has chosen a line of that menu.
    pub fn context_choice(&mut self, party: i64, value: i64) {
        if let Some(script) = self.program().named("game_event_context_menu_button_clicked") {
            self.run(script, &[party, value]);
        }
        self.settle();
    }

    /// The best skill among the heroes of a party, as a script of the module changes it. Nothing if there are
    /// no heroes.
    pub fn party_skill(&mut self, party: i64, skill: i64) -> Option<i64> {
        let campaign = &self.state.campaign;
        let (main, player) = (campaign.main_party, campaign.player_troop);
        let about = usize::try_from(skill).ok().and_then(|at| self.data().skills.get(at))?;
        let of_party = about.flags & EFFECTS_PARTY != 0;
        let members = &campaign.party(party)?.members;
        let leader = members.first().map(|stack| (stack.troop, stack.wounded > 0));
        let is_hero = |troop: i64| campaign.troop(troop).is_some_and(|own| own.is_hero());
        let free =
            members.iter().skip(1).filter(|stack| stack.wounded == 0 && is_hero(stack.troop));
        let others: Vec<_> = free.map(|stack| stack.troop).collect();
        let own = |machine: &Self, troop: i64| {
            let skills = machine.state.campaign.troop(troop).map(|own| &own.skills);
            skills.map_or(0, |skills| skills.get(skill as usize).copied().unwrap_or(0))
        };
        // Only the player has what a script adds, such as for a book that he carries.
        let leads = leader.map_or(0, |(troop, is_wounded)| match is_wounded {
            true => 0,
            false => {
                let level = own(self, troop);
                match party == main && troop == player {
                    true => self.with_modifier(troop, skill, level),
                    false => level,
                }
            }
        });
        let best = others.into_iter().map(|troop| own(self, troop)).max().unwrap_or(0);
        let more = [2, 5, 8, 10].iter().filter(|level| of_party && leads >= **level).count();
        Some(best.max(leads) + more as i64)
    }

    /// The level of a skill with what a script of the module adds for somebody. Neither of them is beyond what the
    /// skill can have.
    pub(crate) fn with_modifier(&mut self, troop: i64, skill: i64, level: i64) -> i64 {
        let more = self.skill_modifier(troop, skill);
        self.add_modifier(skill, level, more)
    }

    fn skill_modifier(&mut self, troop: i64, skill: i64) -> i64 {
        self.consult("game_get_skill_modifier_for_troop", &[troop, skill]).unwrap_or(0)
    }

    fn add_modifier(&self, skill: i64, level: i64, more: i64) -> i64 {
        let about = usize::try_from(skill).ok().and_then(|at| self.data().skills.get(at));
        let most = about.map_or(i64::MAX, |about| about.most.max(0));
        level.min(most).saturating_add(more).clamp(0, most)
    }

    /// Adds to the skills that count for damage what a script of the module gives somebody more of them. Of all who come in the
    /// same step, it is only asked about the first one of each troop.
    pub(crate) fn add_to_skills(&mut self, troop: i64, able: &mut Able) {
        let skills = [
            (23, &mut able.horse_archery),
            (33, &mut able.power_draw),
            (34, &mut able.power_throw),
            (35, &mut able.power_strike),
        ];
        let now = self.mission.as_ref().map_or(0.0, |mission| mission.time);
        if self.scene.added.time != now {
            self.scene.added = Added { time: now, known: HashMap::new() };
        }
        for (number, level) in skills {
            let known = self.scene.added.known.get(&(troop, number)).copied();
            let more = known.unwrap_or_else(|| self.skill_modifier(troop, number));
            self.scene.added.known.insert((troop, number), more);
            *level = self.add_modifier(number, (*level).into(), more) as i32;
        }
    }

    /// Everybody of a party and of those attached to it, members and prisoners, with their wounded.
    fn gathered(&mut self, party: i64) -> [Vec<Stack>; 2] {
        let mut all = [Gathered::default(), Gathered::default()];
        let mut group = attached(self, party);
        group.insert(0, party);
        let mut stacks = 0;
        for from in group.iter().filter_map(|number| self.state.campaign.party(*number)) {
            stacks += from.members.len() + from.prisoners.len();
            for (all, stacks) in all.iter_mut().zip([&from.members, &from.prisoners]) {
                stacks.iter().for_each(|stack| all.add(*stack));
            }
        }
        self.look(stacks);
        all.map(|all| all.stacks)
    }
}

/// Stacks in the order in which their troops came, one for each troop, and no more than a party has room for.
#[derive(Default)]
struct Gathered {
    stacks: Vec<Stack>,
    places: HashMap<i64, usize>,
}

impl Gathered {
    fn add(&mut self, more: Stack) {
        let has_room = self.stacks.len() < MOST_STACKS || self.places.contains_key(&more.troop);
        if more.count <= 0 || !has_room {
            return;
        }
        let place = *self.places.entry(more.troop).or_insert(self.stacks.len());
        if place == self.stacks.len() {
            self.stacks.push(Stack { troop: more.troop, ..Stack::default() });
        }
        let stack = &mut self.stacks[place];
        stack.count = stack.count.saturating_add(more.count);
        stack.wounded = stack.wounded.saturating_add(more.wounded).min(stack.count);
    }
}

fn party(m: &Machine, v: Given, at: usize) -> Option<&Party> {
    m.state.campaign.party(m.get(v, at))
}

fn change(m: &mut Machine, v: Given, how: impl FnOnce(&mut Party)) -> bool {
    let number = m.get(v, 0);
    if let Some(party) = m.state.campaign.party_mut(number) {
        how(party);
    }
    true
}

fn store(m: &mut Machine, v: Given, value: i64) -> bool {
    m.put(v, 0, value);
    true
}

fn rest(m: &mut Machine, v: Given, can_end: bool) -> bool {
    let hours = m.get(v, 0);
    let until = m.state.campaign.hours + hours as f64;
    let (speed, attackable) = (m.get(v, 1), m.get(v, 2) != 0);
    let speed = if speed <= 0 { USUAL_REST } else { speed.min(FASTEST_REST) };
    // No hours at all end what was before.
    m.state.campaign.rest = (hours > 0).then_some(Rest { until, speed, attackable, can_end });
    true
}

/// The parties that are attached to another one. All parties are looked at for that.
fn attached(m: &mut Machine, to: i64) -> Vec<i64> {
    m.look(m.state.campaign.parties.len());
    let parties = m.state.campaign.parties.iter().zip(0i64..);
    let own = parties.filter(|(p, _)| p.active && p.attached_to == Some(to));
    own.map(|(_, number)| number).collect()
}

/// Whether a party has room for another one. With `turned`, members come as prisoners, and the other way.
fn has_room(m: &mut Machine, host: i64, guest: i64, turned: bool) -> bool {
    let Some(guest) = m.state.campaign.party(guest) else { return false };
    let (members, prisoners) = (Party::size(&guest.members), Party::size(&guest.prisoners));
    let (members, prisoners) = if turned { (prisoners, members) } else { (members, prisoners) };
    m.room(host, false) >= members && m.room(host, true) >= prisoners
}

/// One of the parties that are there, by chance. Nothing if there is none.
fn any_party(m: &mut Machine, fits: impl Fn(&Party, i64) -> bool) -> Option<i64> {
    let parties = m.state.campaign.parties.iter().zip(0i64..);
    let fitting: Vec<_> =
        parties.filter(|(p, at)| p.active && fits(p, *at)).map(|(_, number)| number).collect();
    m.look(m.state.campaign.parties.len());
    let drawn = m.state.random_between(0, fitting.len() as i64);
    fitting.get(usize::try_from(drawn).ok()?).copied()
}

fn count(m: &mut Machine, v: Given, which: usize) -> bool {
    if !m.has(Kind::Template, v, 1) {
        return true;
    }
    let counts = m.state.campaign.template_counts.get(&m.get(v, 1));
    let count = counts.map_or(0, |counts| counts[which]);
    store(m, v, count)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("map_free", |m, _| {
        // The bar of the map itself is a screen as well.
        !m.waits_for_player() && m.mission.is_none() && !m.screens.has_presentations()
    }),
    ("get_global_cloud_amount", |m, v| store(m, v, m.state.campaign.clouds.round() as i64)),
    ("set_global_cloud_amount", |m, v| {
        m.state.campaign.clouds = m.get(v, 0).clamp(0, 100) as f64;
        true
    }),
    ("get_global_haze_amount", |m, v| store(m, v, m.state.campaign.haze.round() as i64)),
    ("set_global_haze_amount", |m, v| {
        m.state.campaign.haze = m.get(v, 0).clamp(0, 100) as f64;
        true
    }),
    ("store_time_of_day", |m, v| store(m, v, m.hour_of_day() as i64)),
    ("is_currently_night", |m, _| m.is_night()),
    ("get_campaign_time", |m, v| store(m, v, (m.state.campaign.hours * HOUR) as i64)),
    ("rest_for_hours", |m, v| rest(m, v, false)),
    ("rest_for_hours_interactive", |m, v| rest(m, v, true)),
    ("party_can_join", |m, _| {
        has_room(m, m.state.campaign.main_party, m.state.campaign.shown.met.party, false)
    }),
    ("party_can_join_as_prisoner", |m, _| {
        has_room(m, m.state.campaign.main_party, m.state.campaign.shown.met.party, true)
    }),
    ("party_can_join_party", |m, v| {
        let (guest, host, turned) = (m.get(v, 0), m.get(v, 1), m.get(v, 2) != 0);
        has_room(m, host, guest, turned)
    }),
    ("party_end_battle", |m, v| {
        m.end_battle(m.get(v, 0));
        true
    }),
    ("party_leave_cur_battle", |m, v| {
        let number = m.get(v, 0);
        if m.state.campaign.party(number).is_none_or(|party| !party.helps) {
            m.end_battle(number);
        }
        // Whoever came to help goes his own way again.
        change(m, v, |party| (party.attached_to, party.helps) = (None, false))
    }),
    ("party_quick_attach_to_current_battle", |m, v| {
        let met = m.state.campaign.shown.met;
        let main = m.state.campaign.main_party;
        let side = match m.get(v, 1) {
            0 => main,
            1 => met.party,
            _ => met.other,
        };
        let is_side = [main, met.party, met.other].contains(&m.get(v, 0));
        if met.party < 0 || side < 0 || is_side {
            return true;
        }
        change(m, v, |party| (party.attached_to, party.helps) = (Some(side), true))
    }),
    ("party_set_next_battle_simulation_time", |m, v| {
        let (party, hours) = (m.get(v, 0), m.get(v, 1));
        let next = m.state.campaign.hours + hours.max(0) as f64;
        m.look(m.state.campaign.battles.len());
        if let Some(at) = m.battle_of(party) {
            m.state.campaign.battles[at].next = next;
        }
        true
    }),
    ("party_get_battle_opponent", |m, v| {
        m.look(m.state.campaign.battles.len());
        !m.has(Kind::Party, v, 1) || store(m, v, m.opponent(m.get(v, 1)))
    }),
    ("context_menu_add_item", |m, v| {
        let (Some(text), value) = (m.known_text(v, 0), m.get(v, 1)) else { return true };
        let text = within(&text, MOST_NAME).to_owned();
        if m.context_lines.len() < MOST_LINES {
            m.context_lines.push((text, value));
        }
        true
    }),
    ("heal_party", |m, v| {
        let number = m.get(v, 0);
        let mut heroes = vec![];
        if let Some(party) = m.state.campaign.party_mut(number) {
            for stack in &mut party.members {
                stack.wounded = 0;
                heroes.push(stack.troop);
            }
        }
        for hero in heroes {
            if let Some(hero) = m.state.campaign.troop_mut(hero).filter(|troop| troop.is_hero()) {
                hero.hurt = 0;
            }
        }
        true
    }),
    ("party_remove_members_wounded_first", |m, v| {
        let (troop, mut left) = (m.get(v, 1), m.get(v, 2).max(0));
        let wanted = left;
        m.state.change_party(m.get(v, 0), looks::NONE, |party| {
            for stack in party.members.iter_mut().filter(|stack| stack.troop == troop) {
                let gone = left.min(stack.count);
                stack.count -= gone;
                stack.wounded = (stack.wounded - gone).max(0);
                left -= gone;
            }
            party.members.retain(|stack| stack.count > 0);
        });
        m.state.registers[0] = wanted - left;
        true
    }),
    ("party_ignore_player", |m, v| {
        m.has(Kind::Party, v, 0);
        let until = m.state.campaign.hours + m.get(v, 1) as f64;
        change(m, v, |party| party.ignores_player_until = until)
    }),
    ("party_set_bandit_attraction", |m, v| {
        let attraction = m.get(v, 1).clamp(0, 100);
        change(m, v, |party| party.attraction = attraction)
    }),
    ("party_set_ignore_with_player_party", |m, v| {
        let ignores = m.get(v, 1);
        change(m, v, |party| party.ignored_with_player = ignores)
    }),
    ("party_get_ignore_with_player_party", |m, v| {
        store(m, v, party(m, v, 1).map_or(0, |party| party.ignored_with_player))
    }),
    ("party_collect_attachments_to_party", |m, v| {
        let [members, prisoners] = m.gathered(m.get(v, 0));
        let to = m.get(v, 1);
        m.state.change_party(to, looks::NONE, |party| {
            (party.members, party.prisoners) = (members, prisoners);
        });
        true
    }),
    ("party_get_cur_town", |m, v| {
        store(m, v, party(m, v, 1).and_then(|party| party.inside).unwrap_or(-1))
    }),
    ("party_add_particle_system", |m, v| {
        let effect = m.get(v, 1);
        change(m, v, |party| {
            if party.particles.len() < MOST_EFFECTS {
                party.particles.push(effect);
            }
        })
    }),
    ("party_clear_particle_systems", |m, v| change(m, v, |party| party.particles.clear())),
    ("party_get_num_attached_parties", |m, v| {
        let count = attached(m, m.get(v, 1)).len();
        store(m, v, count as i64)
    }),
    ("party_get_attached_party_with_rank", |m, v| {
        let rank = usize::try_from(m.get(v, 2)).unwrap_or(usize::MAX);
        let party = attached(m, m.get(v, 1)).get(rank).copied();
        store(m, v, party.unwrap_or(-1))
    }),
    ("inflict_casualties_to_party_group", |m, v| {
        m.wound_group(m.get(v, 0), m.get(v, 1), m.get(v, 2));
        true
    }),
    ("store_random_party_in_range", |m, v| {
        let range = m.get(v, 1)..m.get(v, 2);
        let met = m.state.campaign.shown.met.party;
        let party = any_party(m, |_, number| range.contains(&number) && number != met);
        store(m, v, party.unwrap_or(-1))
    }),
    ("store01_random_parties_in_range", |m, v| {
        let range = m.get(v, 0)..m.get(v, 1);
        let met = m.state.campaign.shown.met.party;
        let fits = |number: i64| range.contains(&number) && number != met;
        let one = any_party(m, |_, number| fits(number));
        // If there is only one, it is both.
        let other = any_party(m, |_, number| fits(number) && Some(number) != one).or(one);
        (m.state.registers[0], m.state.registers[1]) = (one.unwrap_or(-1), other.unwrap_or(-1));
        true
    }),
    ("store_random_party_of_template", |m, v| {
        let template = m.get(v, 1);
        let party = any_party(m, |party, _| party.template == template);
        store(m, v, party.unwrap_or(-1)) && party.is_some()
    }),
    ("get_party_ai_current_behavior", |m, v| {
        store(m, v, party(m, v, 1).map_or(0, |party| party.acts().0))
    }),
    ("get_party_ai_current_object", |m, v| {
        store(m, v, party(m, v, 1).map_or(-1, |party| party.acts().1))
    }),
    ("party_stack_upgrade", |m, v| {
        let at = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
        let (count, way) = (m.get(v, 2), usize::from(m.get(v, 3) != 0));
        if !m.has(Kind::Party, v, 0) || count < 1 {
            return true;
        }
        let (ready, needed) = m.upgradeable(m.get(v, 0), at);
        let stack = party(m, v, 0).and_then(|party| party.members.get(at)).copied();
        let Some(stack) = stack else { return true };
        let ways = m.state.campaign.troop(stack.troop).map_or([0; 2], |troop| troop.upgrades);
        let (better, count) = (ways[way], count.min(ready).min(stack.count));
        if better <= 0 || count < 1 {
            return true;
        }
        m.state.rise(m.get(v, 0), at, better, count, needed);
        true
    }),
    ("party_stack_set_num_upgradeable", |m, v| {
        let (at, count) = (usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX), m.get(v, 2).max(0));
        m.has(Kind::Party, v, 0);
        let stack = party(m, v, 0).and_then(|party| party.members.get(at)).copied();
        let Some(Stack { troop, count: all, .. }) = stack else { return true };
        let needed = m.consult("game_get_upgrade_xp", &[troop]).unwrap_or(0).max(0);
        change(m, v, |party| {
            // The script may have changed the party.
            if let Some(stack) = party.members.get_mut(at).filter(|stack| stack.troop == troop) {
                stack.experience = needed.saturating_mul(count.min(all));
            }
        })
    }),
    ("party_get_banner_icon", |m, v| {
        !m.has(Kind::Party, v, 1) || { store(m, v, party(m, v, 1).map_or(0, |party| party.banner)) }
    }),
    ("party_get_extra_icon", |m, v| {
        !m.has(Kind::Party, v, 1) || {
            let icon = party(m, v, 1).and_then(|party| party.extra_icon);
            store(m, v, icon.map_or(0, |icon| icon[0]))
        }
    }),
    ("party_get_player_id", |m, v| {
        let number = m.get(v, 1);
        !m.has(Kind::Party, v, 1) || { store(m, v, m.online.leader_of(number).unwrap_or(-1)) }
    }),
    ("party_is_non_player", |m, v| {
        let number = m.get(v, 0);
        !m.has(Kind::Party, v, 0) || {
            number != m.state.campaign.main_party && m.online.leader_of(number).is_none()
        }
    }),
    ("party_get_current_terrain_variant", |m, v| {
        if !m.has(Kind::Party, v, 1) {
            return true;
        }
        let place = party(m, v, 1).map(|party| [party.place[0], party.place[1]]);
        let ground = place.and_then(|place| m.data().map.ground(place));
        store(m, v, ground.map_or(0, |ground| ground.variant))
    }),
    ("get_main_party", |m, v| store(m, v, m.state.campaign.main_party)),
    ("set_main_party", |m, v| {
        let party = m.get(v, 0);
        if m.state.campaign.party(party).is_none() {
            m.wrong(say!("there is no party {party}", "没有编号是 {party} 的队伍"));
        } else {
            m.state.campaign.main_party = party;
        }
        true
    }),
    ("set_campaign_time", |m, v| {
        m.state.campaign.hours = m.get(v, 0).max(0) as f64 / HOUR;
        true
    }),
    ("store_num_parties_created", |m, v| count(m, v, 0)),
    ("store_num_parties_destroyed", |m, v| count(m, v, 1)),
    ("store_num_parties_destroyed_by_player", |m, v| count(m, v, 2)),
    ("get_mouse_map_coordinates", |m, v| {
        let Some([old]) = m.known_positions(v, [0]) else { return true };
        // The map lies behind everything else, and nothing is under the pointer where it ends.
        let is_seen = m.mission.is_none() && !m.waits_for_player();
        if !is_seen || m.data().map.ground(m.pointer_on_map).is_none() {
            return true;
        }
        let place = m.data().map.stand(m.pointer_on_map);
        m.put_position(v, 0, Position { place, ..old })
    }),
    ("auto_set_meta_mission_at_end_commited", |_, _| true),
    ("faction_get_color", |m, v| {
        let faction = usize::try_from(m.get(v, 1)).ok();
        let color = faction.and_then(|at| m.state.campaign.factions.get(at)).map(|f| f.color);
        store(m, v, color.unwrap_or(0))
    }),
    // One that is not there counts as one.
    ("is_party_skill", |m, v| {
        let skill = usize::try_from(m.get(v, 0)).ok().and_then(|at| m.data().skills.get(at));
        skill.is_none_or(|skill| skill.flags & EFFECTS_PARTY != 0)
    }),
];

/// `sf_effects_party` in `header_skills.py`.
const EFFECTS_PARTY: i64 = 0x10;
