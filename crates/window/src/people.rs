//! Everybody whom a mission shows: whoever comes is dressed, whether at the beginning or later, and whoever goes
//! leaves the picture.

use crate::draw::{Drawer, model, model_of};
use anyhow::Result;
use openwarband_assets::Library;
use openwarband_play::{Dress, Host, Soldier};
use openwarband_render::MaterialId;
use openwarband_stage::scene::{ExtraMesh, ItemChange, OtherMaterial, Person};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    slice,
    time::{Duration, Instant},
};

/// Who has been dressed so far in the scene that is there.
#[derive(Default)]
pub struct People {
    /// By the number of the agent, how he looked then. Nothing for one who is not there.
    looks: Vec<Option<u64>>,
    /// What has been painted for shields and coats.
    painted: HashMap<(i64, i64), Option<MaterialId>>,
    has_begun: bool,
}

/// The time of a picture that goes into those who come, and as much again into what they are made of. If many come
/// at once, they are seen one after the other.
const SHARE: Duration = Duration::from_millis(3);

impl People {
    /// Dresses those who have come or look different, and lets those go who have gone. If it is `patient`, all of
    /// them can be seen behind that. Otherwise it only does as much as one picture has time for.
    pub fn follow<'a>(
        &mut self,
        host: &mut Host,
        drawer: &mut Drawer<'a>,
        game: &'a Library,
        patient: bool,
    ) -> Result<()> {
        if drawer.stage_mut().is_none() {
            return Ok(());
        }
        let now = host.world().outfits();
        let most = now.iter().map(|(agent, _)| agent + 1).max().unwrap_or(0);
        let mut there = vec![false; self.looks.len().max(most)];
        self.looks.resize(there.len(), None);
        now.iter().for_each(|(agent, _)| there[*agent] = true);
        for (agent, looks) in self.looks.iter_mut().enumerate().filter(|(own, _)| !there[*own]) {
            if looks.take().is_some() {
                drawer.stage_mut().into_iter().for_each(|stage| stage.dismiss(agent));
            }
        }
        let is_new = |(agent, looks): &(usize, u64)| self.looks[*agent] != Some(*looks);
        let mut new: Vec<_> = now.into_iter().filter(is_new).collect();
        if !new.is_empty() {
            // Whoever is near is seen first.
            let [eye, _] = drawer.eye();
            let far = |agent: usize| {
                let stand = host.world().stand(agent, 1.0);
                stand.map_or(f32::MAX, |own| eye.distance_squared(own.place.translation.into()))
            };
            new.sort_by_cached_key(|(agent, _)| far(*agent).to_bits());
            let until = (!patient).then(|| Instant::now() + SHARE);
            if patient && let Some(stage) = drawer.stage_mut() {
                let world = host.world();
                let all = new.iter().filter_map(|(agent, _)| world.soldier(*agent));
                let items: HashSet<String> =
                    all.flat_map(|own| own.items).map(|(_, item)| item).collect();
                stage.read_ahead(items.iter().map(String::as_str));
            }
            for (agent, looks) in new {
                let soldier = host.world().soldier(agent);
                // Whoever nobody can dress fights all the same, and is not tried again.
                self.looks[agent] = Some(looks);
                let dressed =
                    soldier.map_or(Ok(true), |own| self.dress(host, drawer, game, own, until));
                match dressed {
                    Ok(true) => {}
                    // Not everything that he has on is ready, and he is tried again with the next picture.
                    Ok(false) => self.looks[agent] = None,
                    Err(error) => println!("agent {agent}: {error:#}"),
                }
                if until.is_some_and(|until| Instant::now() >= until) {
                    break;
                }
            }
            for item in host.world().missile_items() {
                // Whoever has it is still new as long as this is so.
                let waits = !patient
                    && drawer.stage_mut().is_some_and(|stage| stage.is_fetching_missile(&item));
                if !waits {
                    drawer.bring_missile(item)?;
                }
            }
        }
        // At the beginning, all that scripts may put up, so that nobody has to wait for it later.
        let world = host.world();
        let things: Vec<_> = match std::mem::replace(&mut self.has_begun, true) {
            false => world.things_looks().into_iter().map(model).collect(),
            // What looks otherwise needs its usual look as long as the other one is not ready.
            true => {
                let all = world.things(1.0);
                all.flat_map(|own| [own.look.map(model), model_of(&own)]).flatten().collect()
            }
        };
        drop(world);
        if patient && let Some(stage) = drawer.stage_mut() {
            stage.read_ahead_things(&things);
        }
        things.iter().for_each(|thing| drawer.bring_thing(thing));
        drawer.supply((!patient).then_some(SHARE))
    }

    fn dress<'a>(
        &mut self,
        host: &mut Host,
        drawer: &mut Drawer<'a>,
        game: &'a Library,
        soldier: Soldier,
        until: Option<Instant>,
    ) -> Result<bool> {
        let Soldier { agent, skin, face, is_horse, .. } = soldier;
        let skin = game.skins.get(skin).or(game.skins.first());
        let (places, items) = soldier.items.iter().cloned().unzip();
        let mut person = Person {
            skin: skin.map(|skin| skin.name.clone()).unwrap_or_default(),
            items,
            horse: is_horse,
            face: Some(face),
            frames: soldier.frames.clone(),
            ..Person::default()
        };
        if let (Some(until), Some(stage)) = (until, drawer.stage_mut())
            && !stage.fit(&person, until)?
        {
            return Ok(false);
        }
        let (coats, paintings) = host.coats(slice::from_ref(&soldier));
        let coats = coats.into_iter().next().unwrap_or_default();
        person.changes = coats.iter().map(change).collect();
        let bones = host.world().bones_of(&soldier);
        let mut materials = vec![];
        for (item, coat) in coats.iter().enumerate() {
            let Some(key) = coat.tableau.filter(|key| paintings.contains_key(key)) else {
                continue;
            };
            let material = match self.painted.entry(key) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(new) => {
                    let pixels = drawer.tableau(&paintings, key)?;
                    let name = &paintings[&key].material;
                    let made = pixels
                        .zip(drawer.stage_mut())
                        .map(|((size, pixels), stage)| stage.painted(name, size, pixels));
                    *new.insert(made.transpose()?)
                }
            };
            materials.extend(material.map(|material| (item, material)));
        }
        let Some(stage) = drawer.stage_mut() else { return Ok(true) };
        stage.bring(agent, &person, places, bones)?;
        materials.into_iter().for_each(|(item, material)| stage.wear(item, material));
        Ok(true)
    }
}

/// What scripts have done to an item, for the stage.
fn change(dress: &Dress) -> ItemChange {
    let levels = |levels: [u32; 2]| levels.map(|level| level as usize);
    let more = dress.more.iter().map(|own| ExtraMesh {
        mesh: own.mesh.clone(),
        material: own.material.clone(),
        levels: levels(own.levels),
        color: own.color,
    });
    let materials = dress.materials.iter().map(|own| OtherMaterial {
        part: own.part,
        material: own.material.clone(),
        levels: levels(own.levels),
    });
    ItemChange {
        more: more.collect(),
        materials: materials.collect(),
        colors: dress.colors.clone(),
        level: dress.level,
    }
}
