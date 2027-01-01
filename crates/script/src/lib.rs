//! Runs the scripts of a module by the rules of the original.
//!
//! ```
//! use openwarband_module::Block;
//! use openwarband_script::{Machine, Program, State, Texts};
//!
//! // Adds 2 to register 0 three times.
//! let mut block = Block::default();
//! let (local, register) = (17 << 56, 1 << 56);
//! block.push(6, [local, 0, 3]);
//! block.push(2105, [register, 2]);
//! block.push(3, []);
//! let mut program = Program::default();
//! let part = program.add("thrice", &block);
//! let mut machine = Machine::new(program, Texts::default(), State::default());
//! assert!(machine.run(part, &[]));
//! assert_eq!(machine.state.registers[0], 6);
//! ```

mod agents;
mod answers;
mod armies;
mod asks;
mod battle;
mod campaign;
mod chance;
mod clock;
mod containers;
mod decide;
mod deeds;
mod editing;
mod expression;
mod extras;
mod faces;
mod files;
mod floats;
mod ground;
mod guest;
mod hooks;
mod hours;
mod idle;
mod items;
mod laws;
mod letters;
mod levels;
mod lua;
mod machine;
mod manage;
mod map;
mod md5;
mod menus;
mod minds;
mod numbers;
mod objects;
mod online;
mod operation;
mod outside;
mod pace;
mod parameters;
mod parties;
mod pieces;
mod places;
mod program;
mod props;
mod realms;
mod requests;
mod room;
mod rounds;
mod save;
mod scenes;
mod screens;
mod shots;
mod shown;
mod sight;
mod sites;
mod slots;
mod state;
mod steps;
mod strings;
mod tableaus;
mod talks;
mod teams;
mod text;
mod trade;
mod travel;
mod triggers;
mod troops;
mod visit;
mod wishes;
mod words;
mod world;

pub use answers::Answers;
pub use asks::{CAMP, MissionOption};
pub use battle::{Pressed, Record, Stage, Template as MissionTemplate};
pub use campaign::{
    AT_HAND, About, Campaign, Data, Faction, Item, Line, Names, Next, Party, Quest, Skill, Stack,
    Template, Thing, Troop,
};
pub use decide::{Decider, RuleHook};
pub use editing::Editing;
pub use faces::Face;
pub use guest::{Received, Struck};
pub use hooks::{Enter, HookId, Loading, Operate, OperationHook, ScriptHook, TriggerHook};
pub use items::ItemPart;
pub use laws::{CampaignLaws, DnaLaw, ShareLaw, TeachLaw};
pub use letters::MailPart;
pub use lua::{Functions, Lua, LuaValue};
pub use machine::{
    Called, Event, Handed, MOST_NAME, Machine, Missing, Mistake, Source, Stopped, Texts,
};
pub use manage::{Ability, DEEDS, Deed, Rank, Slot};
pub use map::{Ground, Map};
pub use menus::{Choice, Menu, Tableau};
pub use online::{
    Ban, Chat, Hosting, MOST_PLAYERS, Mail, Newcomer, Online, Player, Role, Seat, Setting, Tally,
    To,
};
pub use openwarband_module::{Folder, Layers, Translation};
pub use operation::{Operation, Parameter, named, operation, operations};
pub use outside::{Keys, Options};
pub use parameters::{LEVELS, MAP, MapRules, PARAMETERS, PRICES, Rules};
pub use program::{Part, Program};
pub use requests::Request;
pub use save::layers_of;
pub use scenes::Touching;
pub use shown::{Making, Met, Shown};
pub use sight::{Burst, Eye, Flow, Hanging, Holder, Hung, Sight, Skies, Weather};
pub use state::{Kind, Position, Slots, State};
pub use tableaus::{Added, Dress, Repainted};
pub use talks::{Answer, Speaker, Talk};
pub use travel::{Aim, Battle, Rest, Seen};
pub use triggers::{Happened, Place};
pub use visit::Question;
pub use wishes::{is_address, is_file_name};

/// What the engine can do.
const OPERATIONS: [&[(&str, machine::Does)]; 41] = [
    agents::FACTORS.as_flattened(),
    agents::OPERATIONS,
    armies::OPERATIONS,
    clock::OPERATIONS,
    containers::OPERATIONS,
    deeds::OPERATIONS,
    editing::OPERATIONS,
    extras::OPERATIONS,
    faces::OPERATIONS,
    floats::OPERATIONS,
    ground::OPERATIONS,
    items::OPERATIONS,
    letters::OPERATIONS,
    lua::OPERATIONS,
    menus::OPERATIONS,
    numbers::OPERATIONS,
    online::OPERATIONS,
    outside::OPERATIONS,
    parties::OPERATIONS,
    pieces::OPERATIONS,
    places::OPERATIONS,
    props::OPERATIONS,
    realms::OPERATIONS,
    requests::OPERATIONS,
    scenes::OPERATIONS,
    screens::OPERATIONS,
    shown::OPERATIONS,
    sight::OPERATIONS,
    sites::OPERATIONS,
    slots::OPERATIONS,
    strings::OPERATIONS,
    tableaus::OPERATIONS,
    talks::OPERATIONS,
    teams::OPERATIONS,
    triggers::OPERATIONS,
    troops::OPERATIONS,
    shots::OPERATIONS,
    visit::OPERATIONS,
    wishes::OPERATIONS,
    words::OPERATIONS,
    world::OPERATIONS,
];

/// Whether an operation belongs to menus, talks and what else the player has in front of him.
pub fn is_of_menus(name: &str) -> bool {
    let all = [menus::OPERATIONS, shown::OPERATIONS, talks::OPERATIONS];
    all.into_iter().flatten().any(|(own, _)| *own == name)
}

/// Whether an operation belongs to a battle or a visit, so that it does something only while one goes on.
pub fn is_of_missions(name: &str) -> bool {
    let all = [
        agents::OPERATIONS,
        agents::FACTORS.as_flattened(),
        armies::OPERATIONS,
        props::OPERATIONS,
        ground::OPERATIONS,
        sight::OPERATIONS,
        teams::OPERATIONS,
    ];
    matches!(name, "try_for_agents" | "try_for_prop_instances")
        || all.into_iter().flatten().any(|(own, _)| *own == name)
}

/// Loops over things that the engine has. The functions give the thing behind the last one, or the first one.
/// Whatever they pick from, such as people near a place, they read from the values of the loop. The flag says
/// whether the first of these values is the variable for the number of the thing.
const LOOPS: &[(&str, bool, machine::Next)] = &[
    ("try_for_parties", true, |m, _, last| m.state.campaign.party_after(last)),
    ("try_for_agents", true, teams::EACH_AGENT),
    ("try_for_players", true, online::next_player),
    ("try_for_prop_instances", true, props::EACH_THING),
    ("try_for_dict_keys", false, containers::next_key),
];
