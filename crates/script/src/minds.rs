//! What parties see, and whom they chase and flee.

use crate::{
    campaign::{DISABLED, Party},
    machine::Machine,
    travel::{Kind, STAYS, behaviour},
};

/// A skill by `skills.txt`.
const SPOTTING: i64 = 13;

/// `pf_` in `header_parties.py`.
pub(crate) const ALWAYS_VISIBLE: i64 = 0x4000;
const DEFAULT_BEHAVIOUR: i64 = 0x1_0000;
const NO_LABEL: i64 = 0x8_0000;
const HIDDEN: i64 = 0x100_0000;
const SPARES_CIVILIANS: i64 = 0x200_0000;
const CIVILIAN: i64 = 0x400_0000;

/// What a party without anybody shows of itself, and what each person adds. Somebody on a horse or a hero counts as
/// three.
const SHOWS: f32 = 0.4;
const SHOWS_BY_PERSON: f32 = 0.02;
const SHOWS_MORE: i64 = 3;

/// A party that is seen comes into sight by so much an hour, and one that is not seen any more goes by so much.
const APPEARS: f64 = 30.0;
const FADES: f64 = 5.0;
/// What always is on the map is told to the module once it is this near, in shares of how far the player sees, and
/// again when it is that far.
const FOUND: f32 = 0.5;
const LOST: f32 = 2.0;

/// Hours until a party thinks again, and by how much more that varies. Cattle think ten times as often.
const THINKS: f64 = 0.25;
const THINKS_VARIES: f64 = 0.15;
const CATTLE_THINKS: f64 = 0.1;
/// Others that one looks at each time.
const MOST_NOTICED: usize = 32;

/// How much what somebody wants has to count for him to forget his orders.
const CARES: f32 = 0.15;
const CARES_VARIES: f32 = 0.05;
/// Of a hundred times that somebody on patrol thinks, he stands still so often.
const STANDS: f64 = 0.25;
/// Relations between this and its opposite are neither good nor bad.
const EVEN: f32 = 0.01;
/// Whoever is faster by this gets away.
const GETS_AWAY: f32 = 0.05;

/// What counts of a party when it is weighed against others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mind {
    strength: f32,
    /// Units an hour that it could go on good ground by day.
    speed: f32,
    courage: i64,
    aggressiveness: i64,
    is_bandit: bool,
    /// Shares: how much it does by itself, how gladly it helps, and what bandits see in it.
    initiative: f32,
    helpfulness: f32,
    attraction: f32,
    marshal: bool,
    is_static: bool,
    is_attached: bool,
}

/// Somebody who was noticed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Noticed {
    mind: Mind,
    far: f32,
    /// From -1 to 1.
    relation: f32,
    fights: bool,
    /// Those against whom it fights: how strong they are, and what the one who thinks has with them.
    opponent: Option<(f32, f32)>,
    /// The one who thinks spares it, or lets it be for a while.
    is_spared: bool,
    /// It runs away from him.
    runs: bool,
    /// He was about to take part in its battle anyway.
    was_wanted: bool,
}

/// How much somebody wants to attack and to flee each other one.
fn weigh(me: &Mind, all: &[Noticed]) -> Vec<[f32; 2]> {
    let strong = |one: &Noticed| one.mind.strength * if one.fights { 0.9 } else { 1.0 };
    let sum = |counts: &dyn Fn(f32) -> bool| {
        all.iter().filter(|one| counts(one.relation)).map(strong).sum::<f32>()
    };
    let friends = 0.1 + me.strength + sum(&|relation| relation > EVEN);
    let enemies = sum(&|relation| relation < -EVEN);
    // Nobody is so strong that this is no number.
    let outlook = if enemies > 0.0 { friends / enemies } else { 1e9 };
    all.iter().map(|one| weigh_one(me, one, outlook)).collect()
}

