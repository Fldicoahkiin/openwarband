//! What scripts change about single people, besides what the table of troops and items says.

use crate::{
    Position,
    machine::{Does, Given, Machine},
    shown::or,
    sight::Holder,
    teams::look_at_all,
};
use glam::{Mat3, Quat, Vec3, Vec3Swizzles};
use openwarband_mission::{AgentId, Extras, Frame, Mission, Turn, on_what};
use openwarband_words::say;
use std::collections::BTreeMap;

/// Metres from the feet to the eyes.
const EYES: f32 = 1.6;
/// Metres that a ray goes if nobody says how far.
const FAR: f32 = 1000.0;
/// Movements and bones of one person that a script may have changed.
const MOST_CHANGED: usize = 256;
/// The same for everybody together.
const MOST_CHANGED_OF_ALL: usize = 4096;

fn set(m: &mut Machine, v: Given, does: impl FnOnce(&mut Extras, f64)) -> bool {
    let id = m.whom(v, 0);
    if let Some((id, mission)) = id.zip(m.mission.as_mut()) {
        let now = mission.time;
        does(mission.agents.extras_mut(id), now);
    }
    true
}

fn about<T>(
    m: &mut Machine,
    v: Given,
    at: usize,
    get: impl FnOnce(&Mission, AgentId) -> T,
) -> Option<T> {
    let id = m.whom(v, at);
    id.zip(m.mission.as_ref()).map(|(id, mission)| get(mission, id))
}

fn number(m: &mut Machine, v: Given, get: impl FnOnce(&Mission, AgentId) -> i64) -> bool {
    let value = about(m, v, 1, get).unwrap_or(0);
    m.put(v, 0, value);
    true
}

/// Something that scripts have changed about somebody, or `usual` if they have not changed anything.
fn own<T>(mission: &Mission, id: AgentId, usual: T, get: impl FnOnce(&Extras) -> T) -> T {
    mission.agents.extras(id).map_or(usual, get)
}

/// Whether scripts may change one more movement or bone. Otherwise that is written down.
fn has_room(m: &mut Machine) -> bool {
    let (changed, looked) = m.mission.as_ref().map_or((0, 0), |own| own.agents.changed());
    m.look(looked);
    let has_room = changed < MOST_CHANGED_OF_ALL;
    if !has_room {
        m.wrong(say!(
            "scripts have changed {MOST_CHANGED_OF_ALL} movements and bones already, and there is no room for more",
            "脚本已经改了 {MOST_CHANGED_OF_ALL} 个动作和骨头，放不下更多"
        ));
    }
    has_room
}

/// So many, or as many as there are if nobody says how many.
fn many(m: &Machine, v: Given, none: u32) -> u32 {
    let most = or(m, v, 2, 0);
    match m.get(v, 1) {
        0 => none,
        _ if most <= 0 => u32::MAX,
        _ => most.clamp(1, u32::MAX.into()) as u32,
    }
}

fn seconds(m: &Machine, v: Given) -> Option<f32> {
    Some(m.get(v, 1)).filter(|seconds| *seconds > 0).map(|seconds| seconds as f32)
}

/// Lets somebody appear or disappear once some seconds have passed.
fn fade(m: &mut Machine, v: Given, comes: bool) -> bool {
    let seconds = m.values(v).real(1).max(0.0);
    set(m, v, |own, now| {
        (own.visible, own.fades) = (comes, Some((comes, now + f64::from(seconds))));
    })
}

