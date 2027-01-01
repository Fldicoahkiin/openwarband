//! What scripts do, by the rules of WSE2 1.1.5.9.

mod added;
mod agents;
mod armies;
mod asks;
mod bridges;
mod campaign;
mod data;
mod deeds;
mod dressing;
mod edges;
mod events;
mod hits;
mod looks;
mod manage;
mod online;
mod points;
mod props;
mod rules;
mod running;
mod screens;
mod shots;
mod shown;
mod sight;
mod sites;
mod support;
mod tableaus;
mod travel;
mod windows;

/// A number for a call of an operation.
fn handed(number: i64) -> openwarband_script::Handed {
    openwarband_script::Handed::Number(number)
}
