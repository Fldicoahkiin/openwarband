//! Operations on what stands in a scene: props, items and plants. Without a mission, or for a number that
//! nothing has, a condition does not hold, what asks which one gets -1, what asks for a number gets 0, and the
//! others do nothing.

use crate::{
    Position,
    extras::MOST_LEVEL,
    machine::{Does, Event, Given, Machine, Next, Source},
    online::Role,
    sight::ON_INIT_ITEM,
    state::Kind,
    triggers::{Happened, Place},
};
use glam::{Mat3, Vec3};
use openwarband_mission::{
    Frame, Item, Mission, Occurs, Sort, Standing, Struck, Thing, ThingId, stands_on,
};
use openwarband_words::{Words, say};

/// `ti_` in `header_triggers.py`.
const ON_INIT: i64 = -40;
const IS_ANIMATING: i64 = -45;
const ANIMATION_FINISHED: i64 = -46;
const ON_HIT: i64 = -42;
const ON_DESTROY: i64 = -43;
const ON_USE: i64 = -44;
const ON_START_USE: i64 = -47;
const ON_CANCEL_USE: i64 = -48;
const DEFORMED: i64 = -76;
const ON_STEPPED_ON: i64 = -100;
const IS_DEFORMING: i64 = -108;

/// How high somebody is where he walks against something, in metres, and how far beyond his body that is felt.
const BREAST: f32 = 1.0;
const AGAINST: f32 = 0.08;

/// The most points that a prop can have.
const MOST_POINTS: i64 = 1 << 30;

/// Where a position is, with axes that are one metre long.
fn straight(position: Position) -> Frame {
    let Frame { at, axes } = position.into();
    let whole = Mat3::IDENTITY.to_cols_array_2d().map(Vec3::from);
    let axis = |n: usize| axes.col(n).normalize_or(whole[n]);
    Frame { at, axes: Mat3::from_cols(axis(0), axis(1), axis(2)) }
}

impl Machine {
    /// The thing whom a value names. If there is none, that is written down.
    pub(crate) fn prop(&mut self, given: Given, at: usize) -> Option<ThingId> {
        let number = self.get(given, at);
        let found = self.mission.as_ref().map(|mission| mission.things.find(number));
        match found {
            Some(Some(id)) => Some(id),
            Some(None) => {
                self.wrong(say!(
                    "there is no prop instance {number} in this scene",
                    "这个场景里没有编号是 {number} 的 prop instance"
                ));
                None
            }
            None => {
                self.wrong(say!("there is no mission going on", "现在没有任务在进行"));
                None
            }
        }
    }

    /// Tells the triggers of an item that it lies on the ground now. It belongs to nobody then.
    pub(crate) fn tell_lying(&mut self, thing: ThingId) {
        let found = self.mission.as_ref().and_then(|mission| mission.things.get(thing));
        let own = found.filter(|found| found.there && !found.sort.is_prop());
        let Some((kind, modifier)) = own.map(|own| (own.kind, own.modifier)) else { return };
        let Ok(kind) = u32::try_from(kind) else { return };
        if self.listens(Place::Item(kind), ON_INIT_ITEM) {
            let values = vec![-1, -1, modifier.into(), 0];
            let told = Happened { thing: Some(thing), ..Happened::new(ON_INIT_ITEM, values) };
            self.happen(Place::Item(kind), &told);
        }
    }

    /// Something has happened to a thing. Its triggers can ask where it is.
    pub(crate) fn happen_to(&mut self, thing: ThingId, happened: Happened) -> Option<i64> {
        let found = self.mission.as_ref().and_then(|mission| mission.things.get(thing));
        let kind = found.filter(|found| found.sort.is_prop()).map(|found| found.kind);
        let kind = u32::try_from(kind?).ok()?;
        if !self.listens(Place::Prop(kind), happened.kind) {
            return None;
        }
        self.happen(Place::Prop(kind), &Happened { thing: Some(thing), ..happened })
    }

