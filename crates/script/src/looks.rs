//! The numbers from which the faces and the things of the player's own soldiers come.
//!
//! As in the original, there is one for each of the first 32 people in each of the first 32 stacks of his party, members
//! before prisoners. Whoever comes into a battle as the third one of a stack has the third number of its row. So rows and
//! places follow what happens to the party.

use crate::{
    campaign::{Party, Stack},
    machine::Machine,
    state::State,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};

pub(crate) const ROWS: usize = 32;
pub(crate) const IN_ROW: usize = 32;

/// `party_add_members` and `party_add_prisoners` give new numbers to all but the last place of a row.
pub(crate) const BY_SCRIPTS: usize = IN_ROW - 1;
/// Whoever goes over in the window of the party gets a new one in any place.
pub(crate) const BY_HAND: usize = IN_ROW;
/// Nobody gets a new number.
pub(crate) const NONE: usize = 0;

/// Numbers go from 0 up to below this.
const NUMBERS: i64 = 1 << 15;

/// All rows, or nothing as long as they have not been drawn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Looks(Vec<[u32; IN_ROW]>);

impl Looks {
    pub(crate) fn get(&self, row: usize, place: usize) -> Option<u32> {
        self.0.get(row)?.get(place).copied()
    }

    fn set(&mut self, row: usize, place: usize, number: u32) {
        let own = self.0.get_mut(row).and_then(|row| row.get_mut(place));
        own.into_iter().for_each(|own| *own = number);
    }
}

/// A stack, as far as rows follow it: whether it is one of prisoners, its troop, and how many are in it.
type Row = (bool, i64, i64);

fn rows_of(party: &Party) -> Vec<Row> {
    let row = |of_prisoners: bool| move |own: &Stack| (of_prisoners, own.troop, own.count);
    let members = party.members.iter().map(row(false));
    members.chain(party.prisoners.iter().map(row(true))).collect()
}

/// Which row each of these had before: the same one if it has the same people, or else the first one with them that no
/// other has come from. Few rows have the same people. `looked` counts how many rows were looked at for that.
fn came_from(before: &[Row], after: &[Row], looked: &mut usize) -> Vec<Option<usize>> {
    let who = |row: &Row| (row.0, row.1);
    let mut places: HashMap<(bool, i64), VecDeque<usize>> = HashMap::new();
    for (at, row) in before.iter().enumerate() {
        places.entry(who(row)).or_default().push_back(at);
    }
    *looked += before.len() + after.len();
    let mut is_free = vec![true; before.len()];
    let find = |(at, row): (usize, &Row)| {
        let stays = before.get(at).is_some_and(|own| who(own) == who(row) && is_free[at]);
        let from = match stays {
            true => Some(at),
            false => {
                let others = places.get_mut(&who(row))?;
                while others.front().is_some_and(|from| !is_free[*from]) {
                    (_, *looked) = (others.pop_front(), *looked + 1);
                }
                others.pop_front()
            }
        };
        from.inspect(|from| is_free[*from] = false)
    };
    after.iter().enumerate().map(find).collect()
}

/// A place of a row, if it has one.
fn place(count: i64) -> usize {
    usize::try_from(count).map_or(0, |count| count.min(IN_ROW))
}

impl State {
    /// The numbers of the player's party. They are drawn when a game begins, and for a saved one that has none.
    pub(crate) fn looks(&mut self) -> &mut Looks {
        if self.campaign.own_dna.0.len() != ROWS {
            self.draw_looks();
        }
        &mut self.campaign.own_dna
    }

    pub(crate) fn draw_looks(&mut self) {
        let rows = (0..ROWS).map(|_| [0; IN_ROW].map(|_: u32| self.draw_look())).collect();
        self.campaign.own_dna = Looks(rows);
    }

    /// The number of a soldier of whom nothing is known.
    pub(crate) fn draw_look(&mut self) -> u32 {
        self.random_between(0, NUMBERS) as u32
    }

    /// Changes who is in a party. In that of the player, the rows follow their stacks, and whoever is new in one of the first
    /// `fresh` places gets another number. Nothing if there is no such party.
    pub(crate) fn change_party<T>(
        &mut self,
        number: i64,
        fresh: usize,
        how: impl FnOnce(&mut Party) -> T,
    ) -> Option<T> {
        if number != self.campaign.main_party {
            return self.campaign.party_mut(number).map(how);
        }
        let before = rows_of(self.campaign.party(number)?);
        self.looks();
        let done = how(self.campaign.party_mut(number)?);
        let after = rows_of(self.campaign.party(number)?);
        if before != after {
            self.follow(&before, &after, fresh);
        }
        Some(done)
    }

