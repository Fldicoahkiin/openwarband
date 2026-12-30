//! Tableaus on what people of a mission wear.

use super::Host;
use crate::battle::Soldier;
use openwarband_screens::Paintings;
use openwarband_script::Place;

/// The tableau of each item of somebody, and its value.
pub type Coats = Vec<Option<(i64, i64)>>;

impl Host {
    /// Runs what the items of these people do when they are made, and gives the tableaus that they wear then, in
    /// the order of the items, with what is on them.
    pub fn coats(&mut self, soldiers: &[Soldier]) -> (Vec<Coats>, Paintings) {
        // Triggers may call functions of plugins, which look at the world.
        let Some(mut module) = self.world_mut().module.take() else { return Default::default() };
        let machine = &mut module.machine;
        let coats: Vec<Coats> = soldiers
            .iter()
            .map(|soldier| {
                let coat = |(place, _): &(usize, String)| {
                    let agents = &machine.mission.as_ref()?.agents;
                    let kind = agents.gear[soldier.agent].items[*place].as_ref()?.kind;
                    let told = [soldier.agent as i64, agents.origins[soldier.agent].troop];
                    machine.tableau_of(Place::Item(kind), &told)
                };
                soldier.items.iter().map(coat).collect()
            })
            .collect();
        let wanted = coats.iter().flatten().flatten().copied().collect();
        let paintings = machine.painted(wanted, Paintings::new());
        self.world_mut().module = Some(module);
        (coats, paintings)
    }
}