    /// Puts up what the scene has, before any trigger of the mission runs.
    pub(crate) fn furnish(&mut self, all: &[Standing]) -> Option<Words> {
        let mission = self.mission.as_mut()?;
        let left = mission.furnish(all);
        let count = mission.things.len();
        // Nothing of the scene before is there any more.
        self.state.slots_mut(Kind::Prop).room(0);
        self.state.slots_mut(Kind::Prop).room(count);
        (left > 0).then(|| {
            say!(
                "the scene has {left} things more than there is room for",
                "场景里的东西太多，有 {left} 个放不下"
            )
        })
    }

    /// Runs the triggers with which props begin.
    pub(crate) fn init_props(&mut self) {
        let count = self.mission.as_ref().map_or(0, |mission| mission.things.len());
        let begun = self.count();
        for thing in 0..count {
            if self.takes_too_long(begun) {
                break;
            }
            self.init_prop(thing);
        }
    }

    /// Whether triggers of props have run for longer than a script may since then. If so, that is written down.
    fn takes_too_long(&mut self, begun: u64) -> bool {
        let too_long = self.count() - begun > self.most;
        if too_long {
            self.complain(say!(
                "triggers of props take too long, and some were left out",
                "物件的触发器运行得太久，有一些没有执行"
            ));
        }
        too_long
    }

    /// Tells props who begins to stand on them or to walk against them.
    pub(crate) fn tell_steps(&mut self) {
        let Some(mission) = &self.mission else { return };
        let listens = |own: &Thing| {
            own.there
                && own.sort.is_prop()
                && u32::try_from(own.kind)
                    .is_ok_and(|kind| self.listens(Place::Prop(kind), ON_STEPPED_ON))
        };
        if !mission.things.iter().any(|(_, own)| listens(own)) {
            return self.scene.touching.clear();
        }
        let agents = &mission.agents;
        let on_foot = |id: &usize| agents.is_alive(*id) && agents.riding[*id].horse.is_none();
        let of = |id: usize| {
            let frame = agents.frame(id);
            let goes = frame.axes * agents.bodies[id].speed;
            (id, frame.at, goes.with_z(0.0).normalize_or_zero())
        };
        let all: Vec<_> = agents.iter().filter(on_foot).map(of).collect();
        let (begun, near) = (self.count(), openwarband_mission::walking::WIDE[1] + AGAINST);
        let before = std::mem::take(&mut self.scene.touching);
        for (id, at, goes) in all {
            if self.takes_too_long(begun) {
                break;
            }
            let below = self.ask_ground(|ground| stands_on(ground, at));
            let side = (goes != Vec3::ZERO).then(|| {
                let from = at + Vec3::Z * BREAST;
                self.ask_ground(|ground| ground.touches(from, from + goes * near))
            });
            for (touch, stands) in [(below, 1), (side.flatten(), 0)] {
                let Some((touch, thing)) = touch.and_then(|touch| Some((touch, touch.thing?)))
                else {
                    continue;
                };
                // Whoever goes on touching it is not told of again.
                if !self.scene.touching.insert((id, thing)) || before.contains(&(id, thing)) {
                    continue;
                }
                let ahead = touch.normal.normalize_or(Vec3::Z);
                let side = ahead.any_orthonormal_vector();
                let axes = Mat3::from_cols(side, ahead, side.cross(ahead));
                let place = Position::from(Frame { at: touch.at, axes });
                let values = vec![id as i64, thing as i64, stands];
                let told = Happened {
                    positions: vec![(0, place)],
                    ..Happened::new(ON_STEPPED_ON, values)
                };
                self.happen_to(thing, told);
            }
        }
    }

    fn init_prop(&mut self, thing: ThingId) {
        self.happen_to(thing, Happened::new(ON_INIT, vec![thing as i64]));
    }

