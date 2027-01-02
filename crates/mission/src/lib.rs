//! People, horses and teams in a scene, by the rules and the files of the original.
//!
//! What somebody does comes from `actions.txt` and the clips that it names. He has two [`Channel`]s, one
//! for the whole body or the legs and one for the upper body, and [`Skeleton`] mixes them into a pose.
//!
//! The names of flags and fields are those of the module system of TaleWorlds and of the source of the
//! Warband Script Enhancer; `docs/provenance.md` lists both.

mod actions;
mod agents;
pub mod aiming;
mod book;
mod channel;
mod contact;
pub mod damage;
mod dress;
mod extras;
mod fight;
mod hands;
pub mod horses;
mod items;
mod law;
mod leaps;
pub mod melee;
mod mind;
mod mission;
mod mount;
mod moves;
mod onward;
mod past;
mod paths;
mod react;
mod ride;
mod rules;
mod shape;
mod shoot;
mod skeleton;
mod step;
mod things;
pub mod walking;

pub use actions::{Action, Actions, Flags, Master, Part, PartFlags, RiderTurn};
pub use agents::{
    Able, Act, AgentId, Agents, Arrival, Attack, Body, CARRIES, Carried, Defence, Doing, Factors,
    Frame, Gear, ITEM_SLOTS, Kind, Life, Mind, Origin, Riding, Side, Status, WEAPON_SLOTS,
};
pub use channel::{Channel, Happens, Held, PARAMETERS, Paces, Rest, Start};
pub use extras::{Extras, MESHES, MOST_CHANGED, MOST_CHANGED_OF_ALL, Meshed, TURNS, Turn};
pub use fight::{Blow, Blows, Effect, FIGHTING, Fighting, Figure, How, Swing, Way};
pub use hands::{Carry, Draws, Handled, PutsAway};
pub use items::{CHANGES, Damage, HORSE_CHANGES, Hurts, Item, ItemKind, ItemType, itp};
pub use law::Law;
pub use leaps::Leaps;
pub use mind::{THINKING, Thinking, Thought, behavior};
pub use mission::{
    DIVISIONS, Eases, Entry, MOST_AGENTS, MOST_BLOWS, Mission, Orders, Rulebook, TEAMS, Team,
};
pub use mount::Mounts;
pub use moves::{Going, Moves};
pub use onward::Stride;
pub use paths::Paths;
pub use ride::TWIST;
pub use ride::{Horses, RIDING};
pub use rules::{About, Question, RULES, Rule, Value};
pub use shape::{Capsule, capsules};
pub use shoot::{Flight, Missile, SHOOTING, Shooting};
pub use skeleton::{Clips, Pose, Section, Sections, Skeleton};
pub use step::{
    ChargeLaw, Control, DamageLaw, Footing, Ground, Laws, Level, STEP, ShotLaw, SpeedLaw, Touch,
    Under, WALKING, Walk, Walking, each, each_hard, each_mut, take_part,
};
pub use things::{
    Deform, Fade, Look, MOST_THINGS, Moving, Occurs, Paints, PropKind, Sort, Standing, Struck,
    Thing, ThingId, Things, Tumbles, Using, on_what, stands_on,
};

/// The settings of the engine that WSE2 writes down, with their values in the original.
pub(crate) const CONFIG: &str = "rgl_config.ini";

/// What modules, plugins and players can change about missions.
pub fn parameters() -> [&'static [openwarband_table::Parameter]; 6] {
    [&PARAMETERS, &WALKING, &FIGHTING, &SHOOTING, &RIDING, &THINKING]
}