fn weigh_one(me: &Mind, one: &Noticed, outlook: f32) -> [f32; 2] {
    let them = &one.mind;
    let bold = if me.courage == 0 { 1.0 } else { me.courage as f32 / 8.0 };
    let stronger = me.strength / them.strength.max(1.0);
    let odds = bold * (0.8 * outlook + 0.2 * stronger) * stronger.powf(0.25) * 1.05;
    let odds = odds.clamp(0.2, 5.0) * if one.fights { me.helpfulness } else { 1.0 };
    let near = (3.0 / one.far.max(1e-3)).sqrt().clamp(0.6, 2.0);
    let faster = (me.speed / (them.speed + 0.01).max(0.01)).clamp(0.5, 1.1);

    let mut attack = me.aggressiveness as f32 / 8.0 * -one.relation * odds * near * faster;
    if one.relation < 0.0 && me.is_bandit {
        attack = attack.max(them.attraction * faster * odds * near);
    }
    if let Some((strength, _)) = one.opponent
        && them.strength * 3.0 < strength
    {
        attack *= 2.0 * them.strength / strength;
    }
    if me.initiative < 0.51 && !one.fights {
        attack *= 0.1;
    }
    let fights_an_enemy = one.opponent.is_some_and(|(_, relation)| relation < 0.0);
    if one.is_spared || fights_an_enemy || odds < 1.0 / bold {
        attack = 0.0;
    } else if them.speed > me.speed + GETS_AWAY && attack > 0.01 && !one.fights && one.runs {
        attack *= 0.1;
    }
    if !one.was_wanted {
        attack *= match odds {
            _ if !me.marshal || odds > 4.8 => me.initiative,
            _ if odds > 3.6 => me.initiative.powf(0.5),
            _ if odds > 1.8 => me.initiative.powf(0.25),
            _ => 1.0,
        };
    }

    let is_danger = one.relation < -EVEN
        && odds < 1.0
        && them.aggressiveness > 0
        && !them.is_static
        && !one.fights
        && !them.is_attached;
    let mut flee = if is_danger { (1.0 - one.relation) * near / (odds * odds) - 1.0 } else { 0.0 };
    if !one.was_wanted && !me.marshal {
        flee *= me.initiative;
    }
    [attack, flee]
}

impl Machine {
    /// Units that a party sees now.
    fn sight_of(&mut self, number: i64) -> f32 {
        let skill = self.party_skill(number, SPOTTING).unwrap_or(0).max(0) as f32;
        let rules = &self.rules.map;
        let night = if self.is_night() { rules.sight_night } else { 1.0 };
        rules.sight * (1.0 + skill * rules.spotting) * night
    }

    /// The share of that from which a party is seen.
    fn shows(&self, party: &Party, number: i64) -> f32 {
        if self.fighting.contains(&number) {
            return 1.0;
        }
        let stands_out = |troop: i64| {
            let own = self.state.campaign.troop(troop);
            own.is_some_and(|own| own.is_hero() || own.is_mounted())
        };
        let count = party.members.iter().fold(0i64, |sum, stack| {
            let more = if stands_out(stack.troop) { SHOWS_MORE } else { 1 };
            sum.saturating_add(stack.count.saturating_mul(more))
        });
        (SHOWS + SHOWS_BY_PERSON * count as f32).clamp(0.0, 1.0)
    }

    /// Whether the module lets one party see another one.
    fn may_see(&mut self, one: i64, other: i64) -> bool {
        self.told_by("game_check_party_sees_party", &[one, other]) != Some(0)
    }

    /// Tells the module whom the player has begun to see, and whom he has lost out of sight.
    pub(crate) fn see(&mut self, hours: f64) {
        let main = self.state.campaign.main_party;
        let Some(player) = self.state.campaign.main().map(|party| party.place) else { return };
        let range = self.sight_of(main);
        for number in 0..self.state.campaign.parties.len() as i64 {
            let Some(party) = self.state.campaign.party(number) else { continue };
            let is_out = party.flags & (DISABLED | HIDDEN) == 0 && party.attached_to.is_none();
            if number == main || !is_out {
                continue;
            }
            let far = (party.place[0] - player[0]).hypot(party.place[1] - player[1]);
            let (always, seen) = (party.flags & ALWAYS_VISIBLE != 0, party.seen);
            let sees = if always {
                far <= range * if seen { LOST } else { FOUND }
            } else {
                far <= range
                    && far <= range * self.shows(party, number)
                    && self.may_see(main, number)
            };
            let Some(party) = self.state.campaign.party_mut(number) else { continue };
            let comes = if always || sees { APPEARS } else { -FADES };
            party.opacity = (f64::from(party.opacity) + comes * hours).clamp(0.0, 1.0) as f32;
            party.seen = sees;
            if sees != seen {
                let told =
                    if sees { "game_event_detect_party" } else { "game_event_undetect_party" };
                self.tell_module(told, &[number]);
            }
        }
    }

    /// What a party and all that are attached to it are worth in a fight, by the levels of those who can fight.
    fn strength(&self, number: i64) -> f32 {
        let campaign = &self.state.campaign;
        let group = self.with_guests(number);
        let stacks = group.iter().filter_map(|one| campaign.party(*one)).flat_map(|p| &p.members);
        let worth = stacks.map(|stack| {
            let Some(own) = campaign.troop(stack.troop) else { return 0.0 };
            let able = match own.is_hero() {
                true => i64::from(!own.is_wounded(stack.troop, &self.rules)),
                false => stack.count - stack.wounded,
            };
            let level = own.level as f32 + 12.0;
            level * level / 100.0 * able.max(0) as f32
        });
        worth.sum()
    }