    /// Tells the triggers what has happened to props. All of them together may take as long as one run. What does
    /// not fit in is left out.
    pub(crate) fn tell_props(&mut self) {
        let occurs = self.mission.as_mut().map(|mission| mission.take_occurs());
        let begun = self.count();
        for (thing, what) in occurs.unwrap_or_default() {
            if self.takes_too_long(begun) {
                break;
            }
            // Who strikes and uses things is told on the server, and what comes of it is told here.
            let is_told = !matches!(
                what,
                Occurs::Begins(_)
                    | Occurs::Used(_)
                    | Occurs::Stops(_)
                    | Occurs::Struck(_)
                    | Occurs::Broken(_)
            );
            if !is_told && self.online.role == Role::Guest {
                continue;
            }
            // Nobody sees on a server without a picture what shape a prop has.
            let is_shape = matches!(what, Occurs::Deforms(_) | Occurs::Deformed);
            if is_shape && self.online.role == Role::Dedicated {
                continue;
            }
            let number = thing as i64;
            let used = |kind: i64, by: usize| Happened::new(kind, vec![by as i64, number]);
            let happened = match what {
                Occurs::Goes(left) => {
                    let left = (left * 1000.0).round() as i64;
                    Happened::new(IS_ANIMATING, vec![number, left])
                }
                Occurs::Arrived => Happened::new(ANIMATION_FINISHED, vec![number]),
                Occurs::Deforms(left) => {
                    let left = (left * 1000.0).round() as i64;
                    Happened::new(IS_DEFORMING, vec![number, left])
                }
                Occurs::Deformed => Happened::new(DEFORMED, vec![number]),
                Occurs::Begins(by) => used(ON_START_USE, by),
                Occurs::Used(by) => used(ON_USE, by),
                Occurs::Stops(by) => used(ON_CANCEL_USE, by),
                Occurs::Struck(struck) => {
                    self.strike_prop(thing, &struck);
                    continue;
                }
                Occurs::Broken(by) => {
                    self.tell_broken(thing, by);
                    continue;
                }
            };
            self.happen_to(thing, happened);
        }
    }

    /// Asks the triggers of a prop what a blow does to it, and lets it do that. A blow that comes out of such
    /// triggers has to wait until the next step.
    fn strike_prop(&mut self, thing: ThingId, struck: &Struck) {
        if self.striking {
            return self.wait(thing, Occurs::Struck(*struck));
        }
        self.striking = true;
        let damage = self.strike_now(thing, struck);
        self.striking = false;
        self.break_prop(thing, struck.by as i64, damage);
    }

    fn wait(&mut self, thing: ThingId, what: Occurs) {
        if let Some(mission) = &mut self.mission {
            mission.things.note(thing, what);
        }
    }

    /// What a blow does after the triggers of the prop have had their say.
    fn strike_now(&mut self, thing: ThingId, struck: &Struck) -> f32 {
        let (number, by) = (thing as i64, struck.by as i64);
        let item = |item: Option<Item>| match item {
            Some(item) => [i64::from(item.kind), i64::from(item.modifier)],
            None => [-1, 0],
        };
        let ([weapon, own], [missile, its]) = (item(struck.weapon), item(struck.missile));
        let damage = struck.damage.round() as i64;
        let at = |at: Vec3| Position::from(Frame { at, axes: Mat3::IDENTITY });
        let told = Happened {
            values: vec![number, damage, by, weapon, own, missile, its],
            // The number of whoever has struck stands where the second place has its X.
            positions: vec![(1, at(struck.at)), (2, at(Vec3::X * struck.by as f32))],
            ..Happened::new(ON_HIT, vec![])
        };
        let other = self.happen_to(thing, told).filter(|result| *result >= 0);
        other.map_or(struck.damage, |other| other as f32)
    }

    /// Takes points from a prop, and tells its triggers if that has destroyed it.
    fn break_prop(&mut self, thing: ThingId, by: i64, damage: f32) {
        let breaks = self.mission.as_mut().is_some_and(|m| m.damage_thing(thing, damage));
        if breaks {
            self.tell_broken(thing, by);
        }
    }

    /// Triggers of what is broken may break something else, whose triggers have to wait as well.
    fn tell_broken(&mut self, thing: ThingId, by: i64) {
        if self.striking {
            return self.wait(thing, Occurs::Broken(by));
        }
        self.striking = true;
        self.happen_to(thing, Happened::new(ON_DESTROY, vec![thing as i64, by]));
        self.striking = false;
    }

