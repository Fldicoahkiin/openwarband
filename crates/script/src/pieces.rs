//! What scripts change about how props look and move, besides their place: the frames of their meshes, their
//! materials, particles that hang from them, and throwing them.

use crate::{
    machine::{Does, Given, Machine},
    sight::Holder,
};
use glam::Vec3;
use openwarband_mission::{Deform, Mission, Thing, ThingId, Tumbles};
use openwarband_words::say;

fn change(m: &mut Machine, v: Given, does: impl FnOnce(f64, &mut Thing)) -> bool {
    let thing = m.prop(v, 0);
    if let Some((mission, thing)) = m.mission.as_mut().zip(thing) {
        let now = mission.time;
        mission.things.change(thing, |thing| does(now, thing));
    }
    true
}

/// The frame of a prop and how much of its way is done. It stands at 0 before anything deforms it.
fn deformed(mission: &Mission, thing: ThingId) -> (f32, f32) {
    let deform = mission.things.get(thing).and_then(|thing| thing.deform);
    deform.map_or((0.0, 1.0), |deform| deform.at(mission.time))
}

fn about(m: &mut Machine, v: Given, get: impl FnOnce(&Mission, ThingId) -> i64) -> bool {
    let thing = m.prop(v, 1);
    let value = m.mission.as_ref().zip(thing).map(|(mission, thing)| get(mission, thing));
    value.into_iter().for_each(|value| m.put(v, 0, value));
    true
}

fn deform(m: &mut Machine, v: Given, cycles: bool) -> bool {
    let [from, to, lasts] = [1, 2, 3].map(|n| m.get(v, n) as f32);
    change(m, v, |begins, thing| {
        thing.deform = Some(Deform {
            from,
            to,
            begins,
            lasts: lasts.max(0.0) / 1000.0,
            cycles,
            is_over: false,
        });
    })
}

/// Throws a prop about, if its kind may be.
fn throw(m: &mut Machine, v: Given, does: impl FnOnce(&mut Tumbles, Vec3)) -> bool {
    /// `sokf_dynamic_physics`.
    const DYNAMIC: u64 = 0x4_0000;
    let value = Vec3::from(m.position(v, 1).place);
    let Some(id) = m.prop(v, 0) else { return true };
    let Some(mission) = &mut m.mission else { return true };
    let kind = mission.things.get(id).and_then(|thing| mission.prop_kind(thing));
    if !kind.is_some_and(|kind| kind.flags & DYNAMIC != 0) {
        m.wrong(say!(
            "only props with `sokf_dynamic_physics` can be thrown about",
            "只有带 `sokf_dynamic_physics` 的物件能这样推动"
        ));
        return true;
    }
    mission.things.change(id, |thing| {
        let usual = Tumbles { mass: 1.0, friction: 0.5, flies: Vec3::ZERO, spins: Vec3::ZERO };
        does(thing.tumbles.get_or_insert(usual), value);
    });
    true
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("prop_instance_deform_to_time", |m, v| {
        let frame = m.get(v, 1) as f32;
        change(m, v, |begins, thing| {
            thing.deform = Some(Deform {
                from: frame,
                to: frame,
                begins,
                lasts: 0.0,
                cycles: false,
                is_over: true,
            });
        })
    }),
    ("prop_instance_deform_in_range", |m, v| deform(m, v, false)),
    ("prop_instance_deform_in_cycle_loop", |m, v| deform(m, v, true)),
    ("prop_instance_get_current_deform_progress", |m, v| {
        about(m, v, |mission, thing| (deformed(mission, thing).1 * 100.0) as i64)
    }),
    ("prop_instance_get_current_deform_frame", |m, v| {
        about(m, v, |mission, thing| deformed(mission, thing).0.round() as i64)
    }),
    ("prop_instance_set_material", |m, v| {
        let (part, name) = (m.get(v, 1), m.short_text(v, 2));
        let thing = m.prop(v, 0);
        let painted = thing.zip(m.mission.as_mut()).map(|(id, own)| own.paint(id, part, &name));
        if painted == Some(false) {
            m.wrong(say!(
                "too many parts of props have another material already",
                "换了材质的物件部件太多，放不下更多"
            ));
        }
        true
    }),
    ("prop_instance_intersects_with_prop_instance", |m, v| {
        let one = m.prop(v, 0);
        let other = if m.get(v, 1) < 0 { None } else { Some(m.prop(v, 1)) };
        // Without one of them it holds.
        let (Some(one), false) = (one, other == Some(None)) else { return true };
        let Some((ground, mission)) = m.ground.clone().zip(m.mission.as_ref()) else {
            return false;
        };
        let (meets, looked) = ground.meets(mission, one, other.flatten(), m.steps_left());
        m.look(looked as usize);
        meets
    }),
    ("prop_instance_dynamics_set_properties", |m, v| {
        throw(m, v, |own, value| {
            own.mass = if value.x > 0.0 { value.x } else { 1.0 };
            own.friction = value.y.max(0.0);
        })
    }),
    ("prop_instance_dynamics_set_velocity", |m, v| throw(m, v, |own, value| own.flies = value)),
    ("prop_instance_dynamics_set_omega", |m, v| throw(m, v, |own, value| own.spins = value)),
    ("prop_instance_dynamics_apply_impulse", |m, v| {
        throw(m, v, |own, value| own.flies += value / own.mass)
    }),
    ("prop_instance_add_particle_system", |m, v| {
        let (system, at) = (m.get(v, 1), m.position(v, 2));
        match m.prop(v, 0) {
            Some(prop) => crate::sight::hang_from(m, Holder::Prop(prop as i64), system, at.place),
            None => true,
        }
    }),
    ("prop_instance_stop_all_particle_systems", |m, v| take_down(m, v, None)),
    ("prop_instance_remove_particle_system", |m, v| {
        let system = if v.count > 1 { m.get(v, 1) } else { -1 };
        take_down(m, v, Some(system).filter(|system| *system >= 0))
    }),
];

/// Takes particles away that hang from a prop: one system, or all of them.
fn take_down(m: &mut Machine, v: Given, system: Option<i64>) -> bool {
    if let Some(prop) = m.prop(v, 0) {
        crate::sight::take_from(m, Holder::Prop(prop as i64), system);
    }
    true
}
