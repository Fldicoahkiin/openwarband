//! Operations with parties on the map.

use crate::{
    answers::Decided,
    campaign::{BANDIT, DISABLED, ICON, MOST_PARTIES, Party, Stack},
    chance::Needs,
    machine::{Does, Given, Machine},
    places::rounded,
    shown::or,
    state::{Kind, Position},
};
use openwarband_words::say;

/// The attribute and the skills that say how many people the player can lead.
const CHARISMA: usize = 3;
const LEADERSHIP: usize = 1;
const PRISONER_MANAGEMENT: usize = 2;

/// What new parties do.
const PATROL_LOCATION: i64 = 2;

fn party(m: &Machine, v: Given, at: usize) -> Option<&Party> {
    m.state.campaign.party(m.get(v, at))
}

fn party_mut(m: &mut Machine, v: Given, at: usize) -> Option<&mut Party> {
    let number = m.get(v, at);
    m.state.campaign.party_mut(number)
}

/// Stores something about a party. Of one that is not there, it is 0.
fn store(m: &mut Machine, v: Given, value: Option<i64>) -> bool {
    m.put(v, 0, value.unwrap_or(0));
    true
}

/// Changes something about the party that the first value names. The second value says how.
fn change(m: &mut Machine, v: Given, how: fn(&mut Party, i64)) -> bool {
    let value = m.get(v, 1);
    party_mut(m, v, 0).into_iter().for_each(|party| how(party, value));
    true
}

fn stack(m: &Machine, v: Given, prisoners: bool) -> Option<Stack> {
    let party = party(m, v, 1)?;
    let stacks = if prisoners { &party.prisoners } else { &party.members };
    stacks.get(usize::try_from(m.get(v, 2)).ok()?).copied()
}

/// A troop of a stack that is not there is none.
fn stack_troop(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    m.put(v, 0, stack(m, v, prisoners).map_or(-1, |stack| stack.troop));
    true
}

fn count_of(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    let troop = m.get(v, 2);
    let count = |party: &Party| {
        let stacks = if prisoners { &party.prisoners } else { &party.members };
        stacks.iter().filter(|stack| stack.troop == troop).map(|stack| stack.count).sum()
    };
    store(m, v, party(m, v, 1).map(count))
}

fn take(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    let (troop, count) = (m.get(v, 1), m.get(v, 2));
    let taken = party_mut(m, v, 0).map_or(0, |party| {
        let stacks = if prisoners { &mut party.prisoners } else { &mut party.members };
        Party::take(stacks, troop, count)
    });
    m.state.registers[0] = taken;
    true
}

impl Machine {
    /// Does to a party what another engine has done.
    fn decide(&mut self, decided: Decided) {
        let unit = self.state.multiplier as f32;
        let data = self.data.clone();
        let campaign = &mut self.state.campaign;
        for [troop, level, experience] in decided.heroes {
            if let Some(troop) = campaign.troop_mut(troop) {
                (troop.level, troop.experience) = (level, experience);
            }
        }
        let Some(party) = campaign.party_mut(decided.party) else { return };
        // The record has fewer digits than the place. One that has not changed keeps all of them.
        let same = (party.place.iter().zip(decided.place))
            .all(|(own, theirs)| rounded(own * unit) == theirs);
        if !same {
            party.place = data.map.stand(decided.place.map(|v| v as f32 / unit));
        }
        (party.members, party.prisoners) = (decided.members, decided.prisoners);
    }

    /// Asks what another engine has decided about this party.
    fn answered(&mut self, number: i64) -> bool {
        let decided = self.answers.as_mut().and_then(|answers| answers.party(Some(number)));
        let is = decided.is_some();
        decided.into_iter().for_each(|decided| self.decide(decided));
        is
    }

