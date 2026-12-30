//! What another engine has decided at random.
//!
//! Some operations leave a part to chance within the engine, such as how many people a new party has. To
//! compare two engines, one of them has to do what the other one has done. The list is written by a copy of
//! a module that the example `measured` of `openwarband-module` makes, which also says what the records
//! mean.

use crate::campaign::{Stack, Thing};
use std::collections::VecDeque;

/// A record: what it is, and its numbers.
type Record = (u32, Vec<i64>);

/// Records of the engine's decisions, in their order.
#[derive(Clone, Debug, Default)]
pub struct Answers(VecDeque<Record>);

/// A party after something has happened to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Decided {
    pub party: i64,
    pub template: i64,
    pub faction: i64,
    /// In units of the multiplier.
    pub place: [i64; 2],
    pub members: Vec<Stack>,
    pub prisoners: Vec<Stack>,
    /// Troop, level and experience.
    pub heroes: Vec<[i64; 3]>,
}

const PLACE: u32 = 50;
const PARTY: u32 = 51;
const PARTY_PLACE: u32 = 52;
const MEMBER: u32 = 53;
const PRISONER: u32 = 54;
const WOUNDED: u32 = 55;
const BAGGAGE: u32 = 56;
const HERO: u32 = 57;

impl Answers {
    /// Takes the decisions out of a list of all records, one on a line.
    pub fn read(text: &str) -> Self {
        let record = |line: &str| {
            let mut words = line.split(' ');
            let kind = words.next()?.parse().ok().filter(|kind| (PLACE..=HERO).contains(kind))?;
            Some((kind, words.map(str::parse).collect::<Result<_, _>>().ok()?))
        };
        Self(text.lines().filter_map(record).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The next record, if it is of this kind and about this one.
    fn next(&mut self, kind: u32, about: Option<i64>) -> Option<Vec<i64>> {
        let (known, numbers) = self.0.front()?;
        let fits = *known == kind && about.is_none_or(|about| numbers.first() == Some(&about));
        if fits { self.0.pop_front().map(|(_, numbers)| numbers) } else { None }
    }

    pub(crate) fn place(&mut self) -> Option<[i64; 2]> {
        self.next(PLACE, None)?.try_into().ok()
    }

    /// A party with everything in it. Whoever asks for one that is known gives its number.
    pub(crate) fn party(&mut self, number: Option<i64>) -> Option<Decided> {
        let [party, template, faction] = self.next(PARTY, number)?.try_into().ok()?;
        let mut found = Decided { party, template, faction, ..Decided::default() };
        let place = self.next(PARTY_PLACE, Some(party));
        if let Some([_, x, y]) = place.and_then(|numbers| <[i64; 3]>::try_from(numbers).ok()) {
            found.place = [x, y];
        }
        while let Some((kind, numbers)) = self.0.front() {
            match (kind, &numbers[..]) {
                (&MEMBER, &[of, _, troop, count]) if of == party => {
                    found.members.push(Stack { troop, count, ..Stack::default() });
                }
                (&PRISONER, &[of, _, troop, count]) if of == party => {
                    found.prisoners.push(Stack { troop, count, ..Stack::default() });
                }
                (&WOUNDED, &[of, _, wounded]) if of == party => {
                    if let Some(last) = found.members.last_mut() {
                        last.wounded = wounded;
                    }
                }
                (&HERO, &[troop, level, experience]) => {
                    found.heroes.push([troop, level, experience]);
                }
                _ => break,
            }
            self.0.pop_front();
        }
        Some(found)
    }

    /// Everything that a troop has now, with the place of each thing.
    pub(crate) fn baggage(&mut self, troop: i64) -> Vec<(usize, Thing)> {
        let mut found: Vec<(usize, Thing)> = vec![];
        while let Some((BAGGAGE, numbers)) = self.0.front() {
            let &[of, place, item, modifier] = &numbers[..] else { break };
            let Some(place) = usize::try_from(place).ok().filter(|place| *place < 1 << 10) else {
                break;
            };
            // One that begins again belongs to the next time.
            if of != troop || found.last().is_some_and(|(last, _)| *last >= place) {
                break;
            }
            found.push((place, Thing { item, modifier, amount: 0 }));
            self.0.pop_front();
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_in_their_order_and_only_to_who_asks() {
        let text = "2 5 7\n51 240 3 4\n52 240 100 -200\n53 240 0 17 5\n55 240 0 2\n57 213 41 900\n53 240 1 18 6\n54 240 0 19 1\n56 9 0 100 0\n56 9 12 101 3\n56 9 0 102 0\n50 7 8\n1 2 3";
        let mut answers = Answers::read(text);
        assert_eq!(answers.place(), None);
        assert_eq!(answers.party(Some(5)), None);
        let party = answers.party(None).unwrap();
        assert_eq!(
            (party.party, party.template, party.faction, party.place),
            (240, 3, 4, [100, -200])
        );
        let counts: Vec<_> = party.members.iter().map(|s| (s.troop, s.count, s.wounded)).collect();
        assert_eq!(counts, [(17, 5, 2), (18, 6, 0)]);
        assert_eq!((party.prisoners.len(), party.heroes), (1, vec![[213, 41, 900]]));
        assert_eq!(answers.baggage(8), []);
        let places = |found: Vec<(usize, Thing)>| -> Vec<_> {
            found.into_iter().map(|(place, thing)| (place, thing.item)).collect()
        };
        assert_eq!(places(answers.baggage(9)), [(0, 100), (12, 101)]);
        assert_eq!(places(answers.baggage(9)), [(0, 102)]);
        assert_eq!(answers.place(), Some([7, 8]));
        assert!(answers.is_empty());
    }
}