/// How many seconds a value says in thousandths, if it is there.
fn blends(m: &Machine, v: Given, at: usize) -> f32 {
    or(m, v, at, 0).max(0) as f32 / 1000.0
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("agent_ai_set_can_weapon_switch", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| own.switches = on)
    }),
    ("agent_ai_set_can_fight", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| own.fights = on)
    }),
    ("agent_ai_set_can_aim", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| own.aims = on)
    }),
    ("agent_set_can_multihit", |m, v| {
        let most = many(m, v, 1);
        set(m, v, |own, _| own.strikes = most)
    }),
    ("agent_has_multihit", |m, v| {
        about(m, v, 0, |mission, id| own(mission, id, false, |own| own.strikes > 1))
            .unwrap_or(false)
    }),
    ("agent_set_can_piercing", |m, v| {
        let most = many(m, v, 0);
        set(m, v, |own, _| own.pierces = most)
    }),
    ("agent_has_piercing", |m, v| {
        about(m, v, 0, |mission, id| own(mission, id, false, |own| own.pierces > 0))
            .unwrap_or(false)
    }),
    ("agent_set_crush_through", |m, v| {
        let how = m.get(v, 1).clamp(0, 2) as u8;
        set(m, v, |own, _| own.crushes = how)
    }),
    ("agent_get_crush_through", |m, v| {
        number(m, v, |mission, id| own(mission, id, 0, |own| own.crushes.into()))
    }),
    ("agent_set_dropped_items_prune_time", |m, v| {
        let seconds = seconds(m, v);
        set(m, v, |own, _| own.dropped = seconds)
    }),
    ("agent_set_missile_items_prune_time", |m, v| {
        let seconds = seconds(m, v);
        set(m, v, |own, _| own.missiles = seconds)
    }),
    ("agent_set_action_speed_modifier", |m, v| {
        let share = m.get(v, 1).clamp(0, 10_000) as f32 / 100.0;
        set(m, v, |own, _| own.acts = share)
    }),
    ("agent_get_action_speed_modifier", |m, v| {
        number(m, v, |mission, id| (own(mission, id, 1.0, |own| own.acts) * 100.0).round() as i64)
    }),
    ("agent_set_time_speed_multiplier", |m, v| {
        let share = m.values(v).real(1).clamp(0.0, 100.0);
        set(m, v, |own, _| own.time = share)
    }),
    ("agent_get_time_speed_multiplier", |m, v| {
        let share =
            about(m, v, 1, |mission, id| own(mission, id, 1.0, |own| own.time)).unwrap_or(1.0);
        m.put_real(v, 0, share.into())
    }),
    ("agent_add_stun", |m, v| {
        let seconds = f64::from(blends(m, v, 1));
        set(m, v, |own, now| own.stunned = own.stunned.max(now) + seconds)
    }),
    ("agent_kick", |m, v| {
        if let Some((id, mission)) = m.whom(v, 0).zip(m.mission.as_mut()) {
            mission.agents.controls[id].kicks = true;
        }
        true
    }),
    ("agent_get_current_vertical_speed", |m, v| {
        number(m, v, |mission, id| {
            let body = &mission.agents.bodies[id];
            (body.lifts.unwrap_or(body.speed.z) * 100.0) as i64
        })
    }),
    ("agent_set_current_vertical_speed", |m, v| {
        let speed = m.get(v, 1).clamp(-100_000, 100_000) as f32 / 100.0;
        if let Some((id, mission)) = m.whom(v, 0).zip(m.mission.as_mut()) {
            mission.lift(id, speed);
        }
        true
    }),
    ("agent_accelerate", |m, v| {
        let more = Vec3::from(m.position(v, 1).place).clamp_length_max(1000.0);
        if let Some((id, mission)) = m.whom(v, 0).zip(m.mission.as_mut()) {
            // Along the axes of the scene, while his own speed is seen from himself.
            let frame = mission.agents.frame(id);
            let body = &mut mission.agents.bodies[id];
            body.speed += frame.axes.transpose() * more.with_z(0.0);
            let up = body.lifts.unwrap_or(0.0) + more.z;
            if more.z != 0.0 {
                mission.lift(id, up);
            }
        }
        true
    }),
    ("agent_set_visibility", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| (own.visible, own.fades) = (on, None))
    }),
    ("agent_fade_out_advanced", |m, v| fade(m, v, false)),
    ("agent_fade_in_advanced", |m, v| fade(m, v, true)),
    ("agent_set_personal_animation", |m, v| {
        let [from, to] = [1, 2].map(|n| m.get(v, n));
        let known = |own: &Mission, action: i64| {
            u16::try_from(action).ok().filter(|action| own.rules.actions.get(*action).is_some())
        };
        let both = m.mission.as_ref().and_then(|own| known(own, from).zip(known(own, to)));
        let Some((from, to)) = both else {
            m.wrong(say!("there is no animation {from} or {to}", "没有 {from} 号或 {to} 号动作"));
            return true;
        };
        if !has_room(m) {
            return true;
        }
        set(m, v, |own, _| {
            if own.personal.len() < MOST_CHANGED || own.personal.contains_key(&from) {
                own.personal.insert(from, to);
            }
        })
    }),
    ("agent_get_personal_animation", |m, v| {
        let action = m.get(v, 2);
        number(m, v, |mission, id| {
            let from = u16::try_from(action).ok();
            let to = own(mission, id, None, |own| own.personal.get(&from?).copied());
            to.map_or(action, i64::from)
        })
    }),
    ("agent_set_default_animations", |m, v| set(m, v, |own, _| own.personal.clear())),
    ("agent_set_bone_rotation", |m, v| {
        let (bone, lasts) = (m.get(v, 1), blends(m, v, 3));
        let count = about(m, v, 0, |mission, id| {
            let figure = mission.rules.body(mission.agents.kinds[id]);
            figure.map_or(0, |figure| figure.skeleton.bones())
        });
        let Some(count) = count else { return true };
        let Some(bone) = usize::try_from(bone).ok().filter(|bone| *bone < count) else {
            m.wrong(say!(
                "there is no bone {bone}; the skeleton has {count}",
                "没有 {bone} 号骨头，骨架一共 {count} 块"
            ));
            return true;
        };
        if !has_room(m) {
            return true;
        }
        let Frame { axes, .. } = m.position(v, 2).into();
        let axis = |n: usize, usual: Vec3| axes.col(n).normalize_or(usual);
        let axes = Mat3::from_cols(axis(0, Vec3::X), axis(1, Vec3::Y), axis(2, Vec3::Z));
        let to = Quat::from_mat3(&axes).normalize();
        set(m, v, |own, begins| {
            if own.turns.len() < MOST_CHANGED || own.turns.contains_key(&bone) {
                let from = own.turns.get(&bone).map_or(Quat::IDENTITY, |turn| turn.at(begins));
                own.turns.insert(bone, Turn { from, to, begins, lasts });
            }
        })
    }),
    ("agent_clear_bone_rotations", |m, v| {
        let lasts = blends(m, v, 1);
        let turned = about(m, v, 0, |mission, id| own(mission, id, 0, |own| own.turns.len()));
        m.look(turned.unwrap_or(0));
        set(m, v, |own, begins| {
            let to = Quat::IDENTITY;
            let back = |(bone, turn): (&usize, &Turn)| {
                (*bone, Turn { from: turn.at(begins), to, begins, lasts })
            };
            own.turns = match lasts > 0.0 {
                true => own.turns.iter().map(back).collect(),
                false => BTreeMap::new(),
            };
        })
    }),
    ("agent_ai_set_simple_behavior", |m, v| {
        let (behavior, seconds) = (m.get(v, 1), or(m, v, 2, 0));
        let behavior = i32::try_from(behavior).unwrap_or(0);
        set(m, v, |own, now| {
            let until = if seconds > 0 { now + seconds as f64 } else { f64::INFINITY };
            own.behaves = Some((behavior, until));
        })
    }),
    // What they ask.
    ("agent_get_ground_scene_prop", |m, v| {
        let at = about(m, v, 1, |mission, id| mission.agents.frame(id).at);
        let on = at.and_then(|at| m.ask_ground(|ground| on_what(ground, at)));
        m.put(v, 0, on.map_or(-1, |thing| thing as i64));
        true
    }),
    ("agent_is_in_line_of_sight", |m, v| {
        let to = Vec3::from(m.position(v, 1).place);
        let from = about(m, v, 0, |mission, id| mission.agents.frame(id).at + Vec3::Z * EYES);
        let Some(from) = from else { return false };
        m.ask_ground(|ground| ground.touches(from, to)).is_none()
    }),
    ("agent_ai_get_move_target_position", |m, v| {
        let goal = about(m, v, 1, |mission, id| mission.goal(id));
        goal.flatten().is_none_or(|goal| m.put_position(v, 0, goal.into()))
    }),
    ("agent_get_position_in_group", |m, v| {
        look_at_all(m);
        let place = about(m, v, 1, |mission, id| {
            mission.place_in_division(id).unwrap_or_else(|| mission.agents.frame(id))
        });
        place.is_none_or(|place| m.put_position(v, 0, place.into()))
    }),
    ("team_get_gap_distance", |m, v| {
        look_at_all(m);
        let (team, division) = (m.get(v, 1), m.get(v, 2));
        let gap = m.mission.as_ref().map_or(0.0, |mission| mission.gap(team, division));
        m.put(v, 0, (gap * 100.0).round() as i64);
        true
    }),
    ("cast_ray_agents", |m, v| {
        let ray = Frame::from(m.position(v, 2));
        let far = if v.count > 3 { m.values(v).real(3) } else { FAR };
        let to = ray.at + ray.axes.y_axis.normalize_or_zero() * far.clamp(-FAR, FAR);
        look_at_all(m);
        let most = m.steps_left();
        let found = m.mission.as_ref().map(|mission| mission.first_on(ray.at, to, most));
        let (found, cost) = found.unwrap_or((None, 0));
        m.look(cost as usize);
        let Some((id, at)) = found else { return false };
        m.put(v, 0, id as i64);
        m.put_position(v, 1, Position::from(Frame { at, axes: ray.axes }))
    }),
    ("position_align_to_ground", |m, v| {
        let (up, sets) = (or(m, v, 1, 0) != 0, or(m, v, 2, 0) != 0);
        let mut frame = Frame::from(m.position(v, 0));
        let below = [Vec3::Z * 0.5, Vec3::NEG_Z * FAR].map(|off| frame.at + off);
        let Some(touch) = m.ask_ground(|ground| ground.touches(below[0], below[1])) else {
            return true;
        };
        // The way ahead stays as it is, seen from above.
        let normal = touch.normal;
        let ahead = frame.axes.y_axis.with_z(0.0).normalize_or(Vec3::Y);
        let along = (ahead - normal * ahead.dot(normal)).normalize_or(Vec3::Y);
        frame.axes = match up {
            true => Mat3::from_cols(along.cross(normal), along, normal),
            false => {
                // It leans forwards and backwards, and not to its sides.
                let slope = along.z.atan2(along.xy().length());
                Mat3::from_cols(ahead.cross(Vec3::Z), ahead, Vec3::Z) * Mat3::from_rotation_x(slope)
            }
        };
        if sets {
            frame.at = touch.at;
        }
        m.put_position(v, 0, frame.into())
    }),
    ("mission_time_speed_move_to_value", |m, v| {
        let (to, seconds) = (m.values(v).real(0).clamp(0.0, 10.0), blends(m, v, 1));
        // As with `mission_set_time_speed`, it is for those who may cheat.
        if m.may_cheat()
            && let Some(mission) = &mut m.mission
        {
            mission.slow_down(to, seconds);
        }
        true
    }),
    ("missile_get_path_point_position", |m, v| {
        let (point, number) = (m.get(v, 1).clamp(0, 499) as usize, m.get(v, 2));
        m.look(m.mission.as_ref().map_or(0, |mission| mission.missiles.len()));
        let mission = m.mission.as_ref();
        let at = mission.and_then(|own| Some(own.path_point(own.missile(number)?, point)));
        m.look(point);
        at.is_none_or(|at| m.put_position(v, 0, Frame::upright(at, 0.0).into()))
    }),
    ("missile_remove_on_hit", |m, _| {
        m.removes_missile = true;
        true
    }),
    ("prop_instance_clear_attached_missiles", |m, v| {
        m.look(m.mission.as_ref().map_or(0, |mission| mission.missiles.len()));
        if let Some((thing, mission)) = m.prop(v, 0).zip(m.mission.as_mut()) {
            mission.missiles.retain(|missile| missile.on != Some(thing));
        }
        true
    }),
    ("prop_instance_remove_light", |m, v| {
        if let Some(prop) = m.prop(v, 0) {
            crate::sight::put_out(m, Holder::Prop(prop as i64));
        }
        true
    }),
];