    /// Makes a party. False if there are too many.
    pub(crate) fn spawn(&mut self, near: i64, template: i64) -> bool {
        self.state.registers[0] = -1;
        let data = self.data.clone();
        let Some(kind) = usize::try_from(template).ok().and_then(|at| data.templates.get(at))
        else {
            return true;
        };
        self.spend(size_of_val(&*self.state.campaign.parties));
        let decided = self.answers.as_mut().and_then(|answers| answers.party(None));
        let place = self.state.campaign.party(near).map_or([0.0; 3], |party| party.place);
        let new = Party {
            name: kind.name.clone(),
            flags: kind.flags,
            icon: kind.flags & ICON,
            template,
            faction: kind.faction,
            place,
            behaviour: PATROL_LOCATION,
            courage: kind.personality & 15,
            aggressiveness: (kind.personality >> 4) & 15,
            is_bandit: kind.personality & BANDIT != 0,
            target: [place[0], place[1]],
            ..Party::default()
        };
        self.state.campaign.template_counts.entry(template).or_default()[0] += 1;
        let number = decided.as_ref().map(|decided| decided.party.max(0) as usize);
        let Some(number) = self.add_party(number, new) else { return false };
        match decided {
            Some(decided) => self.decide(decided),
            None => {
                let radius = self.state.campaign.spawn_radius.max(0) as f32;
                let place = self.place_for_party(place, radius);
                if let Some(party) = self.state.campaign.party_mut(number) {
                    (party.place, party.target) = (place, [place[0], place[1]]);
                }
                self.fill_party(number, template, false);
            }
        }
        self.state.registers[0] = number;
        true
    }

    /// Gives a new party its number, the next one if nobody has chosen it. Nothing if there are too many, and
    /// then the script is stopped.
    fn add_party(&mut self, number: Option<usize>, new: Party) -> Option<i64> {
        let campaign = &mut self.state.campaign;
        // Numbers of parties that are gone are used again only when there are no others left.
        let free = match campaign.parties.len() {
            count if count < MOST_PARTIES => count,
            count => campaign.parties.iter().position(|party| !party.active).unwrap_or(count),
        };
        let number = number.unwrap_or(free);
        if number >= MOST_PARTIES {
            self.stop_for(say!(
                "there are {MOST_PARTIES} parties, and there is no room for more",
                "队伍已有 {MOST_PARTIES} 支，放不下更多"
            ));
            return None;
        }
        let gone = Party { active: false, ..Party::default() };
        if number >= campaign.parties.len() {
            campaign.parties.resize(number + 1, gone);
        }
        campaign.parties[number] = new;
        let count = campaign.parties.len();
        self.state.slots_mut(Kind::Party).begin(number, count);
        Some(number as i64)
    }

    /// Units of the map between two parties. The way up counts as well.
    fn apart(&self, one: Option<&Party>, other: Option<&Party>) -> f32 {
        let (Some(one), Some(other)) = (one, other) else { return 0.0 };
        let way = [0, 1, 2].map(|i| one.place[i] - other.place[i]);
        way.iter().map(|part| part * part).sum::<f32>().sqrt()
    }
}

/// A place around another one. It fails if there is none, such as water where there is only land.
fn around(m: &mut Machine, v: Given, needs: Needs) -> bool {
    // It holds without one of the registers, and for a radius below 0.
    let Some([_, mut position]) = m.known_positions(v, [0, 1]) else { return true };
    if m.get(v, 2) < 0 {
        return true;
    }
    if let Some(answers) = &mut m.answers {
        let Some(place) = answers.place() else { return false };
        let unit = m.state.multiplier as f32;
        position.place = m.data.map.stand(place.map(|v| v as f32 / unit));
    } else {
        let [x, y, _] = position.place;
        let radius = m.get(v, 2).max(0) as f32;
        let Some(place) = m.place_around([x, y], radius, needs) else { return false };
        position.place = place;
    }
    m.put_position(v, 0, position)
}

/// Moves everybody of a party into another one, as members or as prisoners, and takes the empty party away.
fn join(m: &mut Machine, party: i64, to: i64, as_prisoners: bool) -> bool {
    if party == to || m.state.campaign.party(to).is_none() {
        return true;
    }
    let Some(gone) = m.state.campaign.party_mut(party) else { return true };
    let (members, prisoners) =
        (std::mem::take(&mut gone.members), std::mem::take(&mut gone.prisoners));
    *gone = Party { active: false, ..Party::default() };
    let Some(to) = m.state.campaign.party_mut(to) else { return true };
    for Stack { troop, count, .. } in prisoners {
        Party::add(&mut to.prisoners, troop, count);
    }
    let stacks = if as_prisoners { &mut to.prisoners } else { &mut to.members };
    for Stack { troop, count, .. } in members {
        Party::add(stacks, troop, count);
    }
    true
}

/// Adds or takes people of the player's party.
fn own(m: &mut Machine, prisoners: bool, how: impl FnOnce(&mut Vec<Stack>)) -> bool {
    if let Some(party) = m.state.campaign.main_mut() {
        how(if prisoners { &mut party.prisoners } else { &mut party.members });
    }
    true
}

