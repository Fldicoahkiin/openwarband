//! What scripts make people in a mission do and suffer, and what they ask about them for that.

use crate::{
    machine::{Does, Event, Given, Machine},
    shown::or,
    teams::look_at_all,
    triggers::Place,
};
use openwarband_mission::{Act, AgentId, Blow, Defence, Hurts, Item, MOST_BLOWS, Swing, Way};
use openwarband_words::say;

/// Offers that may be open at once.
const MOST_OFFERS: usize = 1 << 12;
/// Seconds for which somebody tries to begin a strike that a script wants from him.
const TRIES: f64 = 2.0;
/// The bone that a blow of a script meets: the chest.
const CHEST: usize = 7;

impl Machine {
    /// Lets somebody hurt another one as a script says. Without points they are those of the weapon, which is
    /// the one that he holds if none is named. Gives how much health it has cost.
    fn deliver(&mut self, by: AgentId, to: AgentId, points: i64, item: i64) -> i64 {
        let Some(mission) = &self.mission else { return 0 };
        let kinds = &mission.rules.items;
        let named = u32::try_from(item).ok().filter(|kind| (*kind as usize) < kinds.len());
        let weapon = named.map(|kind| Item::new(kinds, kind, 0)).or(mission.held(by));
        let kind = weapon.and_then(|own| own.of(kinds));
        let law = mission.rules.laws.damage.run.clone();
        let (raw, hurts) = match (points > 0, named.and(kind)) {
            (true, _) => (points as f32, kind.map_or(Hurts::Blunt, |kind| kind.swing.hurts)),
            (false, Some(kind)) => {
                let edge = if kind.swing.points > 0 { kind.swing } else { kind.thrust };
                (edge.points as f32, edge.hurts)
            }
            (false, None) => law(mission, &Swing { by, to, way: Way::Over, pace: 1.0 }),
        };
        // Points that a script gives are what it takes. Those of a weapon have to get through the armor.
        let damage = match points > 0 {
            true => raw,
            false => {
                let armor = mission.armor(to, CHEST);
                openwarband_mission::soaked(&mission.fighting, raw, hurts, armor)
            }
        };
        let (own, other) = (mission.agents.frame(by).at, mission.agents.frame(to).at);
        let blow = Blow {
            by,
            to,
            weapon,
            missile: None,
            horse: None,
            way: Way::Over,
            hurts,
            raw,
            damage,
            at: other + glam::Vec3::Z * 1.2,
            from: (own - other).with_z(0.0).normalize_or(glam::Vec3::Y),
            bone: CHEST,
            blocked: false,
            beyond: damage,
            met: Defence::None,
            pierces: false,
        };
        let (template, before) = (mission.template, mission.agents.lives[to].health);
        // What the trigger of a blow does to the same one counts at once, and no trigger hears of it.
        if self.hitting == Some(to) {
            self.strike(Place::Mission(template), &blow, damage);
            return 0;
        }
        if self.delivers {
            // The trigger of a blow gives another one. It counts in the next step.
            self.spend(std::mem::size_of::<Blow>());
            let has_room = self.mission.as_mut().is_some_and(|mission| mission.add_blow(blow));
            if !has_room {
                self.stop_for(say!(
                    "{MOST_BLOWS} blows are waiting for the next step, and there is no room for more",
                    "已有 {MOST_BLOWS} 次伤害等着下一步结算，放不下更多"
                ));
            }
            return 0;
        }
        self.delivers = true;
        self.tell_blow(Place::Mission(template), &blow);
        self.delivers = false;
        let after = self.mission.as_ref().map_or(before, |own| own.agents.lives[to].health);
        (before - after).max(0.0).round() as i64
    }
}

