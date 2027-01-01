//! The window of the party: who goes with the player, his prisoners, and what he can do with them, and beside it
//! another party that people go over to or come from. Who may go, and what it costs, is decided by
//! [`openwarband_script::Dealing`].

use super::{CONTROL, SHIFT, Then, data, flag, number, text};
use crate::Module;
use openwarband_screens::{Data, Datum, Press, put_in};
use openwarband_script::{Dealing, Party as Own, People as Open, PeopleKind, Rank, Stack, Troop};

/// `sf_effects_party` and `sf_inactive` in `header_skills.py`.
const OF_PARTY: i64 = 0x10;
const INACTIVE: i64 = 0x100;

/// Behind the names of presses that cannot be used now.
const OFF: &str = "_";

const BLACK: i64 = 0x000000;
/// The colour of a hero who is wounded.
const WOUNDED: i64 = 0xff0000;

/// People who go or are promoted at once while Shift is held.
const SOME: i64 = 10;

/// Names of the divisions.
const CLASSES: [(&str, &str); 9] = [
    ("ui_group_1", "Infantry"),
    ("ui_group_2", "Archers"),
    ("ui_group_3", "Cavalry"),
    ("ui_group_4", "Unnamed 1"),
    ("ui_group_5", "Unnamed 2"),
    ("ui_group_6", "Unnamed 3"),
    ("ui_group_7", "Unnamed 4"),
    ("ui_group_8", "Unnamed 5"),
    ("ui_group_9", "Unnamed 6"),
];

/// How good morale is, for all below these points, and from the last of them on.
const MORALE: [(i64, &str, &str); 8] = [
    (10, "ui_terrible", "Terrible"),
    (20, "ui_very_low", "Very low"),
    (30, "ui_low", "Low"),
    (40, "ui_below_average", "Below average"),
    (60, "ui_average", "Average"),
    (70, "ui_above_average", "Above average"),
    (80, "ui_high", "High"),
    (90, "ui_very_high", "Very high"),
];
const BEST_MORALE: (&str, &str) = ("ui_excellent", "Excellent");

/// The lists by their names in the state of the page: whether they are those of the player, and of prisoners.
const LISTS: [(&str, bool, bool); 4] = [
    ("member", true, false),
    ("prisoner", true, true),
    ("their", false, false),
    ("their_prisoner", false, true),
];

#[derive(Debug)]
pub(super) struct Party {
    /// Which window it is, and the party on the other side.
    about: (PeopleKind, i64),
    /// The list of divisions lies over it.
    shows_divisions: bool,
}

fn open(module: &Module) -> Option<&Open> {
    match module.machine.dealing() {
        Some(Dealing::People(people)) => Some(people),
        _ => None,
    }
}

fn troop(module: &Module, number: i64) -> Option<&Troop> {
    module.machine.state.campaign.troop(number)
}

fn name_of(module: &Module, number: i64) -> String {
    troop(module, number).map(|own| own.name.trim_end().to_owned()).unwrap_or_default()
}

fn party(module: &Module, number: i64) -> Option<&Own> {
    module.machine.state.campaign.party(number)
}

fn main_party(module: &Module) -> i64 {
    module.machine.state.campaign.main_party
}

fn player(module: &Module) -> i64 {
    module.machine.state.campaign.player_troop
}

fn stacks(party: &Own, prisoners: bool) -> &[Stack] {
    if prisoners { &party.prisoners } else { &party.members }
}

/// The words for how good morale is.
fn morale(module: &Module, value: i64) -> String {
    let level = MORALE.iter().find(|(below, ..)| value < *below);
    let (name, usual) = level.map_or(BEST_MORALE, |(_, name, usual)| (*name, *usual));
    module.word(name, usual)
}

/// The name of a division: the one that the player has given it, or the usual one.
fn class_name(module: &Module, class: i64) -> String {
    let named = module.machine.state.campaign.class_names.get(&class).cloned();
    let (name, usual) = CLASSES[class.clamp(0, CLASSES.len() as i64 - 1) as usize];
    named.unwrap_or_else(|| module.word(name, usual))
}