/// Adds somebody to a party that does not have him yet.
fn force(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    let (troop, count) = (m.get(v, 1), m.get(v, 2).max(0));
    if let Some(party) = party_mut(m, v, 0) {
        let stacks = if prisoners { &mut party.prisoners } else { &mut party.members };
        if stacks.iter().all(|stack| stack.troop != troop) {
            Party::add(stacks, troop, count);
        }
    }
    true
}

/// What the faces of a stack are drawn from, by [`crate::CampaignLaws::dna`].
fn dna(m: &mut Machine, v: Given, is_prisoner: bool) -> bool {
    let (party, at) = (m.get(v, 1), m.get(v, 2));
    let troop = stack(m, v, is_prisoner).map(|stack| stack.troop);
    let dna = troop.map(|troop| (m.laws.dna.run)(party, at, troop, is_prisoner));
    store(m, v, dna)
}

/// The size of the party that a value names, or of the player's.
fn size(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    let party = m.state.campaign.party(or(m, v, 1, m.state.campaign.main_party));
    let size = party.map(|party| {
        Party::size(&party.members) + if prisoners { Party::size(&party.prisoners) } else { 0 }
    });
    store(m, v, size)
}

/// How many of a troop the party that a value names has, or the player's.
fn count_troop(m: &mut Machine, v: Given, prisoners: bool) -> bool {
    let (troop, party) =
        (m.get(v, 1), m.state.campaign.party(or(m, v, 2, m.state.campaign.main_party)));
    let count = party.map(|party| {
        let stacks = if prisoners { &party.prisoners } else { &party.members };
        stacks.iter().filter(|stack| stack.troop == troop).map(|stack| stack.count).sum()
    });
    store(m, v, count)
}

fn stack_at(m: &Machine, v: Given, at: usize) -> usize {
    usize::try_from(m.get(v, at)).unwrap_or(usize::MAX)
}

impl Machine {
    /// How many members or prisoners a party can have. Without a script of the module, that hangs on the skills of the
    /// player.
    pub fn limit_of(&mut self, number: i64, of_prisoners: bool) -> i64 {
        let script = match of_prisoners {
            true => "game_get_party_prisoner_limit",
            false => "game_get_party_companion_limit",
        };
        self.consult(script, &[number]).unwrap_or_else(|| {
            let (rules, campaign) = (self.rules.people, &self.state.campaign);
            let Some(player) = campaign.troop(campaign.player_troop) else { return 0 };
            if of_prisoners {
                return rules.prisoners_by_skill.saturating_mul(player.skill(PRISONER_MANAGEMENT));
            }
            let charisma = player.attributes.get(CHARISMA).copied().unwrap_or(0);
            let led = rules.companions_by_leadership.saturating_mul(player.skill(LEADERSHIP));
            rules.companions.saturating_add(charisma).saturating_add(led)
        })
    }