/// Two agents, by the numbers in two values. None if either is not there or has fallen.
fn both(m: &mut Machine, v: Given, at: [usize; 2]) -> Option<[AgentId; 2]> {
    let [one, other] = at.map(|n| m.whom(v, n));
    let both = [one?, other?];
    let agents = &m.mission.as_ref()?.agents;
    both.iter().all(|id| agents.is_alive(*id)).then_some(both)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("agent_deliver_damage_to_agent", |m, v| {
        let (points, item) = (or(m, v, 2, 0), or(m, v, 3, -1));
        if let Some([by, to]) = both(m, v, [0, 1]) {
            m.deliver(by, to, points, item);
        }
        true
    }),
    ("agent_deliver_damage_to_agent_advanced", |m, v| {
        let (points, item) = (or(m, v, 3, 0), or(m, v, 4, -1));
        let fights = |m: &Machine, [by, to]: &[AgentId; 2]| {
            m.mission.as_ref().is_some_and(|mission| mission.relation(*by, *to) < 0)
        };
        let both = both(m, v, [1, 2]).filter(|both| fights(m, both));
        let cost = both.map_or(0, |[by, to]| m.deliver(by, to, points, item));
        m.put(v, 0, cost);
        true
    }),
    ("agent_set_attack_action", |m, v| {
        let (way, holds) = (m.get(v, 1), or(m, v, 2, 0) != 0);
        act(m, v, |now| Way::of(way).map(|way| Act::Strike { way, holds, until: now + TRIES }))
    }),
    ("agent_set_defend_action", |m, v| {
        // For how long is what the third value seems to say.
        let (way, seconds) = (m.get(v, 1), or(m, v, 2, 0).max(0) as f64 / 1000.0);
        act(m, v, |now| Way::of(way).map(|way| Act::Parry { way, until: now + seconds }))
    }),
    ("remove_agent", |m, v| {
        if let (Some(id), Some(mission)) = (m.whom(v, 0), &mut m.mission) {
            mission.remove(id);
        }
        true
    }),
    ("agent_ai_get_num_cached_enemies", |m, v| {
        look_at_all(m);
        let id = m.whom(v, 1);
        let count = id.zip(m.mission.as_mut()).map_or(0, |(id, own)| own.enemies_near(id).len());
        m.put(v, 0, count as i64);
        true
    }),
    ("agent_ai_get_cached_enemy", |m, v| {
        look_at_all(m);
        let (id, place) = (m.whom(v, 1), usize::try_from(m.get(v, 2)));
        let enemy = id.zip(m.mission.as_mut()).zip(place.ok()).and_then(|((id, own), place)| {
            let enemy = *own.enemies_near(id).get(place)?;
            (own.agents.there[enemy] && own.agents.is_alive(enemy)).then_some(enemy as i64)
        });
        m.put(v, 0, enemy.unwrap_or(-1));
        true
    }),
    ("agent_add_offer_with_timeout", |m, v| {
        let (to, by, lasts) = (m.get(v, 0), m.get(v, 1), or(m, v, 2, 0));
        let Some(now) = m.mission.as_ref().map(|mission| mission.time) else { return true };
        let until = if lasts > 0 { now + lasts as f64 / 1000.0 } else { f64::INFINITY };
        if m.offers.len() >= MOST_OFFERS {
            m.look(m.offers.len());
            m.offers.retain(|_, until| *until >= now);
        }
        if m.offers.len() >= MOST_OFFERS {
            return m.stop_for(say!(
                "{MOST_OFFERS} offers are open, and there is no room for more",
                "已有 {MOST_OFFERS} 个邀请没有结束，放不下更多"
            ));
        }
        m.offers.insert((to, by), until);
        true
    }),
    ("agent_check_offer_from_agent", |m, v| {
        let offer = m.offers.get(&(m.get(v, 0), m.get(v, 1)));
        offer.zip(m.mission.as_ref()).is_some_and(|(until, mission)| *until >= mission.time)
    }),
    ("agent_get_bone_position", |m, v| {
        let (id, bone) = (m.whom(v, 1), m.get(v, 2));
        let is_global = or(m, v, 3, 0) != 0;
        let Some((id, mission)) = id.zip(m.mission.as_ref()) else { return true };
        let bones = mission.rules.body(mission.agents.kinds[id]);
        let bones = bones.map(|figure| mission.bones(figure, id)).unwrap_or_default();
        let count = bones.len();
        let own = mission.agents.frame(id);
        let place = usize::try_from(bone).ok().and_then(|bone| bones.get(bone).copied());
        m.look(count);
        // One that the skeleton does not have is passed over.
        let Some(place) = place else { return true };
        let place = match is_global {
            true => place,
            false => glam::Affine3A::from_mat3_translation(own.axes, own.at).inverse() * place,
        };
        let axes = glam::Mat3::from(place.matrix3);
        let frame = openwarband_mission::Frame { at: place.translation.into(), axes };
        m.put_position(v, 0, frame.into())
    }),
    ("close_order_menu", |m, _| {
        m.tell(Event::Asked { operation: "close_order_menu", values: vec![] }, 0)
    }),
];

/// Lets somebody do something with his hands, or lets him decide again.
fn act(m: &mut Machine, v: Given, what: impl FnOnce(f64) -> Option<Act>) -> bool {
    let id = m.whom(v, 0);
    if let (Some(id), Some(mission)) = (id, &mut m.mission) {
        let now = mission.time;
        mission.agents.minds[id].acts = what(now);
        if mission.agents.minds[id].acts.is_none() {
            let control = &mut mission.agents.controls[id];
            (control.attack, control.parry) = (None, None);
        }
    }
    true
}
