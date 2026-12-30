//! The steps from a code to a ground.

use crate::{Code, Dice, Paint, Terrain, finish, hills, paint, river};
use std::sync::Arc;

/// Changes the ground, and draws random numbers from the dice that all steps share.
pub type Step = Arc<dyn Fn(&mut Terrain, &mut Dice) + Send + Sync>;

/// Steps with their names, in order.
#[derive(Clone)]
pub struct Recipe {
    steps: Vec<(String, Step)>,
}

impl Recipe {
    pub fn empty() -> Self {
        Self { steps: vec![] }
    }

    /// The steps of the original.
    pub fn original() -> Self {
        type Own = fn(&mut Terrain, &mut Dice);
        let steps: [(&str, Own); 16] = [
            ("kinds", finish::kinds),
            ("valleys", hills::valleys),
            ("edge", hills::edge),
            ("hills", hills::hills),
            ("lower", hills::lower),
            ("river", river::river),
            ("smooth", finish::smooth),
            ("normals", finish::normals),
            ("shares", finish::shares),
            ("folds", finish::folds),
            ("rough rock", finish::rough_rock),
            ("squares", finish::squares),
            ("paint", paint::paint),
            ("tint", finish::tint),
            ("planes", finish::planes),
            ("last normals", finish::normals),
        ];
        let steps = steps.map(|(name, step)| (name.to_owned(), Arc::new(step) as Step));
        Self { steps: steps.into() }
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.steps.iter().map(|(name, _)| &**name)
    }

    fn place(&self, name: &str) -> Option<usize> {
        self.names().position(|known| known == name)
    }

    /// Does something else in place of a step. Says whether there is one of this name.
    pub fn replace(&mut self, name: &str, step: Step) -> bool {
        let place = self.place(name);
        place.map(|place| self.steps[place].1 = step).is_some()
    }

    /// Adds a step behind another one, or at the beginning. Says whether there is one of this name.
    pub fn add(&mut self, behind: Option<&str>, name: &str, step: Step) -> bool {
        let place = match behind {
            Some(behind) => self.place(behind).map(|place| place + 1),
            None => Some(0),
        };
        place.map(|place| self.steps.insert(place, (name.to_owned(), step))).is_some()
    }

    /// Leaves out a step. Says whether there was one of this name.
    pub fn leave_out(&mut self, name: &str) -> bool {
        self.place(name).map(|place| self.steps.remove(place)).is_some()
    }

    /// Makes the ground of a code, with what somebody has painted on it.
    pub fn make(&self, code: Code, paint: Option<Paint>) -> Terrain {
        let mut terrain = Terrain::level(code);
        terrain.paint = paint;
        let mut dice = Dice::new(code.seed());
        for (_, step) in &self.steps {
            step(&mut terrain, &mut dice);
        }
        terrain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_can_be_replaced_added_and_left_out() {
        let code = Code::default();
        let mut recipe = Recipe::empty();
        assert!(recipe.add(None, "last", Arc::new(|ground, _| ground.corners[0].height *= 2.0)));
        assert!(recipe.add(None, "first", Arc::new(|ground, _| ground.corners[0].height = 3.0)));
        assert!(!recipe.add(Some("nowhere"), "lost", Arc::new(|_, _| {})));
        assert_eq!(recipe.make(code, None).corners[0].height, 6.0);
        assert!(recipe.replace("last", Arc::new(|ground, _| ground.corners[0].height += 1.0)));
        assert_eq!(recipe.make(code, None).corners[0].height, 4.0);
        assert!(recipe.leave_out("first") && !recipe.leave_out("first"));
        assert_eq!(recipe.names().collect::<Vec<_>>(), ["last"]);
    }
}