    /// A row that is gone makes room for those behind it, and two that have changed places take their numbers along. A new
    /// stack of members gets in before the prisoners, and takes the rows over as they stand there.
    fn follow(&mut self, before: &[Row], after: &[Row], fresh: usize) {
        let from = came_from(before, after, &mut 0);
        let mut is_gone = vec![true; before.len()];
        from.iter().flatten().for_each(|from| is_gone[*from] = false);
        let rows = &mut self.looks().0;
        for gone in (0..before.len().min(ROWS)).rev().filter(|at| is_gone[*at]) {
            rows.copy_within(gone + 1.., gone);
        }
        let stayed: Vec<usize> = from.iter().flatten().copied().collect();
        if stayed.len() == after.len() && !stayed.is_sorted() {
            let known = rows.clone();
            let mut sorted = stayed.clone();
            sorted.sort_unstable();
            for (row, from) in rows.iter_mut().zip(&stayed) {
                let stood = sorted.partition_point(|other| other < from);
                *row = known.get(stood).copied().unwrap_or(*row);
            }
        }
        let was = from.into_iter().map(|from| from.map_or(0, |from| before[from].2));
        for (at, (row, was)) in after.iter().zip(was).enumerate() {
            let places = place(was)..place(row.2).min(fresh);
            for place in places {
                let number = self.draw_look();
                self.looks().set(at, place, number);
            }
        }
    }

    /// The row of a stack, and how many are in it.
    fn row_of(&self, party: i64, of_prisoners: bool, troop: i64) -> Option<(usize, i64)> {
        let rows = rows_of(self.campaign.party(party)?);
        let at = rows.iter().take(ROWS).position(|own| (own.0, own.1) == (of_prisoners, troop))?;
        Some((at, rows[at].2))
    }

    /// Lets so many of a stack become another troop, for so much experience each. The last ones of the stack take their
    /// numbers along. All of them at once become the new troop where they stand, if the party has nobody of it yet.
    pub(crate) fn rise(&mut self, number: i64, stack: usize, better: i64, count: i64, needed: i64) {
        let Some(own) = self.campaign.party_mut(number) else { return };
        let is_known = own.members.iter().any(|own| own.troop == better);
        let Some(from) = own.members.get_mut(stack) else { return };
        let all = from.count;
        if count == all && !is_known {
            (from.troop, from.experience) = (better, 0);
            return;
        }
        let first = self.row_of(number, false, better).map_or(0, |(_, count)| count);
        let of = |n: i64| usize::try_from(n).unwrap_or(IN_ROW);
        let is_own = number == self.campaign.main_party;
        let taken = if is_own { count.min(IN_ROW as i64) } else { 0 };
        let taken = (1..=taken).map(|n| self.looks().get(stack, of(all - n)));
        let taken: Vec<Option<u32>> = taken.collect();
        self.change_party(number, NONE, |party| party.rise(stack, better, count, needed));
        if let Some((row, _)) = self.row_of(number, false, better).filter(|_| is_own) {
            for (look, at) in taken.into_iter().zip(first..) {
                look.into_iter().for_each(|look| self.looks().set(row, of(at), look));
            }
        }
        self.change_party(number, NONE, |party| party.members.retain(|stack| stack.count > 0));
    }

    /// Those who have joined the party of the player stand before everybody else in their rows. Each of these has a number
    /// from which the others of his stack go on counting.
    fn welcome(&mut self, joined: &[(Row, i64)]) {
        let main = self.campaign.main_party;
        for ((of_prisoners, troop, count), first) in joined {
            let Some((row, _)) = self.row_of(main, *of_prisoners, *troop) else { continue };
            let count = place(*count);
            let row = &mut self.looks().0[row];
            row.copy_within(..IN_ROW - count, count);
            let new = row[..count].iter_mut().zip(0..);
            new.for_each(|(own, n)| *own = first.wrapping_add(n) as u32);
        }
    }

    /// What a mission leaves of the rows: the numbers of the dead are gone, and those of the wounded are behind all others of
    /// their stack. `fallen` has the troop, the place in the row, and whether he is dead.
    pub(crate) fn sort_fallen(&mut self, fallen: &[(i64, usize, bool)]) {
        let mut stacks: BTreeMap<i64, Vec<(usize, bool)>> = BTreeMap::new();
        for (troop, place, is_dead) in fallen {
            stacks.entry(*troop).or_default().push((*place, *is_dead));
        }
        for (troop, fallen) in stacks {
            let Some((at, count)) = self.row_of(self.campaign.main_party, false, troop) else {
                continue;
            };
            let known = self.looks().0[at];
            let stands = |n: &usize| fallen.iter().all(|(place, _)| place != n);
            let mut row: Vec<u32> = (0..IN_ROW).filter(stands).map(|n| known[n]).collect();
            let wounded = fallen.iter().filter(|(_, is_dead)| !is_dead);
            let wounded: Vec<u32> =
                wounded.filter_map(|(place, _)| known.get(*place).copied()).collect();
            while row.len() + wounded.len() < IN_ROW {
                let new = self.draw_look();
                row.push(new);
            }
            let behind = place(count).saturating_sub(wounded.len()).min(row.len());
            row.splice(behind..behind, wounded);
            for (place, number) in row.into_iter().enumerate() {
                self.looks().set(at, place, number);
            }
        }
    }
}

