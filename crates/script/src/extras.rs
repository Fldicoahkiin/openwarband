//! What scripts change about single people, besides what the table of troops and items says.

use crate::{
    Position,
    agents::whole,
    machine::{Does, Given, Machine},
    shown::or,
    sight::Holder,
    teams::look_at_all,
};
use glam::{Mat3, Quat, Vec3};
use openwarband_mission::{
    AgentId, Deform, Extras, Frame, MESHES, MOST_CHANGED, MOST_CHANGED_OF_ALL, Meshed, Mission,
    Paths, TURNS, TWIST, Turn, on_what,
};
use openwarband_words::{Words, say};
use std::{collections::BTreeMap, f32::consts::TAU, sync::Arc};

/// Metres from the feet to the eyes.
const EYES: f32 = 1.6;
/// Metres that a ray goes if nobody says how far.
const FAR: f32 = 1000.0;
/// Metres that a ray for people goes at most, and if nobody says how far.
const MOST_FAR: f32 = 10_000.0;
/// Points of the path of a missile that scripts can ask for.
const POINTS: usize = 500;
/// Levels of detail are counted from 1 up to this one.
pub(crate) const MOST_LEVEL: u8 = 5;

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

/// Writes a number about the agent in the second place, if there is one.
fn number(m: &mut Machine, v: Given, get: impl FnOnce(&Mission, AgentId) -> i64) -> bool {
    known(m, v, |mission, id| Some(get(mission, id)))
}

/// The same for what not everybody has.
fn known(m: &mut Machine, v: Given, get: impl FnOnce(&Mission, AgentId) -> Option<i64>) -> bool {
    let value = about(m, v, 1, get).flatten();
    value.into_iter().for_each(|value| m.put(v, 0, value));
    true
}

