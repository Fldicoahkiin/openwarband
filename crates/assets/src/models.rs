//! Which meshes a model is made of. They go by their names alone: `armor`, `armor.1` and `armor.legs` are one
//! model, whichever archives they are in, and `armor.lod2.legs` is a part of how it looks from afar.

use std::collections::HashMap;

/// Levels of detail of a model, from 0 for the finest.
pub(crate) const LEVELS: usize = 5;

/// An archive, and the place of a mesh in it.
pub(crate) type Place = (usize, usize);

#[derive(Default)]
pub(crate) struct Models {
    /// In the order in which their names were first met.
    meshes: Vec<Place>,
    /// Which of them has a name.
    numbers: HashMap<String, usize>,
    parts: HashMap<String, [Vec<usize>; LEVELS]>,
}

/// The models that a mesh of this name is a part of, and of which of their levels.
fn models_of(name: &str) -> impl Iterator<Item = (&str, usize)> {
    let of_others = name.match_indices('.').filter_map(|(at, _)| {
        let level = match name[at + 1..].strip_prefix("lod").and_then(|rest| rest.chars().next()) {
            None => 0,
            Some(number) => number.to_digit(10).filter(|n| (1..LEVELS as u32).contains(n))?,
        };
        Some((&name[..at], level as usize))
    });
    std::iter::once((name, 0)).chain(of_others)
}

impl Models {
    /// Adds a mesh. It takes the place of an earlier one of the same name.
    pub fn add(&mut self, name: &str, place: Place) {
        let name = name.to_ascii_lowercase();
        if let Some(known) = self.numbers.get(&name) {
            self.meshes[*known] = place;
            return;
        }
        let number = self.meshes.len();
        self.meshes.push(place);
        for (model, level) in models_of(&name) {
            self.parts.entry(model.to_owned()).or_default()[level].push(number);
        }
        self.numbers.insert(name, number);
    }

    /// The meshes of a level of a model. None if it has no such level.
    pub fn level(&self, model: &str, level: usize) -> Option<impl Iterator<Item = Place>> {
        let parts = self.parts.get(&model.to_ascii_lowercase())?.get(level)?;
        (!parts.is_empty()).then(|| parts.iter().map(|number| self.meshes[*number]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mesh is known by its place in this list.
    fn models(names: &[&str]) -> Models {
        let mut models = Models::default();
        for (at, name) in names.iter().enumerate() {
            models.add(name, (at, 0));
        }
        models
    }

    fn level(models: &Models, model: &str, level: usize) -> Option<Vec<usize>> {
        Some(models.level(model, level)?.map(|place| place.0).collect())
    }

    #[test]
    fn whatever_follows_a_dot_names_a_part() {
        let all =
            models(&["Legs01", "legs01.Wrapping", "legs01.2", "legs012", "legs01_b.wrapping"]);
        assert_eq!(level(&all, "LEGS01", 0), Some(vec![0, 1, 2]));
        assert_eq!(level(&all, "legs01.wrapping", 0), Some(vec![1]));
        assert_eq!(level(&all, "legs01_b", 0), Some(vec![4]));
        assert_eq!(level(&all, "legs", 0), None);
    }

    #[test]
    fn a_part_of_a_coarse_level_has_its_number_and_anything_behind_it() {
        let names =
            ["coat", "coat.lod1", "coat.LOD1.legs", "coat.lod1b", "coat.lod3.2", "coat.lod"];
        let all = models(&names);
        assert_eq!(level(&all, "coat", 0), Some(vec![0, 5]));
        assert_eq!(level(&all, "coat", 1), Some(vec![1, 2, 3]));
        assert_eq!(level(&all, "coat", 2), None);
        assert_eq!(level(&all, "coat", 3), Some(vec![4]));
        assert_eq!(level(&all, "coat.lod1", 0), Some(vec![1, 2]));
    }

    #[test]
    fn a_number_that_no_level_has_is_not_drawn() {
        let all = models(&["shield", "shield.lod03", "shield.lod5"]);
        assert_eq!(level(&all, "shield", 0), Some(vec![0]));
        assert!((1..LEVELS).all(|number| level(&all, "shield", number).is_none()));
    }

    #[test]
    fn a_later_mesh_takes_the_place_of_one_with_its_name() {
        let all = models(&["sword", "sword.grip", "Sword"]);
        assert_eq!(level(&all, "sword", 0), Some(vec![2, 1]));
    }
}