/// Something of the state of a page.
fn state(module: &Module, page: &str, name: &str) -> String {
    let machine = &module.machine;
    match machine.screens.state(&machine.pages, page, name) {
        Some(Datum::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

/// Chooses a row by its key, or nobody.
fn choose(module: &mut Module, key: impl Into<String>) {
    let machine = &mut *module.machine;
    machine.screens.turn(&machine.pages, "party", data([("chosen", text(key))]));
}

/// The row that the player has chosen.
fn chosen(module: &Module) -> Option<(Rank, Stack)> {
    let other = open(module)?.other;
    let key = state(module, "party", "chosen");
    let (list, at) = key.split_once(' ')?;
    let (_, own, prisoners) = *LISTS.iter().find(|(name, ..)| *name == list)?;
    let number = if own { main_party(module) } else { other };
    let rank = Rank { party: number, prisoners, at: at.parse().ok()? };
    Some((rank, *stacks(party(module, number)?, prisoners).get(rank.at)?))
}

/// The lines of one list.
fn lines(module: &mut Module, (list, own, prisoners): (&str, bool, bool)) -> Vec<Data> {
    let other = open(module).map(|open| open.other);
    let of = if own { Some(main_party(module)) } else { other };
    let of = of.and_then(|number| party(module, number));
    let rows = of.map(|party| stacks(party, prisoners).to_vec()).unwrap_or_default();
    let line = |(at, stack): (usize, &Stack)| {
        let name = name_of(module, stack.troop);
        let rises = own && !prisoners && can_rise(module, at, stack);
        let hero = troop(module, stack.troop).filter(|own| own.is_hero());
        let hurt = hero.is_some_and(|own| own.is_wounded(stack.troop, &module.machine.rules));
        let (form, usual, counts) = match hero {
            Some(own) => {
                let health = (100 - own.hurt).clamp(0, 100);
                match hurt {
                    true => (
                        "ui_button_party_member_hero_percentage_wounded",
                        "%s (%d%% - Wounded)",
                        vec![health],
                    ),
                    false => ("ui_button_party_member_hero_percentage", "%s (%d%%)", vec![health]),
                }
            }
            None if stack.wounded > 0 => (
                "ui_button_party_member_healthy_total",
                "%s (%d/%d)",
                vec![stack.count - stack.wounded, stack.count],
            ),
            None => ("ui_button_party_member_total", "%s (%d)", vec![stack.count]),
        };
        let values = std::iter::once(name).chain(counts.iter().map(i64::to_string));
        let line = put_in(&module.word(form, usual), &values.collect::<Vec<_>>());
        let plus = if rises { " +" } else { "" };
        data([
            ("key", text(format!("{list} {at}"))),
            ("text", text(format!("{line}{plus}"))),
            ("colour", number(if hurt { WOUNDED } else { BLACK })),
        ])
    };
    rows.iter().enumerate().map(line).collect()
}

/// Whether somebody of a stack can become better: soldiers with the experience for it, and heroes with points.
fn can_rise(module: &mut Module, at: usize, stack: &Stack) -> bool {
    match troop(module, stack.troop) {
        Some(own) if own.is_hero() => own.points.iter().any(|points| *points > 0),
        _ => module.machine.upgradeable(main_party(module), at).0 > 0,
    }
}

/// What the best heroes of the party can do for all of it: each hero with the skills in which nobody is better.
fn skills(module: &mut Module) -> Vec<Data> {
    let members = party(module, main_party(module)).map(|own| own.members.clone());
    let heroes = members.unwrap_or_default().into_iter().map(|stack| stack.troop);
    let heroes: Vec<_> =
        heroes.filter(|own| troop(module, *own).is_some_and(Troop::is_hero)).collect();
    let skills = module.machine.data().skills.iter().enumerate().rev();
    let skills = skills.filter(|(_, own)| own.flags & (OF_PARTY | INACTIVE) == OF_PARTY);
    let skills: Vec<_> = skills.map(|(at, own)| (at as i64, own.name.clone())).collect();
    let mut best = vec![vec![]; heroes.len()];
    for (skill, name) in skills {
        let levels = heroes.iter().map(|hero| module.machine.skill_of(*hero, skill));
        let levels: Vec<_> = levels.collect();
        let highest = levels.iter().copied().max().unwrap_or(0);
        if let Some(at) = levels.iter().position(|level| *level == highest && highest > 0) {
            best[at].push((name, highest));
        }
    }
    let line = |said: String, value: i64, is_hero: bool| {
        data([("text", text(said)), ("value", number(value)), ("is_hero", flag(is_hero))])
    };
    let mut lines = vec![];
    for (hero, skills) in heroes.iter().zip(best) {
        lines.push(line(name_of(module, *hero), 0, true));
        let skills = skills.into_iter();
        lines.extend(skills.map(|(name, level)| line(name.trim_end().to_owned(), level, false)));
    }
    lines
}

/// What stands on the button that lets people go, for the side that somebody is on now.
fn words_of_going(
    kind: PeopleKind,
    is_ours: bool,
    prisoners: bool,
) -> (&'static str, &'static str) {
    use PeopleKind::{
        Exchange, ExchangeLeaders, ExchangeWithParty, Give, Hire, Own, OwnInScene, SellPrisoners,
    };
    match (kind, is_ours, prisoners) {
        (Own | OwnInScene, true, _) => ("ui_disband", "Disband"),
        (Own | OwnInScene, false, false) => ("ui_take_back", "Take back"),
        (Own | OwnInScene, false, true) => ("ui_take_prisoner", "Take prisoner"),
        (Exchange | ExchangeLeaders | Give, true, _) => ("ui_give", "Give"),
        (Exchange | ExchangeLeaders | Give, false, _) => ("ui_take", "Take"),
        (SellPrisoners, ..) => ("ui_sell", "Sell"),
        (ExchangeWithParty, true, _) => ("ui_uncapture", "Release"),
        (Hire, ..) | (ExchangeWithParty, false, false) => ("ui_hire", "Hire"),
        (ExchangeWithParty, false, true) => ("ui_capture", "Capture"),
    }
}

impl Party {
    pub fn new(open: &Open) -> Self {
        Self { about: (open.kind, open.other), shows_divisions: false }
    }

    pub fn is_about(&self, open: &Open) -> bool {
        self.about == (open.kind, open.other)
    }

    /// What the page with the divisions is given, if it is open and somebody is chosen.
    pub fn divisions(&self, module: &Module) -> Option<Data> {
        let (_, stack) = chosen(module).filter(|_| self.shows_divisions)?;
        let own = troop(module, stack.troop)?.class;
        let names = (0..CLASSES.len() as i64).map(|class| class_name(module, class));
        let lines = names.map(|name| data([("text", text(name))])).collect();
        Some(data([
            ("divisions", Datum::Lines(lines)),
            ("division", text(class_name(module, own))),
        ]))
    }

    pub fn data(&mut self, module: &mut Module) -> Data {
        let (kind, own) = (self.about.0, main_party(module));
        let sizes = [false, true].map(|prisoners| {
            party(module, own).map_or(0, |party| Own::size(stacks(party, prisoners)))
        });
        let rooms = [false, true].map(|prisoners| module.machine.limit_of(own, prisoners));
        let gold = troop(module, player(module)).map_or(0, |own| own.gold);
        let (money, wages) = (module.machine.money_text(gold), module.machine.total_wage());
        let wages = module.machine.money_text(wages);
        // What the party can do stands there while people are sent away.
        let has_other = !matches!(kind, PeopleKind::Own | PeopleKind::OwnInScene);
        let other = party(module, self.about.1);
        let (their_name, their_prisoners_name) = match kind {
            PeopleKind::ExchangeWithParty => (
                module.word("ui_rescued_prisoners", "Rescued Prisoners"),
                module.word("ui_captured_enemies", "Captured Enemies"),
            ),
            PeopleKind::Exchange | PeopleKind::ExchangeLeaders | PeopleKind::Give => {
                let name = other.map(|own| own.name.trim_end().to_owned());
                (name.unwrap_or_default(), String::new())
            }
            _ => Default::default(),
        };
        let spirit = party(module, own).map_or(0, |own| own.morale as i64);
        let [members, prisoners, mut theirs, mut their_prisoners] =
            LISTS.map(|list| lines(module, list));
        if matches!(kind, PeopleKind::Own | PeopleKind::OwnInScene) {
            (theirs, their_prisoners) = (vec![], vec![]);
        }
        let skills = if has_other { vec![] } else { skills(module) };
        let mut all = data([
            ("kind", number(kind as i64)),
            ("members", Datum::Lines(members)),
            ("prisoners", Datum::Lines(prisoners)),
            ("theirs", Datum::Lines(theirs)),
            ("their_prisoners", Datum::Lines(their_prisoners)),
            ("skills", Datum::Lines(skills)),
            ("size", number(sizes[0])),
            ("room", number(rooms[0])),
            ("prisoner_size", number(sizes[1])),
            ("prisoner_room", number(rooms[1])),
            ("has_other", flag(has_other)),
            ("their_name", text(their_name)),
            ("their_prisoners_name", text(their_prisoners_name)),
            ("party_morale", text(morale(module, spirit))),
            ("money", text(money)),
            ("weekly_cost", text(wages)),
        ]);
        all.extend(self.about_chosen(module));
        all
    }

    /// What stands in the middle about the one who is chosen.
    fn about_chosen(&self, module: &mut Module) -> Data {
        let off = |off: bool| text(if off { OFF } else { "" });
        let nobody = data([
            ("no_up", off(true)),
            ("no_down", off(true)),
            ("no_talk", off(true)),
            ("no_go", off(true)),
            ("has_go", flag(false)),
            ("can_rise", flag(false)),
            ("has_wage", flag(false)),
            ("has_morale", flag(false)),
            ("has_class", flag(false)),
            ("has_upgrades", flag(false)),
        ]);
        let Some((rank, stack)) = chosen(module) else { return nobody };
        let Some(own) = troop(module, stack.troop).cloned() else { return nobody };
        let kind = self.about.0;
        let is_ours = rank.party == main_party(module);
        let is_player = is_ours && !rank.prisoners && stack.troop == player(module);
        let is_member = is_ours && !rank.prisoners;
        let gold = troop(module, player(module)).map_or(0, |own| own.gold);
        let ready = if is_member { module.machine.upgradeable(rank.party, rank.at).0 } else { 0 };
        let cost = if ready > 0 { module.machine.upgrade_cost(stack.troop) } else { 0 };
        let line = |better: i64| {
            let name = text(name_of(module, better));
            data([("text", name), ("cost", number(cost))])
        };
        let ways = own.upgrades.into_iter().filter(|better| *better > 0 && ready > 0);
        let upgrades = ways.map(line).collect();
        let going = module.machine.going(rank);
        let price = match kind {
            PeopleKind::Hire if !is_ours && !rank.prisoners => {
                module.machine.join_cost(stack.troop)
            }
            _ => going.as_ref().copied().unwrap_or(0),
        };
        let note = if ready > 0 && gold < cost {
            module.word("ui_notification_cant_upgrade", "(Can't upgrade: not enough money)")
        } else if is_ours || going.is_ok() {
            String::new()
        } else if module.machine.room(main_party(module), rank.prisoners) < 1 {
            module.word("ui_party_capcity_reached", "(Party capacity reached)")
        } else if kind == PeopleKind::Hire && gold < price {
            module.word("ui_notification_cant_hire", "(Can't hire: not enough money)")
        } else {
            String::new()
        };
        let wage = module.machine.wage(stack.troop, rank.party).to_string();
        let about = match kind {
            PeopleKind::Hire if !is_ours => {
                let form = "Joining cost: %d, Weekly wage: %d";
                put_in(
                    &module.word("ui_joining_cost_weekly_wage", form),
                    &[price.to_string(), wage],
                )
            }
            PeopleKind::SellPrisoners if rank.prisoners => {
                let price = module.machine.prisoner_price(stack.troop);
                let said = |price: i64| {
                    put_in(&module.word("ui_price", "Price: %d"), &[price.to_string()])
                };
                price.map(said).unwrap_or_default()
            }
            _ if rank.prisoners => String::new(),
            _ => put_in(&module.word("ui_weekly_wage", "Weekly wage: %d denars"), &[wage]),
        };
        let spirit = module.machine.morale_of(stack.troop);
        let last = party(module, rank.party).map_or(0, |own| stacks(own, rank.prisoners).len());
        let (going_name, going_usual) = words_of_going(kind, is_ours, rank.prisoners);
        let shows_upgrades = module.machine.data().settings.get("show_troop_upgrades_button");
        let shows_upgrades = shows_upgrades.is_some_and(|value| value.trim() == "1");
        let led = usize::from(!rank.prisoners);
        data([
            ("person", number(stack.troop)),
            ("person_name", text(own.name.trim_end())),
            ("no_up", off(!is_ours || rank.at <= led)),
            ("no_down", off(!is_ours || rank.at < led || rank.at + 1 >= last)),
            ("no_talk", off(is_player || !is_ours || kind != PeopleKind::Own)),
            ("no_go", off(going.is_err())),
            ("has_go", flag(!is_player)),
            ("go_text", text(module.word(going_name, going_usual))),
            ("can_rise", flag(ready > 0)),
            ("ready", number(ready)),
            ("upgrades", Datum::Lines(upgrades)),
            ("note", text(note)),
            ("has_wage", flag(!is_player)),
            ("wage", text(about)),
            ("has_morale", flag(!rank.prisoners)),
            ("morale", text(morale(module, spirit))),
            ("has_class", flag(is_member && !is_player)),
            ("class", text(class_name(module, own.class))),
            ("has_upgrades", flag(shows_upgrades && !own.is_hero())),
        ])
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        match press.name.as_str() {
            // Escape first closes what lies over the window.
            "close" if self.shows_divisions => {
                self.shows_divisions = false;
                return Some(Then::Stays);
            }
            "done" | "close" => {
                let closed = module.machine.close_dealing(false);
                module.say_why(closed);
                return Some(Then::Stays);
            }
            "reset" => {
                choose(module, "");
                let restored = module.machine.restore_people();
                module.say_why(restored);
                return Some(Then::Stays);
            }
            "move_up" | "move_down" | "promote" | "talk_to" | "go_over" | "classify"
            | "rename_class" | "divisions" | "show_upgrades" => {}
            _ => return None,
        }
        let Some((rank, stack)) = chosen(module) else { return Some(Then::Stays) };
        // Ten at once with Shift, and all of them with Control.
        let holds = |keys: [i64; 2]| keys.iter().any(|key| module.machine.keys.down.contains(key));
        let most = match (holds(CONTROL), holds(SHIFT)) {
            (true, _) => stack.count,
            (_, true) => SOME,
            _ => 1,
        };
        let machine = &mut *module.machine;
        let done = match press.name.as_str() {
            "move_up" | "move_down" => {
                let down = if press.name == "move_up" { -1 } else { 1 };
                machine.move_rank(rank, down).map(|at| {
                    let list = if rank.prisoners { "prisoner" } else { "member" };
                    choose(module, format!("{list} {at}"));
                })
            }
            "promote" => {
                // There are buttons for the ways that there are.
                let ways = troop(module, stack.troop).map_or([0; 2], |own| own.upgrades);
                let mut there = (0..ways.len()).filter(|way| ways[*way] > 0);
                let way = there.nth(press.line.unwrap_or(0)).unwrap_or(0);
                let gold = troop(module, player(module)).map_or(0, |own| own.gold.max(0));
                let machine = &mut *module.machine;
                let (ready, _) = machine.upgradeable(rank.party, rank.at);
                // As many as are ready and can be paid for. If that is nobody, one of them says why.
                let paid = gold.checked_div(machine.upgrade_cost(stack.troop)).unwrap_or(ready);
                let count = most.min(ready).min(paid).max(1);
                machine.promote(rank.at, way, count).map(drop)
            }
            "talk_to" => {
                machine.talk_with(rank).and_then(|()| machine.close_dealing(false)).map(drop)
            }
            "classify" => {
                let class = press.line.and_then(|line| i64::try_from(line).ok()).unwrap_or(-1);
                self.shows_divisions = false;
                machine.classify(stack.troop, class)
            }
            "rename_class" => {
                let class = troop(module, stack.troop).map_or(0, |own| own.class);
                let name = state(module, "divisions", "name");
                let machine = &mut *module.machine;
                let closed = data([("renames", text("")), ("name", text(""))]);
                machine.screens.turn(&machine.pages, "divisions", closed);
                machine.rename_class(class, &name)
            }
            "divisions" => {
                self.shows_divisions = true;
                Ok(())
            }
            "show_upgrades" => {
                machine.show_upgrades(stack.troop);
                Ok(())
            }
            _ => machine.go_over(rank, most.min(stack.count)).map(drop),
        };
        // Another row may have come to this place. Nobody is to send the wrong people away with the next press.
        let ways = troop(module, stack.troop).map_or([0; 2], |own| own.upgrades);
        let is_same = chosen(module).is_some_and(|(_, now)| {
            // All of a row may have become something better where it stands.
            now.troop == stack.troop || now.count == stack.count && ways.contains(&now.troop)
        });
        if ["go_over", "promote"].contains(&press.name.as_str()) && !is_same {
            choose(module, "");
        }
        module.say_why(done);
        Some(Then::Stays)
    }
}