    fn mind(&self, number: i64) -> Mind {
        let Some(party) = self.state.campaign.party(number) else { return Mind::default() };
        Mind {
            strength: self.strength(number),
            speed: party.speed * party.share.max(0) as f32 / 100.0,
            courage: party.courage,
            aggressiveness: party.aggressiveness,
            is_bandit: party.is_bandit,
            initiative: (party.initiative as f32 / 100.0).clamp(0.0, 1.0),
            helpfulness: (party.helpfulness as f32 / 100.0).clamp(0.0, 99.99),
            attraction: party.attraction as f32 / 100.0,
            marshal: party.marshal,
            is_static: party.is_static(),
            is_attached: party.attached_to.is_some(),
        }
    }

    /// Whom a party notices, by their numbers.
    fn notice(&mut self, number: i64) -> Vec<i64> {
        let Some((place, ship)) = self.state.campaign.party(number).map(|p| (p.place, p.is_ship()))
        else {
            return vec![];
        };
        let range = self.sight_of(number);
        let main = self.state.campaign.main_party;
        let hides = self.state.campaign.rest.is_some_and(|rest| !rest.attackable);
        let mut out = vec![];
        for other in 0..self.state.campaign.parties.len() as i64 {
            let Some(them) = self.state.campaign.party(other) else { continue };
            let is_out = them.moves()
                && them.flags & (NO_LABEL | HIDDEN) == 0
                && them.acts().0 != behaviour::IN_TOWN;
            if other == number || !is_out || other == main && hides {
                continue;
            }
            let far: f32 = [0, 1, 2].map(|i| (them.place[i] - place[i]).powi(2)).iter().sum();
            let far = far.sqrt();
            if far >= range || self.kind_at(them.place) != Kind::of(ship) {
                continue;
            }
            if self.fighting.contains(&other) {
                let battle = self.battle_of(other).map(|at| self.state.campaign.battles[at]);
                let defends = battle.and_then(|battle| self.state.campaign.party(battle.defender));
                if defends.is_some_and(Party::is_static) {
                    continue;
                }
            } else if far >= range * self.shows(them, other) {
                continue;
            }
            if self.may_see(number, other) {
                out.push(other);
                if out.len() == MOST_NOTICED {
                    break;
                }
            }
        }
        out
    }

    /// What somebody who thinks has to know about another one.
    fn regard(&self, number: i64, other: i64) -> Option<Noticed> {
        let campaign = &self.state.campaign;
        let (me, them) = (campaign.party(number)?, campaign.party(other)?);
        let relation = |party: &Party| campaign.relation(me.faction, party.faction) as f32 / 100.0;
        let battle = self.battle_of(other).map(|at| campaign.battles[at]);
        let against = battle.and_then(|_| {
            let against = self.opponent(other);
            Some((self.strength(against), relation(campaign.party(against)?)))
        });
        let ignores = me.ignores_player_until > campaign.hours;
        let is_ignored = other == campaign.main_party || them.ignored_with_player > 0;
        let civil = me.flags & SPARES_CIVILIANS != 0 && them.flags & CIVILIAN != 0;
        let way = [0, 1].map(|i| them.place[i] - me.place[i]);
        let far = way[0].hypot(way[1]);
        let (sin, cos) = them.facing.sin_cos();
        let up = them.place[2] - me.place[2];
        let wanted = campaign.party(me.object).map(|party| party.attached_to.unwrap_or(me.object));
        Some(Noticed {
            mind: self.mind(other),
            far: far.hypot(up),
            relation: relation(them),
            fights: battle.is_some(),
            opponent: against,
            is_spared: civil || ignores && is_ignored,
            runs: (way[1] * cos - way[0] * sin) / far.max(1e-6) > 0.8,
            was_wanted: battle.is_some_and(|battle| {
                [battle.attacker, battle.defender].iter().any(|side| Some(*side) == wanted)
            }),
        })
    }