/// The same for a number with digits behind the point.
fn real(m: &mut Machine, v: Given, get: impl FnOnce(&Mission, AgentId) -> f32) -> bool {
    about(m, v, 1, get).is_none_or(|value| m.put_real(v, 0, value.into()))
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

/// Changes the mesh that soldiers walk on. Looking through all of it counts as work.
fn change_paths(m: &mut Machine, does: impl FnOnce(&mut Paths) -> Result<(), Words>) -> bool {
    let Some(mission) = &mut m.mission else { return true };
    let count = mission.paths.faces();
    let changed = does(Arc::make_mut(&mut mission.paths));
    m.look(count);
    changed.map_or_else(|why| m.stop_for(why), |()| true)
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

/// Seconds, unless there are fewer than none.
fn seconds(m: &Machine, v: Given) -> Option<f32> {
    Some(m.get(v, 1)).filter(|seconds| *seconds >= 0).map(|seconds| seconds as f32)
}

/// Whether somebody has a mesh of this kind, by `bmm_`. The body and its clothes are always there, and a thing if he
/// has it.
fn has_mesh(mission: &Mission, id: AgentId, kind: i64) -> Option<u8> {
    let things = match kind {
        3 => Some(4),
        9..=12 => Some(kind - 9),
        13..=16 => Some(kind - 13),
        17..=20 => Some(kind - 17),
        24 | 25 => Some(7),
        _ => None,
    };
    let kind = u8::try_from(kind).ok().filter(|kind| *kind < MESHES)?;
    let items = &mission.agents.gear[id].items;
    things.is_none_or(|place| items[place as usize].is_some()).then_some(kind)
}

/// Changes a mesh of somebody, if he has it.
fn mesh(m: &mut Machine, v: Given, does: impl FnOnce(&mut Meshed, f64)) -> bool {
    let wanted = m.get(v, 1);
    let found = about(m, v, 0, |mission, id| Some((id, has_mesh(mission, id, wanted)?)));
    if let Some(((id, kind), mission)) = found.flatten().zip(m.mission.as_mut()) {
        let now = mission.time;
        does(mission.agents.extras_mut(id).meshes.entry(kind).or_default(), now);
    }
    true
}

/// Lets a mesh go from one of its frames to another one.
fn deform(m: &mut Machine, v: Given, cycles: bool) -> bool {
    let [from, to, lasts] = [2, 3, 4].map(|at| m.get(v, at));
    if lasts < 0 || cycles && lasts == 0 {
        return true;
    }
    let ([from, to], lasts) = ([from, to].map(|own| own.max(0) as f32), lasts as f32 / 1000.0);
    mesh(m, v, |own, begins| {
        own.deform = Some(Deform { from, to, begins, lasts, cycles, is_over: false });
    })
}

/// How a mesh of somebody is at present: its frame, and how much of its way is done.
fn deformed(mission: &Mission, id: AgentId, kind: i64) -> Option<(f32, f32)> {
    let kind = has_mesh(mission, id, kind)?;
    let own = mission.agents.extras(id).and_then(|own| own.meshes.get(&kind)?.deform);
    Some(own.map_or((0.0, 1.0), |own| own.at(mission.time)))
}

/// Gives somebody a sound of his own. One below 0 is silence.
fn sound(m: &mut Machine, v: Given, which: fn(&mut Extras) -> &mut [Option<i64>]) -> bool {
    let (kind, sound) = (usize::try_from(m.get(v, 1)), m.get(v, 2));
    if sound >= 0 && !m.is_sound(sound) {
        return true;
    }
    set(m, v, |own, _| {
        let place = kind.ok().and_then(|kind| which(own).get_mut(kind));
        place.into_iter().for_each(|place| *place = Some(sound));
    })
}

impl Machine {
    /// Whether the module has a sound with this number. Otherwise that is written down.
    pub(crate) fn is_sound(&mut self, number: i64) -> bool {
        let count = self.data().sounds.len();
        let is_known = usize::try_from(number).is_ok_and(|at| at < count);
        if !is_known {
            self.wrong(say!("there is no sound {number}", "没有编号是 {number} 的声音"));
        }
        is_known
    }
}

/// Events of single people that scripts can keep their triggers from.
const DISABLED: [i64; 4] = [-102, -109, -110, -113];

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
        about(m, v, 0, |mission, id| own(mission, id, false, |own| own.strikes > 1)).unwrap_or(true)
    }),
    ("agent_set_can_piercing", |m, v| {
        let most = many(m, v, 0);
        set(m, v, |own, _| own.pierces = most)
    }),
    ("agent_has_piercing", |m, v| {
        about(m, v, 0, |mission, id| own(mission, id, false, |own| own.pierces > 0)).unwrap_or(true)
    }),
    ("agent_set_crush_through", |m, v| {
        let how = u8::try_from(m.get(v, 1)).ok().filter(|how| *how <= 2);
        set(m, v, |own, _| own.crushes = how.unwrap_or(own.crushes))
    }),
    ("agent_get_crush_through", |m, v| {
        number(m, v, |mission, id| own(mission, id, 0, |own| own.crushes.into()))
    }),
    ("agent_set_dropped_items_prune_time", |m, v| {
        let seconds = seconds(m, v);
        set(m, v, |own, _| own.dropped = seconds.or(own.dropped))
    }),
    ("agent_set_missile_items_prune_time", |m, v| {
        let seconds = seconds(m, v);
        set(m, v, |own, _| own.missiles = seconds.or(own.missiles))
    }),
    ("agent_set_action_speed_modifier", |m, v| {
        let share = Some(m.get(v, 1)).filter(|share| (0..=1000).contains(share));
        set(m, v, |own, _| own.acts = share.map_or(own.acts, |share| share as f32 / 100.0))
    }),
    ("agent_get_action_speed_modifier", |m, v| {
        number(m, v, |mission, id| (own(mission, id, 1.0, |own| own.acts) * 100.0).round() as i64)
    }),
    ("agent_set_time_speed_multiplier", |m, v| {
        let share = m.values(v).real(1).min(100.0);
        set(m, v, |own, _| own.time = if share >= 0.0 { share } else { own.time })
    }),
    ("agent_get_time_speed_multiplier", |m, v| {
        real(m, v, |mission, id| own(mission, id, 1.0, |own| own.time))
    }),
    ("agent_add_stun", |m, v| {
        let seconds = f64::from(blends(m, v, 1));
        set(m, v, |own, now| own.stunned = own.stunned.max(now + seconds))
    }),
    // Only soldiers on foot do it, and not those whom somebody plays.
    ("agent_kick", |m, v| {
        let Some(id) = m.whom(v, 0) else { return true };
        let is_played = m.online.players().any(|own| own.agent == Some(id as i64));
        if let Some(mission) = m.mission.as_mut().filter(|own| own.player != Some(id))
            && !is_played
            && mission.agents.minds[id].can_kick
        {
            mission.agents.controls[id].kicks = true;
        }
        true
    }),
    // However it is called, it is how fast he goes ahead.
    ("agent_get_current_vertical_speed", |m, v| {
        number(m, v, |mission, id| whole(mission.agents.bodies[id].speed.y * 100.0))
    }),
    ("agent_set_current_vertical_speed", |m, v| {
        let speed = m.get(v, 1).clamp(-100_000, 100_000) as f32 / 100.0;
        if let Some((id, mission)) = m.whom(v, 0).zip(m.mission.as_mut()) {
            mission.agents.bodies[id].speed.y = speed;
        }
        true
    }),
    ("agent_accelerate", |m, v| {
        let Some([push]) = m.known_positions(v, [1]) else { return true };
        let more = Vec3::from(push.place).clamp_length_max(1000.0);
        let seconds = f64::from(m.values(v).real(2).clamp(0.0, 1000.0));
        if let Some((id, mission)) = m.whom(v, 0).zip(m.mission.as_mut()) {
            // Along the axes of the scene, while his own speed is seen from himself.
            let frame = mission.agents.frame(id);
            let body = &mut mission.agents.bodies[id];
            body.speed += frame.axes.transpose() * more.with_z(0.0);
            let up = body.lifts.unwrap_or(0.0) + more.z;
            mission.lift(id, up);
            if seconds > 0.0 {
                let now = mission.time;
                let own = mission.agents.extras_mut(id);
                own.slides = own.slides.max(now) + seconds;
            }
        }
        true
    }),
    ("agent_set_left_hand_weapon_collision", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| own.left_hits = on)
    }),
    ("agent_set_enable_tilt", |m, v| {
        let on = m.get(v, 1) != 0;
        set(m, v, |own, _| own.upright = !on)
    }),
    ("agent_get_horse_rotation_velocity", |m, v| {
        real(m, v, |mission, id| mission.agents.strides[id].turns)
    }),
    ("agent_set_rider_rotation_angles", |m, v| {
        let (kind, values) = (usize::try_from(m.get(v, 1)), m.values(v));
        let angles = [2, 3].map(|at| values.real(at).to_radians().clamp(0.0, TAU));
        set(m, v, |own, _| {
            if let Some(kind) = kind.ok().filter(|kind| *kind < TURNS) {
                own.twists.get_or_insert_with(|| Box::new(TWIST))[kind] = angles;
            }
        })
    }),
    ("agent_get_rider_rotation_angles", |m, v| {
        let (kind, side, unit) = (m.get(v, 2), m.get(v, 3), m.state.multiplier as f32);
        known(m, v, |mission, id| {
            let angles =
                own(mission, id, TWIST, |own| own.twists.as_deref().copied().unwrap_or(TWIST));
            let angles = angles.get(usize::try_from(kind).ok()?)?;
            let angle = angles.get(usize::try_from(side).ok()?)?;
            // A little more, for what is lost in the numbers.
            Some((angle.to_degrees() * unit + 1e-3) as i64)
        })
    }),
    ("agent_set_default_rider_rotation_angles", |m, v| set(m, v, |own, _| own.twists = None)),
    ("agent_set_trigger_disabled", |m, v| {
        let (kind, off) = (m.get(v, 1), m.get(v, 2) != 0);
        set(m, v, |own, _| {
            if DISABLED.contains(&kind) {
                _ = if off { own.unheard.insert(kind) } else { own.unheard.remove(&kind) };
            }
        })
    }),
    ("agent_is_trigger_disabled", |m, v| {
        let kind = m.get(v, 1);
        about(m, v, 0, |mission, id| own(mission, id, false, |own| own.unheard.contains(&kind)))
            .unwrap_or(true)
    }),
    ("agent_set_footstep_sound", |m, v| sound(m, v, |own| &mut own.steps)),
    ("agent_set_voice_sound", |m, v| sound(m, v, |own| &mut own.voices)),
    ("agent_set_forced_lod", |m, v| {
        let level = u8::try_from(m.get(v, 1)).ok().filter(|level| *level <= MOST_LEVEL);
        set(m, v, |own, _| own.level = level.unwrap_or(own.level))
    }),
    ("agent_body_meta_mesh_set_visibility", |m, v| {
        let hidden = m.get(v, 2) == 0;
        mesh(m, v, |own, _| own.hidden = hidden)
    }),
    ("agent_body_meta_mesh_set_vertex_keys_time_point", |m, v| {
        let frame = m.get(v, 2).max(0) as f32;
        mesh(m, v, |own, begins| {
            let (from, to, lasts, cycles, is_over) = (frame, frame, 0.0, false, true);
            own.deform = Some(Deform { from, to, begins, lasts, cycles, is_over });
        })
    }),
    ("agent_body_meta_mesh_deform_in_range", |m, v| deform(m, v, false)),
    ("agent_body_meta_mesh_deform_in_cycle_loop", |m, v| deform(m, v, true)),
    ("agent_body_meta_mesh_get_current_deform_progress", |m, v| {
        let kind = m.get(v, 2);
        known(m, v, |mission, id| Some((deformed(mission, id, kind)?.1 * 100.0) as i64))
    }),
    ("agent_body_meta_mesh_get_current_deform_frame", |m, v| {
        let kind = m.get(v, 2);
        known(m, v, |mission, id| Some(whole(deformed(mission, id, kind)?.0)))
    }),
    ("agent_get_current_ai_mesh_face_group", |m, v| {
        number(m, v, |mission, id| {
            mission.paths.group(mission.agents.frame(id).at).map_or(-1, i64::from)
        })
    }),
    ("ai_mesh_face_group_show_hide", |m, v| {
        let (group, closed) = (m.get(v, 0), m.get(v, 1) == 0);
        change_paths(m, |paths| {
            i32::try_from(group).iter().for_each(|group| paths.close(*group, closed));
            Ok(())
        })
    }),
    ("ai_mesh_face_group_translate", |m, v| {
        let (group, by) = (m.get(v, 0), m.known_positions(v, [1]));
        let (Ok(group), Some([by])) = (i32::try_from(group), by) else { return true };
        change_paths(m, |paths| paths.shift(group, by.place.into()))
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
        let Some(Some(action)) = m.action(v, 2) else { return true };
        number(m, v, |mission, id| {
            let to = own(mission, id, None, |own| own.personal.get(&action).copied());
            to.unwrap_or(action).into()
        })
    }),
    ("agent_set_default_animations", |m, v| set(m, v, |own, _| own.personal.clear())),
    ("agent_set_bone_rotation", |m, v| {
        let (bone, lasts) = (m.get(v, 1), blends(m, v, 3));
        let count = about(m, v, 0, |mission, id| {
            let figure = mission.rules.body(mission.agents.kinds[id]);
            figure.map_or(0, |figure| figure.skeleton.bones())
        });
        // A bone that the skeleton does not have is passed over.
        let bone = usize::try_from(bone).ok().filter(|bone| *bone < count.unwrap_or(0));
        let (Some(bone), Some([turned])) = (bone, m.known_positions(v, [2])) else { return true };
        if !has_room(m) {
            return true;
        }
        let Frame { axes, .. } = turned.into();
        let axis = |n: usize, usual: Vec3| axes.col(n).normalize_or(usual);
        let axes = Mat3::from_cols(axis(0, Vec3::X), axis(1, Vec3::Y), axis(2, Vec3::Z));
        let to = Quat::from_mat3(&axes).normalize();
        set(m, v, |own, begins| {
            if own.bones.len() < MOST_CHANGED || own.bones.contains_key(&bone) {
                let from = own.bones.get(&bone).map_or(Quat::IDENTITY, |turn| turn.at(begins));
                own.bones.insert(bone, Turn { from, to, begins, lasts });
            }
        })
    }),
    ("agent_clear_bone_rotations", |m, v| {
        let lasts = blends(m, v, 1);
        let turned = about(m, v, 0, |mission, id| own(mission, id, 0, |own| own.bones.len()));
        m.look(turned.unwrap_or(0));
        set(m, v, |own, begins| {
            let to = Quat::IDENTITY;
            let back = |(bone, turn): (&usize, &Turn)| {
                (*bone, Turn { from: turn.at(begins), to, begins, lasts })
            };
            own.bones = match lasts > 0.0 {
                true => own.bones.iter().map(back).collect(),
                false => BTreeMap::new(),
            };
        })
    }),
    ("agent_ai_set_simple_behavior", |m, v| {
        let (behavior, seconds) = (m.get(v, 1), or(m, v, 2, 0));
        let Some(behavior) = i32::try_from(behavior).ok().filter(|own| (0..16).contains(own))
        else {
            return true;
        };
        set(m, v, |own, now| {
            let until = if seconds > 0 { now + seconds as f64 } else { f64::INFINITY };
            own.behaves = Some((behavior, until));
        })
    }),
    // What they ask.
    ("agent_get_ground_scene_prop", |m, v| {
        let at = about(m, v, 1, |mission, id| mission.agents.frame(id).at);
        let Some(at) = at else { return true };
        let on = m.ask_ground(|ground| on_what(ground, at));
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
        // It looks back to where he comes from.
        let goal = about(m, v, 1, |mission, id| {
            let (goal, at) = (mission.goal(id)?.at, mission.agents.frame(id).at);
            let back = (at - goal).with_z(0.0);
            Some(Frame::upright(goal, (-back.x).atan2(back.y)))
        });
        goal.flatten().is_none_or(|goal| m.put_position(v, 0, goal.into()))
    }),
    ("agent_get_position_in_group", |m, v| {
        look_at_all(m);
        let place = about(m, v, 1, |mission, id| {
            mission.place_in_division(id).unwrap_or_else(|| mission.agents.frame(id))
        });
        // The way that he looks does not belong to it.
        place.is_none_or(|place| m.put_position(v, 0, Frame::upright(place.at, 0.0).into()))
    }),
    ("cast_ray_agents", |m, v| {
        let Some([_, ray]) = m.known_positions(v, [1, 2]) else { return true };
        let ray = Frame::from(ray);
        let far = m.values(v).real(3);
        let far = if far == 0.0 { MOST_FAR } else { far };
        let to = ray.at + ray.axes.y_axis.normalize_or_zero() * far.clamp(-MOST_FAR, MOST_FAR);
        look_at_all(m);
        let most = m.steps_left();
        let found = m.mission.as_ref().map(|mission| mission.first_on(ray.at, to, most));
        let (found, cost) = found.unwrap_or((None, 0));
        m.look(cost as usize);
        m.put(v, 0, found.map_or(-1, |(id, ..)| id as i64));
        let Some((_, at, bone)) = found else { return false };
        m.state.registers[0] = bone as i64;
        m.put_position(v, 1, Position::from(Frame { at, axes: ray.axes }))
    }),
    ("position_align_to_ground", |m, v| {
        let (ahead, sets) = (or(m, v, 1, 0) != 0, or(m, v, 2, 0) != 0);
        let Some([position]) = m.known_positions(v, [0]) else { return true };
        let mut frame = Frame::from(position);
        let below = [Vec3::Z * 0.5, Vec3::NEG_Z * FAR].map(|off| frame.at + off);
        let Some(touch) = m.ask_ground(|ground| ground.touches(below[0], below[1])) else {
            return true;
        };
        // Whatever way it looked, it turns to the north first.
        let normal = touch.normal;
        let right = match ahead {
            true => normal.cross(Vec3::Z).normalize_or(Vec3::X),
            false => Vec3::Y.cross(normal).normalize_or(Vec3::X),
        };
        frame.axes = match ahead {
            true => Mat3::from_cols(right, normal, right.cross(normal)),
            false => Mat3::from_cols(right, normal.cross(right), normal),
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
        let point = usize::try_from(m.get(v, 1)).ok().filter(|point| *point < POINTS);
        let (Some(missile), Some(point)) = (m.known_missile(v, 2), point) else { return true };
        m.look(point);
        let Some(mission) = &m.mission else { return true };
        let [from, to] = [point, point + 1].map(|point| mission.path_point(&missile, point));
        m.put_position(v, 0, crate::shots::along(from, to - from))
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
