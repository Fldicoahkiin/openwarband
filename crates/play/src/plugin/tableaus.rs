//! Tableaus on what people of a mission wear.

use super::Host;
use crate::battle::Soldier;
use openwarband_screens::Paintings;
use openwarband_script::Dress;

/// What scripts do to the look of each item of somebody.
pub type Coats = Vec<Dress>;

impl Host {
    /// What scripts do to the items of these people when they are made, in the order of the items, and what is on their
    /// tableaus.
    pub fn coats(&mut self, soldiers: &[Soldier]) -> (Vec<Coats>, Paintings) {
        // Triggers may call functions of plugins, which look at the world.
        let Some(mut module) = self.world_mut().module.take() else { return Default::default() };
        let machine = &mut module.machine;
        let coats: Vec<Coats> = soldiers
            .iter()
            .map(|soldier| {
                let coat = |(place, _): &(usize, String)| machine.dress_worn(soldier.agent, *place);
                soldier.items.iter().map(coat).collect()
            })
            .collect();
        let wanted = coats.iter().flatten().filter_map(|coat| coat.tableau).collect();
        let paintings = machine.painted(wanted, Paintings::new());
        self.world_mut().module = Some(module);
        (coats, paintings)
    }
}