    /// A party looks around and decides whether to go on with its orders, to attack somebody or to flee.
    pub(crate) fn think(&mut self, number: i64) {
        let Some(party) = self.state.campaign.party(number) else { return };
        let (does, _) = party.acts();
        let pause = THINKS + THINKS_VARIES * self.state.dice();
        let pause = if does == behaviour::DRIVEN { pause * CATTLE_THINKS } else { pause };
        let now = self.state.campaign.hours;
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.thinks_at, party.pause) = (now + pause, pause as f32);
        }
        self.pace_party(number);
        if STAYS.contains(&does) || self.fighting.contains(&number) {
            return;
        }
        let noticed = self.notice(number);
        let known: Vec<_> =
            noticed.iter().filter_map(|one| Some((*one, self.regard(number, *one)?))).collect();
        let me = self.mind(number);
        let weighed = weigh(&me, &known.iter().map(|(_, own)| *own).collect::<Vec<_>>());
        let mut best: Option<(f32, i64, i64)> = None;
        for ((other, _), [attack, flee]) in known.iter().zip(weighed) {
            let (counts, does) =
                if flee > attack { (flee, behaviour::AVOID) } else { (attack, behaviour::ATTACK) };
            if counts > 0.0 && me.strength > 0.0 && best.is_none_or(|(most, ..)| counts > most) {
                best = Some((counts, does, *other));
            }
        }
        let cares = CARES + CARES_VARIES * self.state.dice() as f32;
        let stands = self.state.dice() < STANDS;
        let campaign = &self.state.campaign;
        let Some(party) = campaign.party(number) else { return };
        let wants = best.map(|(_, does, other)| (does, other));
        let is_moved = best.is_some_and(|(counts, ..)| counts >= cares)
            && party.flags & DEFAULT_BEHAVIOUR == 0;
        let object = campaign.party(party.object).filter(|object| {
            object.flags & (DISABLED | HIDDEN) == 0
                && object.attached_to.is_none()
                && object.acts().0 != behaviour::IN_TOWN
        });
        let is_gone = party.behaviour == behaviour::ATTACK && object.is_none();
        let turned = match party.behaviour {
            _ if is_moved || is_gone && wants.is_some() => wants,
            // It stays around where it has lost him.
            _ if is_gone => Some((behaviour::PATROL_PLACE, -1)),
            behaviour::PATROL_PLACE | behaviour::PATROL_PARTY if stands => {
                Some((behaviour::HOLD, -1))
            }
            _ => None,
        };
        if let Some(party) = self.state.campaign.party_mut(number) {
            if is_gone && party.acts().0 != behaviour::PATROL_PLACE {
                party.target = [party.place[0], party.place[1]];
            }
            party.turn_to(turned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mind(strength: f32) -> Mind {
        let (initiative, helpfulness) = (1.0, 1.0);
        let (courage, aggressiveness) = (8, 8);
        Mind {
            strength,
            speed: 5.0,
            courage,
            aggressiveness,
            initiative,
            helpfulness,
            ..Mind::default()
        }
    }

    fn enemy(strength: f32) -> Noticed {
        Noticed { mind: mind(strength), far: 3.0, relation: -1.0, ..Noticed::default() }
    }

    fn one(me: Mind, other: Noticed) -> [f32; 2] {
        weigh(&me, &[other])[0]
    }

    /// Worked out by hand from the rule.
    #[test]
    fn whoever_is_stronger_attacks_and_whoever_is_weaker_flees() {
        let near =
            |found: f32, wanted: f32| assert!((found - wanted).abs() < 1e-3, "{found} {wanted}");
        // Twice as strong: 0.8 * 40.1 / 20 + 0.2 * 2 = 2.004, times the fourth root of 2 and 1.05.
        let [attack, flee] = one(mind(40.0), enemy(20.0));
        near(attack, 2.5023 * 5.0 / 5.01);
        near(flee, 0.0);
        // Half as strong: 0.8 * 20.1 / 40 + 0.2 * 0.5 = 0.502.
        let odds = 0.502 * 0.5f32.powf(0.25) * 1.05;
        let [attack, flee] = one(mind(20.0), enemy(40.0));
        near(attack, 0.0);
        near(flee, 2.0 / (odds * odds) - 1.0);
    }

    #[test]
    fn some_are_left_alone() {
        let me = mind(40.0);
        let spared = [
            Noticed { is_spared: true, ..enemy(20.0) },
            Noticed { fights: true, opponent: Some((5.0, -1.0)), ..enemy(20.0) },
            Noticed { relation: 0.5, ..enemy(20.0) },
        ];
        spared.iter().for_each(|other| assert!(one(me, *other)[0] <= 0.0, "{other:?}"));
        let [usual, _] = one(me, enemy(20.0));
        let fast = Mind { speed: 5.1, ..mind(20.0) };
        let [away, _] = one(me, Noticed { mind: fast, runs: true, ..enemy(20.0) });
        assert!(away < usual * 0.11);
        // Somebody timid wants to be much stronger.
        assert_eq!(one(Mind { courage: 4, ..mind(40.0) }, enemy(20.0))[0], 0.0);
    }

    #[test]
    fn bandits_look_at_what_somebody_has() {
        let robber = Mind { is_bandit: true, aggressiveness: 0, ..mind(40.0) };
        let rich = Noticed { mind: Mind { attraction: 1.0, ..mind(20.0) }, ..enemy(20.0) };
        assert!(one(robber, rich)[0] > 1.0);
        assert_eq!(one(robber, enemy(20.0))[0], 0.0);
    }
}
