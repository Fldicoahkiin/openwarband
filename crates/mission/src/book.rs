//! Reads what missions need to know about a module from the files of the game.

use crate::{Actions, Clips, Figure, ItemKind, PropKind, Rulebook, Skeleton, capsules};
use openwarband_assets::Library;
use openwarband_module::{Folder, Problem};
use openwarband_table::say;
use std::{path::Path, sync::Arc};

impl Rulebook {
    /// Opens the actions, the items and the body of people. The library is that of the same module.
    pub fn open(game: &Path, module: &str, library: &Library) -> Result<Self, Problem> {
        Self::open_module(game, &Folder::of(game, module), library)
    }

    /// The same for a module that has something over it.
    pub fn open_module(game: &Path, module: &Folder, library: &Library) -> Result<Self, Problem> {
        const ACTIONS: &str = "actions.txt";
        let mut actions = Actions::new(&module.table(ACTIONS)?)?;
        // What a module from before Warband leaves out stands in that of the game.
        if actions.are_old
            && let Ok(usual) = Folder::new(game.join("Modules/Native")).table(ACTIONS)
        {
            actions.behave_like(&Actions::new(&usual)?);
        }
        let items = ItemKind::all(&module.table("item_kinds1.txt")?);
        let (clips, _) = Clips::new(&actions, |name| library.clip(name).ok());
        let mut rules = Self::new(actions, items);
        rules.props = PropKind::all(&module.table("scene_props.txt")?);
        let skeleton = library
            .skeleton("skel_human")
            .map_err(|error| Problem::new(0, error.to_string()).in_file("skeletons.brf"))?;
        const BODIES: &str = "skeleton_bodies.xml";
        let text = std::fs::read(game.join("Data").join(BODIES)).map_err(|error| {
            Problem::new(0, say!("it cannot be read: {error}", "读不了：{error}")).in_file(BODIES)
        })?;
        let text = String::from_utf8_lossy(&text);
        let clips = Arc::new(clips);
        if let Ok(horse) = library.skeleton("skel_horse") {
            let (skeleton, clips) = (Skeleton::new(horse), clips.clone());
            let capsules = capsules(&text, "skel_horse");
            rules.mount = Some(Figure {
                skeleton,
                clips,
                capsules,
                items: [0; 2],
                hands: [0; 2],
                foot: None,
            });
        }
        let capsules = capsules(&text, "skel_human");
        let find = |name: &str| skeleton.bones.iter().position(|bone| bone.name == name);
        let hands = [find("hand.L"), find("hand.R"), find("item.R")];
        let [Some(left), Some(right), Some(item)] = hands else {
            let what = say!("the skeleton `skel_human` has no hands", "骨架 `skel_human` 里没有手");
            return Err(Problem::new(0, what).in_file("skeletons.brf"));
        };
        let (items, hands) = ([find("item.L").unwrap_or(left), item], [left, right]);
        let foot = find("foot.R");
        let skeleton = Skeleton::new(skeleton);
        rules.figure = Some(Figure { skeleton, clips, capsules, items, hands, foot });
        Ok(rules)
    }
}
