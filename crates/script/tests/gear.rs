//! What troops take from their baggage, beside what the original takes.
//!
//! `OPENWARBAND_GAME` names the folder of the game. `equipment/native.txt` in the folder that `OPENWARBAND_REFERENCE`
//! names has a line for each choice: the number of the troop, the number that it chooses with, the ten places at hand, a
//! `|`, and the baggage up to the last thing in it. Each place is `item:modifier`, and `-1:0` if it is empty. The first
//! line of a troop begins with its things in `troops.txt`, and each of the others with what the line before has left.

use openwarband_script::{AT_HAND, Machine};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn every_troop_takes_what_it_takes_in_the_original() {
    let text =
        std::fs::read_to_string(folder("OPENWARBAND_REFERENCE").join("equipment/native.txt"));
    let mut machine = Machine::open(&folder("OPENWARBAND_GAME").join("Modules/Native")).unwrap();
    let text = text.unwrap();
    let mut others = vec![];
    for line in text.lines() {
        let mut words = line.splitn(3, ' ');
        let (troop, seed) = (words.next().unwrap(), words.next().unwrap());
        let [troop, seed] = [troop, seed].map(|word| word.parse::<i64>().unwrap());
        machine.choose_gear(troop, seed as i32, 0);
        let things = &machine.state.campaign.troops[troop as usize].things;
        let things = things.iter().map(|thing| {
            thing.map_or("-1:0".to_owned(), |own| format!("{}:{}", own.item, own.modifier))
        });
        let (at_hand, mut bag) = {
            let mut all: Vec<String> = things.collect();
            let bag = all.split_off(AT_HAND);
            (all, bag)
        };
        bag.truncate(bag.iter().rposition(|own| own != "-1:0").map_or(0, |last| last + 1));
        let chosen = format!("{} | {}", at_hand.join(" "), bag.join(" "));
        if chosen.trim_end() != words.next().unwrap().trim_end() {
            others.push(format!("{line}\n  here: {chosen}"));
        }
    }
    let count = text.lines().count();
    println!("{} of {count} choices are those of the original", count - others.len());
    assert!(count > 5000 && others.is_empty(), "{}", others.join("\n"));
}