    /// Puts something new into the scene, where `set_spawn_position` has said. Its number goes into the first
    /// register.
    fn spawn_thing(
        &mut self,
        makes: impl FnOnce(&mut Mission, Frame) -> Result<ThingId, Words>,
    ) -> bool {
        let Some(mission) = &mut self.mission else {
            self.wrong(say!("there is no mission going on", "现在没有任务在进行"));
            return true;
        };
        let at = straight(mission.spawns_at.into());
        let thing = match makes(mission, at) {
            Ok(thing) => thing,
            Err(why) => return self.stop_for(why),
        };
        self.state.slots_mut(Kind::Prop).begin(thing, thing + 1);
        self.init_prop(thing);
        self.tell_lying(thing);
        // Triggers use the register, too.
        if let Some(register) = self.state.registers.first_mut() {
            *register = thing as i64;
        }
        true
    }

    /// Whether the table has a prop of this number. If not, that is written down.
    fn has_prop_kind(&mut self, kind: i64) -> bool {
        let Some(mission) = &self.mission else { return false };
        let has = usize::try_from(kind).is_ok_and(|kind| kind < mission.rules.props.len());
        if !has {
            self.wrong(say!("there is no scene prop {kind}", "没有编号是 {kind} 的 scene prop"));
        }
        has
    }

    /// Lets something be heard, or not any more.
    pub(crate) fn sound(&mut self, sound: Option<i64>, from: Source, flags: i64) -> bool {
        self.tell(Event::Sound { sound, from, flags }, 0)
    }
}

/// Writes a number that belongs to the thing in the second place. Without that, nothing is written.
fn number(m: &mut Machine, v: Given, get: fn(&Mission, &Thing) -> i64) -> bool {
    let thing = m.prop(v, 1);
    let found = m
        .mission
        .as_ref()
        .zip(thing)
        .and_then(|(mission, thing)| Some(get(mission, mission.things.get(thing)?)));
    found.into_iter().for_each(|found| m.put(v, 0, found));
    true
}

/// Writes a place that belongs to the thing in the second place.
fn place(m: &mut Machine, v: Given, get: fn(&Thing) -> Frame) -> bool {
    let thing = m.prop(v, 1);
    let thing = m.mission.as_ref().zip(thing).and_then(|(mission, id)| mission.things.get(id));
    match thing.map(get) {
        Some(frame) => m.put_position(v, 0, frame.into()),
        None => true,
    }
}

/// Changes the thing that comes first.
fn change(m: &mut Machine, v: Given, does: impl FnOnce(&mut Thing)) -> bool {
    let thing = m.prop(v, 0);
    if let Some((mission, thing)) = m.mission.as_mut().zip(thing) {
        mission.things.change(thing, does);
    }
    true
}

/// The same for what the mission does with it.
fn does(m: &mut Machine, v: Given, does: impl FnOnce(&mut Mission, ThingId)) -> bool {
    let thing = m.prop(v, 0);
    if let Some((mission, thing)) = m.mission.as_mut().zip(thing) {
        does(mission, thing);
    }
    true
}

fn count(m: &mut Machine, v: Given, sort: Sort) -> bool {
    let kind = m.get(v, 1);
    let count = m.mission.as_ref().map_or(0, |mission| mission.things.of(sort, kind).len());
    m.put(v, 0, count as i64);
    true
}

/// Puts an item where `set_spawn_position` has said. A used one has lost a shot, or all that a shield can take.
fn spawn_item(m: &mut Machine, v: Given, is_used: bool) -> bool {
    let (kind, modifier) = (m.get(v, 0), m.get(v, 1) as i32);
    let seconds = if v.count > 2 { m.get(v, 2) as f32 } else { 0.0 };
    let kinds = m.mission.as_ref().map(|mission| &mission.rules.items);
    let known = u32::try_from(kind).ok().zip(kinds);
    let item = known.filter(|(kind, kinds)| kinds.get(*kind as usize).is_some());
    let Some(mut item) = item.map(|(kind, kinds)| Item::new(kinds, kind, modifier)) else {
        m.wrong(say!("there is no item {kind}", "没有编号是 {kind} 的物品"));
        return true;
    };
    if is_used {
        (item.ammo, item.hit_points) = ((item.ammo - 1).max(0), 0);
    }
    m.spawn_thing(|mission, at| mission.drop_item(item, at, seconds))
}