    /// How many more members or prisoners a party can take.
    pub fn room(&mut self, number: i64, of_prisoners: bool) -> i64 {
        let limit = self.limit_of(number, of_prisoners);
        let party = self.state.campaign.party(number);
        let stacks =
            party.map(|party| if of_prisoners { &party.prisoners } else { &party.members });
        limit.saturating_sub(stacks.map_or(0, |stacks| Party::size(stacks))).max(0)
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("party_is_in_any_town", |m, v| party(m, v, 0).is_some_and(|party| party.inside.is_some())),
    ("party_is_in_town", |m, v| {
        let town = m.get(v, 1);
        party(m, v, 0).is_some_and(|party| party.inside == Some(town))
    }),
    ("party_is_active", |m, v| party(m, v, 0).is_some_and(Party::is_enabled)),
    ("set_party_creation_random_limits", |m, v| {
        m.state.campaign.spawn_size = [m.get(v, 0), m.get(v, 1)];
        true
    }),
    ("party_set_note_available", |m, v| change(m, v, |party, known| party.known = known != 0)),
    ("spawn_around_party", |m, v| m.spawn(m.get(v, 0), m.get(v, 1))),
    ("set_spawn_radius", |m, v| {
        m.state.campaign.spawn_radius = m.get(v, 0);
        true
    }),
    ("remove_party", |m, v| {
        m.remove_party(m.get(v, 0));
        true
    }),
    ("party_get_num_companions", |m, v| {
        store(m, v, party(m, v, 1).map(|party| Party::size(&party.members)))
    }),
    ("party_get_num_prisoners", |m, v| {
        store(m, v, party(m, v, 1).map(|party| Party::size(&party.prisoners)))
    }),
    ("party_set_flags", |m, v| {
        let (flag, set) = (m.get(v, 1), m.get(v, 2) != 0);
        if let Some(party) = party_mut(m, v, 0) {
            party.flags = if set { party.flags | flag } else { party.flags & !flag };
        }
        true
    }),
    ("party_set_marshall", |m, v| change(m, v, |party, is| party.marshal = is != 0)),
    ("party_set_extra_text", |m, v| {
        let text = m.short_text(v, 1);
        party_mut(m, v, 0).into_iter().for_each(|party| party.remark.clone_from(&text));
        true
    }),
    ("party_set_aggressiveness", |m, v| {
        change(m, v, |party, value| party.aggressiveness = value.clamp(0, 15))
    }),
    ("party_set_courage", |m, v| change(m, v, |party, value| party.courage = value.clamp(0, 15))),
    ("party_get_current_terrain", |m, v| {
        let place = party(m, v, 1).map(|party| [party.place[0], party.place[1]]);
        let ground = place.and_then(|place| m.data.map.ground(place));
        store(m, v, ground.map(|ground| ground.terrain))
    }),
    ("party_get_template_id", |m, v| store(m, v, party(m, v, 1).map(|party| party.template))),
    ("party_add_members", |m, v| {
        let (troop, count) = (m.get(v, 1), m.get(v, 2).max(0));
        let there = party_mut(m, v, 0).map(|party| Party::add(&mut party.members, troop, count));
        m.state.registers[0] = there.map_or(0, |()| count);
        true
    }),
    ("party_add_leader", |m, v| {
        let (troop, count) = (m.get(v, 1), if v.count > 2 { m.get(v, 2) } else { 1 });
        if let Some(party) = party_mut(m, v, 0) {
            Party::insert(&mut party.members, 0, Stack { troop, count, ..Stack::default() });
        }
        true
    }),
    ("party_add_prisoners", |m, v| {
        let (troop, count) = (m.get(v, 1), m.get(v, 2).max(0));
        let there = party_mut(m, v, 0).map(|party| Party::add(&mut party.prisoners, troop, count));
        m.state.registers[0] = there.map_or(0, |()| count);
        true
    }),
    ("party_clear", |m, v| {
        if let Some(party) = party_mut(m, v, 0) {
            party.members.clear();
            party.prisoners.clear();
        }
        true
    }),
    ("party_wound_members", |m, v| {
        let (troop, count) = (m.get(v, 1), m.get(v, 2).max(0));
        let stacks = party_mut(m, v, 0).map(|party| &mut party.members).into_iter().flatten();
        for stack in stacks.filter(|stack| stack.troop == troop).take(1) {
            stack.wounded = stack.wounded.saturating_add(count).min(stack.count);
        }
        true
    }),
    ("party_get_free_companions_capacity", |m, v| {
        let room = m.room(m.get(v, 1), false);
        store(m, v, Some(room))
    }),
    ("party_get_free_prisoners_capacity", |m, v| {
        let room = m.room(m.get(v, 1), true);
        store(m, v, Some(room))
    }),
    ("party_count_prisoners_of_type", |m, v| count_of(m, v, true)),
    ("party_remove_members", |m, v| take(m, v, false)),
    ("party_remove_prisoners", |m, v| take(m, v, true)),
    ("party_set_faction", |m, v| change(m, v, |party, faction| party.faction = faction)),
    ("party_relocate_near_party", |m, v| {
        let (number, radius) = (m.get(v, 0), m.get(v, 2).max(0) as f32);
        let near = party(m, v, 1).map(|party| party.place);
        if !m.answered(number)
            && let Some(near) = near
        {
            let place = m.place_for_party(near, radius);
            party_mut(m, v, 0).into_iter().for_each(|party| party.place = place);
        }
        true
    }),
    ("party_get_position", |m, v| {
        let place = party(m, v, 1).map_or([0.0; 3], |party| party.place);
        m.put_position(v, 0, Position { place, ..Position::default() })
    }),
    ("party_set_position", |m, v| {
        let [x, y, _] = m.position(v, 1).place;
        let place = m.data.map.stand([x, y]);
        party_mut(m, v, 0).into_iter().for_each(|party| party.place = place);
        true
    }),
    ("map_get_random_position_around_position", |m, v| around(m, v, Needs::Anything)),
    ("map_get_land_position_around_position", |m, v| around(m, v, Needs::Land)),
    ("map_get_water_position_around_position", |m, v| around(m, v, Needs::Water)),
    ("party_count_companions_of_type", |m, v| count_of(m, v, false)),
    ("party_get_ai_initiative", |m, v| store(m, v, party(m, v, 1).map(|party| party.initiative))),
    ("party_set_ai_initiative", |m, v| change(m, v, |party, value| party.initiative = value)),
    ("party_set_ai_behavior", |m, v| change(m, v, |party, value| party.order(value, party.object))),
    ("party_set_ai_object", |m, v| {
        change(m, v, |party, value| party.order(party.behaviour, value))
    }),
    ("party_set_ai_target_position", |m, v| {
        let [x, y, _] = m.position(v, 1).place;
        for party in party_mut(m, v, 0).into_iter().filter(|party| party.target != [x, y]) {
            (party.target, party.heads_to, party.plans_at) = ([x, y], None, 0.0);
        }
        true
    }),
    ("party_set_ai_patrol_radius", |m, v| change(m, v, |party, value| party.patrol_radius = value)),
    ("party_get_helpfulness", |m, v| store(m, v, party(m, v, 1).map(|party| party.helpfulness))),
    ("party_set_helpfulness", |m, v| change(m, v, |party, value| party.helpfulness = value)),
    ("party_get_num_companion_stacks", |m, v| {
        store(m, v, party(m, v, 1).map(|party| party.members.len() as i64))
    }),
    ("party_get_num_prisoner_stacks", |m, v| {
        store(m, v, party(m, v, 1).map(|party| party.prisoners.len() as i64))
    }),
    ("party_stack_get_troop_id", |m, v| stack_troop(m, v, false)),
    ("party_stack_get_size", |m, v| store(m, v, stack(m, v, false).map(|stack| stack.count))),
    ("party_stack_get_num_wounded", |m, v| {
        store(m, v, stack(m, v, false).map(|stack| stack.wounded))
    }),
    ("party_prisoner_stack_get_troop_id", |m, v| stack_troop(m, v, true)),
    ("party_prisoner_stack_get_size", |m, v| {
        store(m, v, stack(m, v, true).map(|stack| stack.count))
    }),
    ("party_attach_to_party", |m, v| {
        let to = m.get(v, 1);
        let place = m.state.campaign.party(to).map(|party| party.place);
        if let (Some(place), Some(party)) = (place, party_mut(m, v, 0)) {
            (party.attached_to, party.place) = (Some(to), place);
        }
        true
    }),
    ("party_detach", |m, v| {
        change(m, v, |party, _| (party.attached_to, party.helps) = (None, false))
    }),
    ("party_set_name", |m, v| {
        let name = m.short_text(v, 1);
        party_mut(m, v, 0).into_iter().for_each(|party| party.name.clone_from(&name));
        true
    }),
    ("party_get_morale", |m, v| {
        store(m, v, party(m, v, 1).map(|party| (party.morale - 0.5).ceil() as i64))
    }),
    ("party_set_morale", |m, v| {
        change(m, v, |party, value| party.morale = value.clamp(0, 100) as f64)
    }),
    ("party_upgrade_with_xp", |m, v| {
        let party = m.get(v, 0);
        if m.has(Kind::Party, v, 0) && !m.answered(party) {
            m.raise_party(party, m.get(v, 1), m.get(v, 2));
        }
        true
    }),
    ("party_add_xp", |m, v| {
        if m.has(Kind::Party, v, 0) {
            m.teach_party(m.get(v, 0), m.get(v, 1));
        }
        true
    }),
    ("party_add_xp_to_stack", |m, v| {
        m.teach_stack(m.get(v, 0), stack_at(m, v, 1), m.get(v, 2));
        true
    }),
    ("party_stack_get_experience", |m, v| {
        if m.has(Kind::Party, v, 1)
            && let Some(stack) = stack(m, v, false)
        {
            m.put(v, 0, stack.experience);
        }
        true
    }),
    ("party_stack_get_num_upgradeable", |m, v| {
        if m.has(Kind::Party, v, 1) && stack(m, v, false).is_some() {
            let (count, _) = m.upgradeable(m.get(v, 1), stack_at(m, v, 2));
            m.put(v, 0, count);
        }
        true
    }),
    ("party_has_flag", |m, v| {
        let flags = m.get(v, 1);
        !m.has(Kind::Party, v, 0) || party(m, v, 0).is_some_and(|own| own.flags & flags != 0)
    }),
    ("party_heal_members", |m, v| {
        let (troop, mut left) = (m.get(v, 1), m.get(v, 2).max(0));
        if !m.has(Kind::Party, v, 0) || !m.has(Kind::Troop, v, 1) {
            return true;
        }
        let Some(party) = party_mut(m, v, 0) else { return true };
        let stacks = party.members.iter_mut().chain(&mut party.prisoners);
        for stack in stacks.filter(|stack| stack.troop == troop) {
            let healed = stack.wounded.min(left);
            stack.wounded -= healed;
            left -= healed;
        }
        true
    }),
    // Prisoners are counted on behind the members.
    ("party_switch_stacks", |m, v| {
        let (one, other) = (stack_at(m, v, 1), stack_at(m, v, 2));
        m.has(Kind::Party, v, 0);
        let Some(party) = party_mut(m, v, 0) else { return true };
        let members = party.members.len();
        if one.max(other) < members {
            party.members.swap(one, other);
        } else if let Some((one, other)) = one.checked_sub(members).zip(other.checked_sub(members))
            && one.max(other) < party.prisoners.len()
        {
            party.prisoners.swap(one, other);
        }
        true
    }),
    ("party_add_template", |m, v| {
        let party = m.get(v, 0);
        if !m.answered(party) {
            m.fill_party(party, m.get(v, 1), m.get(v, 2) != 0);
        }
        true
    }),
    ("party_join", |m, _| {
        join(m, m.state.campaign.shown.met.party, m.state.campaign.main_party, false)
    }),
    ("party_join_as_prisoner", |m, _| {
        join(m, m.state.campaign.shown.met.party, m.state.campaign.main_party, true)
    }),
    ("troop_join", |m, v| {
        let troop = m.get(v, 0);
        own(m, false, |stacks| Party::add(stacks, troop, 1))
    }),
    ("troop_join_as_prisoner", |m, v| {
        let troop = m.get(v, 0);
        own(m, true, |stacks| Party::add(stacks, troop, 1))
    }),
    ("remove_member_from_party", |m, v| {
        let (troop, party) = (m.get(v, 0), or(m, v, 1, m.state.campaign.main_party));
        if let Some(party) = m.state.campaign.party_mut(party) {
            Party::take(&mut party.members, troop, 1);
        }
        true
    }),
    ("remove_regular_prisoners", |m, v| {
        let troops = m.state.campaign.troops.iter();
        let heroes: Vec<_> = troops.map(|troop| troop.is_hero()).collect();
        let is_hero =
            |troop: i64| usize::try_from(troop).is_ok_and(|at| heroes.get(at) == Some(&true));
        if let Some(party) = party_mut(m, v, 0) {
            party.prisoners.retain(|stack| is_hero(stack.troop));
        }
        true
    }),
    ("remove_troops_from_companions", |m, v| {
        let (troop, count) = (m.get(v, 0), m.get(v, 1));
        own(m, false, |stacks| _ = Party::take(stacks, troop, count))
    }),
    ("remove_troops_from_prisoners", |m, v| {
        let (troop, count) = (m.get(v, 0), m.get(v, 1));
        own(m, true, |stacks| _ = Party::take(stacks, troop, count))
    }),
    // It has nobody but this hero, and stands where the player is.
    ("add_companion_party", |m, v| {
        let hero = m.get(v, 0);
        let Some(name) = m.state.campaign.troop(hero).map(|troop| troop.name.clone()) else {
            return true;
        };
        let (place, faction) =
            m.state.campaign.main().map_or(([0.0; 3], 0), |party| (party.place, party.faction));
        let target = [place[0], place[1]];
        let mut party = Party { name, faction, place, target, ..Party::default() };
        Party::add(&mut party.members, hero, 1);
        let Some(number) = m.add_party(None, party) else { return false };
        m.state.registers[0] = number;
        true
    }),
    ("party_force_add_members", |m, v| force(m, v, false)),
    ("party_force_add_prisoners", |m, v| force(m, v, true)),
    ("party_count_members_of_type", |m, v| count_of(m, v, false)),
    ("party_stack_get_troop_dna", |m, v| dna(m, v, false)),
    ("party_prisoner_stack_get_troop_dna", |m, v| dna(m, v, true)),
    // The best hero counts. A script of the module may change the level of each.
    ("party_get_skill_level", |m, v| {
        let is_there = m.has(Kind::Party, v, 1);
        let level = m.party_skill(m.get(v, 1), m.get(v, 2)).filter(|_| is_there);
        store(m, v, level)
    }),
    ("distribute_party_among_party_group", |m, v| {
        m.share_out(m.get(v, 0), m.get(v, 1));
        true
    }),
    // There has been no limit since Warband, and this is what it answers.
    ("store_num_free_stacks", |m, v| store(m, v, Some(10))),
    ("store_num_free_prisoner_stacks", |m, v| store(m, v, Some(10))),
    ("store_party_size", |m, v| size(m, v, true)),
    ("store_party_size_wo_prisoners", |m, v| size(m, v, false)),
    // It has nowhere to put its answer.
    ("store_troop_kind_count", |m, v| {
        let (troop, own) = (m.get(v, 1), m.state.campaign.main_party);
        let party = m.state.campaign.party(own);
        let stacks = party.into_iter().flat_map(|own| own.members.iter().chain(&own.prisoners));
        let count = stacks.filter(|stack| stack.troop == troop).map(|stack| stack.count).sum();
        store(m, v, Some(count))
    }),
    ("store_num_regular_prisoners", |m, v| {
        let campaign = &m.state.campaign;
        let is_hero = |troop: i64| campaign.troop(troop).is_some_and(|troop| troop.is_hero());
        // Whichever party is named, it is that of the player.
        let count = campaign.party(campaign.main_party).map(|party| {
            let regular = party.prisoners.iter().filter(|stack| !is_hero(stack.troop));
            regular.map(|stack| stack.count).sum()
        });
        store(m, v, count)
    }),
    ("store_troop_count_companions", |m, v| count_troop(m, v, false)),
    ("store_troop_count_prisoners", |m, v| count_troop(m, v, true)),
    ("party_set_icon", |m, v| change(m, v, |party, icon| party.icon = icon)),
    ("party_get_icon", |m, v| store(m, v, party(m, v, 1).map(|party| party.icon))),
    ("party_set_extra_icon", |m, v| {
        let icon = [1, 2, 3, 4, 5].map(|at| m.get(v, at));
        if let Some(party) = party_mut(m, v, 0) {
            // The first icon takes it away.
            party.extra_icon = (icon[0] > 0).then_some(icon);
        }
        true
    }),
    ("enable_party", |m, v| change(m, v, |party, _| party.flags &= !DISABLED)),
    ("disable_party", |m, v| change(m, v, |party, _| party.flags |= DISABLED)),
    ("party_get_ai_target_position", |m, v| {
        let target = party(m, v, 1).map(|party| party.target).unwrap_or_default();
        let place = m.data.map.stand(target);
        m.put_position(v, 0, Position { place, ..Position::default() })
    }),
    ("party_set_banner_icon", |m, v| change(m, v, |party, icon| party.banner = icon)),
    ("party_get_attached_to", |m, v| {
        m.put(v, 0, party(m, v, 1).and_then(|party| party.attached_to).unwrap_or(-1));
        true
    }),
    ("store_faction_of_party", |m, v| store(m, v, party(m, v, 1).map(|party| party.faction))),
    ("store_distance_to_party_from_party", |m, v| {
        let far = m.apart(party(m, v, 1), party(m, v, 2));
        // The nearest whole number, and the higher one from right between two. Distances between places are cut
        // off instead.
        store(m, v, Some((far + 0.5).floor() as i64))
    }),
    ("get_party_ai_behavior", |m, v| store(m, v, party(m, v, 1).map(|party| party.behaviour))),
    ("get_party_ai_object", |m, v| store(m, v, party(m, v, 1).map(|party| party.object))),
    ("store_num_parties_of_template", |m, v| {
        let template = m.get(v, 1);
        m.spend(size_of_val(&*m.state.campaign.parties));
        let is_it = |party: &&Party| party.active && party.template == template;
        store(m, v, Some(m.state.campaign.parties.iter().filter(is_it).count() as i64))
    }),
    ("str_store_party_name", name),
    ("str_store_party_name_link", name),
];

fn name(m: &mut Machine, v: Given) -> bool {
    let name = party(m, v, 1).map(|party| party.name.clone()).unwrap_or_default();
    m.put_text(v, 0, name);
    true
}