impl Machine {
    /// Moves everybody of a party into another one, as members or as prisoners, and takes the empty party away.
    pub(crate) fn join_party(&mut self, party: i64, to: i64, as_prisoners: bool) {
        if party == to || self.state.campaign.party(to).is_none() {
            return;
        }
        let Some(gone) = self.state.campaign.party_mut(party) else { return };
        let (members, prisoners) =
            (std::mem::take(&mut gone.members), std::mem::take(&mut gone.prisoners));
        *gone = Party { active: false, ..Party::default() };
        let law = self.laws.dna.run.clone();
        let mut joined: Vec<(Row, i64)> = vec![];
        for (stacks, were, are) in [(prisoners, true, true), (members, false, as_prisoners)] {
            let stacks = stacks.into_iter().zip(0..);
            joined.extend(
                stacks.map(|(own, at)| {
                    ((are, own.troop, own.count), law(party, at, own.troop, were))
                }),
            );
        }
        self.look(joined.len());
        self.state.change_party(to, NONE, |to| {
            for ((of_prisoners, troop, count), _) in &joined {
                Party::add(to.stacks_mut(*of_prisoners), *troop, *count);
            }
        });
        if to == self.state.campaign.main_party {
            self.state.welcome(&joined);
        }
    }

    /// The number from which the first one of a stack has his face. Nothing for a member of the player's party who stands too
    /// far behind.
    pub(crate) fn first_look(&mut self, party: i64, of_prisoners: bool, at: usize) -> Option<i64> {
        let own = self.state.campaign.party(party)?;
        let stacks = if of_prisoners { &own.prisoners } else { &own.members };
        let (troop, before) =
            (stacks.get(at)?.troop, if of_prisoners { own.members.len() } else { 0 });
        let usual = (self.laws.dna.run)(party, at as i64, troop, of_prisoners);
        if party != self.state.campaign.main_party {
            return Some(usual);
        }
        let known = self.state.looks().get(before + at, 0).map(i64::from);
        known.or(of_prisoners.then_some(usual))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same by looking at all rows for each one.
    fn slowly(before: &[Row], after: &[Row]) -> Vec<Option<usize>> {
        let mut left: Vec<Option<Row>> = before.iter().copied().map(Some).collect();
        let is = |own: Option<&Option<Row>>, row: &Row| {
            own.copied().flatten().is_some_and(|own| (own.0, own.1) == (row.0, row.1))
        };
        let find = |(at, row): (usize, &Row)| {
            let from = match is(left.get(at), row) {
                true => at,
                false => left.iter().position(|own| is(Some(own), row))?,
            };
            left[from] = None;
            Some(from)
        };
        after.iter().enumerate().map(find).collect()
    }

    /// Rows that change by chance: some go, some come, some change places, and some stand there twice.
    fn changes(mut rows: Vec<Row>, seed: &mut u32) -> Vec<Row> {
        let mut draw = |below: usize| {
            *seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
            (*seed >> 8) as usize % below.max(1)
        };
        for _ in 0..1 + draw(40) {
            let (at, other) = (draw(rows.len()), draw(rows.len()));
            match draw(4) {
                0 if !rows.is_empty() => _ = rows.remove(at),
                1 if !rows.is_empty() => rows.swap(at, other),
                2 if !rows.is_empty() => rows[at].2 += 1,
                _ => rows.insert(at, (draw(2) == 1, draw(300) as i64, 1)),
            }
        }
        rows
    }

    #[test]
    fn rows_come_from_where_they_stood_before() {
        let (mut rows, mut seed) = (vec![], 7);
        for _ in 0..600 {
            let after = changes(rows.clone(), &mut seed);
            assert_eq!(came_from(&rows, &after, &mut 0), slowly(&rows, &after));
            rows = after;
        }
        assert!(rows.len() > 64, "{}", rows.len());
    }

    #[test]
    fn many_rows_take_as_much_longer_as_there_are_more_of_them() {
        // Nobody is where he was, and everybody is somebody else, or all are the same.
        let all =
            |count: i64, same: bool| (0..count).map(move |n| (false, if same { 0 } else { n }, 1));
        let looks = |count: i64, same: bool| {
            let before: Vec<Row> = all(count, same).collect();
            let mut after: Vec<Row> = all(count, same).rev().collect();
            after.extend(all(count, true));
            let mut looked = 0;
            came_from(&before, &after, &mut looked);
            looked
        };
        for same in [false, true] {
            let [few, many] = [256, 1024].map(|count| looks(count, same));
            assert!(many <= 4 * few && many <= 4 * 1024, "{same}: {few}, {many}");
        }
    }
}