/// Counts those of the kind of the thing that comes first as looked at, since their list is gone through.
fn look_at_kind(m: &mut Machine, v: Given) {
    let number = m.get(v, 0);
    let count = m.mission.as_ref().and_then(|mission| {
        let thing = mission.things.get(mission.things.find(number)?)?;
        Some(mission.things.of(thing.sort, thing.kind).len())
    });
    m.look(count.unwrap_or(0));
}

/// The one with this number among those of its kind. It fails if there are fewer.
fn one_of(m: &mut Machine, v: Given, sort: Sort) -> bool {
    let (kind, number) = (m.get(v, 1), usize::try_from(m.get(v, 2)));
    let all = m.mission.as_ref().map(|mission| mission.things.of(sort, kind));
    let found = all.zip(number.ok()).and_then(|(all, number)| all.get(number).copied());
    m.put(v, 0, found.map_or(-1, |id| id as i64));
    found.is_some()
}

/// Makes something else out of all things of a kind, with a kind of props.
fn replace_all(m: &mut Machine, v: Given, sort: Sort) -> bool {
    let (old, new) = (m.get(v, 0), m.get(v, 1));
    if !m.has_prop_kind(new) {
        return true;
    }
    let Some(mission) = &mut m.mission else { return true };
    let count = mission.things.of(sort, old).len() + mission.things.of(Sort::Prop, new).len();
    mission.replace_things(sort, old, Sort::Prop, new);
    m.look(count);
    true
}

fn hundredths(m: &Machine, v: Given, at: usize) -> f32 {
    m.get(v, at) as f32 / 100.0
}

/// Points of a prop, which are whole numbers for scripts.
fn points(m: &Machine, v: Given, at: usize) -> f32 {
    m.get(v, at).clamp(0, MOST_POINTS) as f32
}

/// Everything that is there, one after the other: of one kind of props if a script says so, and of one sort by
/// the numbers `somt_`.
pub(crate) const EACH_THING: Next = |m, v, last| {
    let asks = |at: usize| Some(m.get(v, at)).filter(|number| at < v.count && *number > 0);
    let (kind, sort) = (asks(1), asks(2));
    let from = last.map_or(0, |last| usize::try_from(last).map_or(usize::MAX, |last| last + 1));
    let things = &m.mission.as_ref()?.things;
    let fits = |thing: &Thing| {
        thing.there
            && kind.is_none_or(|kind| thing.kind == kind)
            && sort.is_none_or(|sort| thing.sort as i64 == sort - 1)
    };
    let next = (from..things.len()).find(|id| things.get(*id).is_some_and(fits));
    m.look(next.unwrap_or(things.len()).saturating_sub(from));
    next.map(|id| id as i64)
};

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // Which ones there are.
    ("scene_prop_get_num_instances", |m, v| count(m, v, Sort::Prop)),
    ("scene_prop_get_instance", |m, v| one_of(m, v, Sort::Prop)),
    ("scene_item_get_num_instances", |m, v| count(m, v, Sort::Item)),
    ("scene_item_get_instance", |m, v| one_of(m, v, Sort::Item)),
    ("scene_spawned_item_get_num_instances", |m, v| count(m, v, Sort::SpawnedItem)),
    ("scene_spawned_item_get_instance", |m, v| {
        one_of(m, v, Sort::SpawnedItem);
        true
    }),
    ("prop_instance_is_valid", |m, v| {
        let number = m.get(v, 0);
        m.mission.as_ref().is_some_and(|mission| mission.things.find(number).is_some())
    }),
    ("prop_instance_get_scene_prop_kind", |m, v| number(m, v, |_, thing| thing.kind)),
    ("prop_instance_get_variation_id", |m, v| number(m, v, |_, t| t.variations[0].into())),
    ("prop_instance_get_variation_id_2", |m, v| number(m, v, |_, t| t.variations[1].into())),
    ("prop_instance_set_variation_id", |m, v| {
        let value = m.get(v, 1) as i32;
        change(m, v, |thing| thing.variations[0] = value)
    }),
    ("prop_instance_set_variation_id_2", |m, v| {
        let value = m.get(v, 1) as i32;
        change(m, v, |thing| thing.variations[1] = value)
    }),
    // Where they are.
    ("prop_instance_get_position", |m, v| place(m, v, |thing| thing.at)),
    ("prop_instance_get_starting_position", |m, v| place(m, v, |thing| thing.start)),
    ("prop_instance_get_animation_target_position", |m, v| {
        place(m, v, |thing| thing.moves.map_or(thing.at, |moves| moves.to))
    }),
    ("get_trigger_object_position", |m, v| {
        let thing = m.happening_thing();
        let thing = m.mission.as_ref().zip(thing).and_then(|(own, id)| own.things.get(id));
        match thing.map(|thing| thing.at) {
            Some(at) => m.put_position(v, 0, at.into()),
            None => true,
        }
    }),
    ("prop_instance_get_scale", |m, v| {
        place(m, v, |thing| Frame { at: Vec3::ZERO, axes: Mat3::from_diagonal(thing.scale) })
    }),
    ("prop_instance_set_scale", |m, v| {
        let values = m.values(v);
        let scale = Vec3::new(values.real(1), values.real(2), values.real(3));
        does(m, v, |mission, thing| mission.scale_thing(thing, scale))
    }),
    ("prop_instance_set_position", |m, v| {
        let at = straight(m.position(v, 1));
        does(m, v, |mission, thing| mission.place_thing(thing, at))
    }),
    ("prop_instance_animate_to_position", |m, v| {
        let (to, seconds) = (straight(m.position(v, 1)), hundredths(m, v, 2));
        does(m, v, |mission, thing| mission.send_thing(thing, to, seconds, 0.0))
    }),
    ("prop_instance_rotate_to_position", |m, v| {
        let (to, seconds) = (straight(m.position(v, 1)), hundredths(m, v, 2));
        let rolls = m.values(v).real(3).to_radians();
        does(m, v, |mission, thing| mission.send_thing(thing, to, seconds, rolls))
    }),
    ("prop_instance_initialize_rotation_angles", |m, v| change(m, v, |thing| thing.rolled = 0.0)),
    ("prop_instance_stop_animating", |m, v| change(m, v, |thing| thing.moves = None)),
    ("prop_instance_is_animating", |m, v| number(m, v, |_, t| t.moves.is_some().into())),
    // How they are.
    ("prop_instance_enable_physics", |m, v| {
        let solid = m.get(v, 1) != 0;
        change(m, v, |thing| thing.solid = solid)
    }),
    ("scene_prop_get_visibility", |m, v| number(m, v, |_, thing| thing.visible.into())),
    ("scene_prop_set_visibility", |m, v| {
        let visible = m.get(v, 1) != 0;
        change(m, v, |thing| {
            (thing.visible, thing.fade) = (visible, None);
            thing.opacity = 1.0;
        })
    }),
    ("scene_prop_fade_out", |m, v| {
        let seconds = hundredths(m, v, 1);
        does(m, v, |mission, thing| mission.fade_thing(thing, 0.0, seconds))
    }),
    ("scene_prop_fade_in", |m, v| {
        let seconds = hundredths(m, v, 1);
        does(m, v, |mission, thing| {
            mission.things.change(thing, |thing| {
                thing.opacity = if thing.visible { thing.opacity } else { 0.0 };
                thing.visible = true;
            });
            mission.fade_thing(thing, 1.0, seconds);
        })
    }),
    ("scene_prop_get_team", |m, v| number(m, v, |_, thing| thing.team.into())),
    ("scene_prop_set_team", |m, v| {
        let team = m.get(v, 1) as i32;
        change(m, v, |thing| thing.team = team)
    }),
    ("scene_prop_get_hit_points", |m, v| number(m, v, |_, thing| thing.hit_points as i64)),
    ("scene_prop_get_max_hit_points", |m, v| number(m, v, |_, thing| thing.most_hit_points as i64)),
    ("scene_prop_set_hit_points", |m, v| {
        let points = points(m, v, 1);
        change(m, v, |thing| (thing.hit_points, thing.most_hit_points) = (points, points))
    }),
    ("scene_prop_set_cur_hit_points", |m, v| {
        let points = points(m, v, 1);
        change(m, v, |thing| thing.hit_points = points)
    }),
    ("prop_instance_refill_hit_points", |m, v| {
        change(m, v, |thing| thing.hit_points = thing.most_hit_points)
    }),
    ("prop_instance_receive_damage", |m, v| {
        let (by, damage) = (m.get(v, 1), m.get(v, 2) as f32);
        let Some(thing) = m.prop(v, 0) else { return true };
        if by >= 0 && m.whom(v, 1).is_none() || damage < 0.0 {
            return true;
        }
        if m.get(v, 3) == 0 || by < 0 {
            m.break_prop(thing, by, damage);
            return true;
        }
        let at = m.mission.as_ref().and_then(|m| Some(m.things.get(thing)?.at.at));
        if let Some((by, at)) = usize::try_from(by).ok().zip(at) {
            m.strike_prop(thing, &Struck { by, weapon: None, missile: None, damage, at });
        }
        true
    }),
    ("scene_prop_enable_after_time", |m, v| {
        let seconds = m.get(v, 1).max(0) as f64 / 100.0;
        let now = m.mission.as_ref().map_or(0.0, |mission| mission.time);
        change(m, v, |thing| thing.usable_at = now + seconds)
    }),
    ("scene_prop_set_prune_time", |m, v| {
        let seconds = m.get(v, 1);
        let now = m.mission.as_ref().map_or(0.0, |mission| mission.time);
        let ends = (seconds > 0).then_some(now + seconds as f64);
        change(m, v, |thing| thing.prunes_at = ends)
    }),
    // New ones, and others in their places.
    ("spawn_scene_prop", |m, v| {
        let kind = m.get(v, 0);
        if m.mission.is_some() && !m.has_prop_kind(kind) {
            return true;
        }
        m.spawn_thing(|mission, at| mission.spawn(Sort::SpawnedProp, kind, at))
    }),
    ("spawn_item", |m, v| spawn_item(m, v, false)),
    ("spawn_item_without_refill", |m, v| spawn_item(m, v, true)),
    ("replace_scene_props", |m, v| replace_all(m, v, Sort::Prop)),
    ("replace_scene_items_with_scene_props", |m, v| replace_all(m, v, Sort::Item)),
    ("replace_prop_instance", |m, v| {
        let kind = m.get(v, 1);
        if !m.has_prop_kind(kind) {
            return true;
        }
        look_at_kind(m, v);
        does(m, v, |mission, thing| mission.replace_thing(thing, Sort::Prop, kind))
    }),
    ("scene_prop_remove", |m, v| {
        look_at_kind(m, v);
        // What lies there and is no prop stays, and only the server takes anything away.
        let is_guest = m.online.role == crate::online::Role::Guest;
        does(m, v, |mission, thing| {
            let is_prop = mission.things.get(thing).is_some_and(|own| own.sort.is_prop());
            if is_prop && !is_guest {
                mission.things.remove(thing);
            }
        })
    }),
    // Sounds in the scene.
    ("play_sound_at_position", |m, v| {
        let flags = if v.count > 2 { m.get(v, 2) } else { 0 };
        m.sound(Some(m.get(v, 0)), Source::At(m.position(v, 1).place), flags)
    }),
    ("prop_instance_play_sound", |m, v| {
        let (sound, flags) = (m.get(v, 1), if v.count > 2 { m.get(v, 2) } else { 0 });
        m.prop(v, 0).is_none_or(|thing| m.sound(Some(sound), Source::Prop(thing), flags))
    }),
    ("prop_instance_stop_sound", |m, v| {
        m.prop(v, 0).is_none_or(|thing| m.sound(None, Source::Prop(thing), 0))
    }),
    // The engine plays no sounds of a module yet, so no prop has one that goes on.
    ("prop_instance_get_sound_progress", |m, v| number(m, v, |_, _| -1)),
    ("prop_instance_set_forced_lod", |m, v| {
        let level = u8::try_from(m.get(v, 1)).ok().filter(|level| *level <= MOST_LEVEL);
        change(m, v, |thing| thing.level = level.unwrap_or(thing.level))
    }),
    ("agent_play_sound", |m, v| {
        let sound = m.get(v, 1);
        m.whom(v, 0).is_none_or(|agent| m.sound(Some(sound), Source::Agent(agent), 0))
    }),
    ("agent_stop_sound", |m, v| {
        m.whom(v, 0).is_none_or(|agent| m.sound(None, Source::Agent(agent), 0))
    }),
];
