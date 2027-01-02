//! Bows, crossbows and what is thrown: how somebody shoots, how a missile flies, and whom it hits.
//!
//! A missile has its own speed from `item_kinds1.txt`, falls, and is slowed by the air as `module.ini` says. How far shots go
//! astray has not been compared with the original yet.

use crate::{
    Actions, AgentId, Attack, Blow, CONFIG, Defence, Ground, Handled, Hurts, Item, ItemKind,
    ItemType, Kind, Mission, Start, Struck, ThingId, Way,
    contact::first_bone,
    damage::{self, Flying},
    fight::{self, How},
    itp, melee, shape,
    step::{STEP, Squares, each_hard},
};
use glam::{Affine3A, BVec4A, Quat, Vec2, Vec3, Vec3Swizzles, Vec4};
use openwarband_table::{Origin, Parameter, Parameters, Words, say};

/// Missiles that fly or lie around at once. Beyond that the oldest ones are gone.
const MOST_LYING: usize = 512;
const MOST_FLYING: usize = 1 << 14;
pub(crate) const GRAVITY: f32 = 9.8;
/// Metres above his feet from which somebody shoots, and in front of his middle.
const HIGH: f32 = 1.5;
const AHEAD: f32 = 0.5;
/// Seconds after which a missile that has hit nothing is gone.
const LONGEST: f64 = 20.0;

const INI: &str = "module.ini";
const SKILLS: &str = "skills.txt";

pub static SHOOTING: [Parameter; 10] = [
    Parameter::number(
        "shot.friction",
        0.002,
        [0.0, 1.0],
        Origin::File(INI, "air_friction_arrow"),
        || {
            say!(
                "How much the air slows an arrow, by the square of its speed.",
                "空气让箭慢下来多少，按速度的平方算。"
            )
        },
    ),
    Parameter::number(
        "shot.friction_bullet",
        0.002,
        [0.0, 1.0],
        Origin::File(INI, "air_friction_bullet"),
        || say!("The same for a bullet.", "对子弹是多少。"),
    ),
    Parameter::number(
        "shot.speed_power",
        1.9,
        [1.0, 2.0],
        Origin::File(INI, "missile_damage_speed_power"),
        || {
            say!(
                "The power by which the damage of a missile goes with what is left of its speed.",
                "箭矢的伤害按剩下的速度的几次方变。"
            )
        },
    ),
    Parameter::number(
        "shot.penetrates",
        30.0,
        [0.0, 10000.0],
        Origin::File(INI, "shield_penetration_offset"),
        || {
            say!(
                "Points of damage that a missile needs to go through a shield that resists nothing.",
                "盾没有抗性时，多少点伤害能射穿它。"
            )
        },
    ),
    Parameter::number(
        "shot.penetrates_by_shield",
        3.0,
        [0.0, 10000.0],
        Origin::File(INI, "shield_penetration_factor"),
        || say!("What each point of the shield adds to that.", "盾的抗性每一点再加多少。"),
    ),
    Parameter::number(
        "shot.power_draw",
        0.14,
        [0.0, 10.0],
        Origin::File(SKILLS, "skl_power_draw"),
        || {
            say!(
                "The share by which each level of power draw adds to the damage of a bow.",
                "强弓每一级让弓的伤害多几成。"
            )
        },
    ),
    Parameter::number(
        "shot.power_throw",
        0.1,
        [0.0, 10.0],
        Origin::File(SKILLS, "skl_power_throw"),
        || {
            say!(
                "The share by which each level of power throw adds to the damage of what is thrown.",
                "强掷每一级让投掷的伤害多几成。"
            )
        },
    ),
    Parameter::number(
        "shot.lies",
        180.0,
        [0.0, 86400.0],
        Origin::File(CONFIG, "fMissileItemPruneTime"),
        || {
            say!(
                "Seconds for which something that was shot stays where it has hit.",
                "射出去的东西在打中的地方留多少秒。"
            )
        },
    ),
    Parameter::number("shot.spread", 0.03, [0.0, 1.0], Origin::Unknown, || {
        say!(
            "Radians by which the shots of somebody without any proficiency go astray, at most.",
            "熟练度是 0 的人，射出去最多偏多少弧度。"
        )
    }),
    Parameter::number("shot.spread_by_proficiency", 0.01, [0.0, 1.0], Origin::Unknown, || {
        say!(
            "How much each point of proficiency divides that by: 0.01 halves it at 100.",
            "熟练度每一点把它除小多少：0.01 是到 100 点时减半。"
        )
    }),
];

/// [`SHOOTING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooting {
    pub friction: f32,
    pub friction_bullet: f32,
    pub lies: f32,
    pub speed_power: f32,
    pub penetrates: f32,
    pub penetrates_by_shield: f32,
    pub power_draw: f32,
    pub power_throw: f32,
    pub spread: f32,
    pub spread_by_proficiency: f32,
}

impl Shooting {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            friction: number("shot.friction"),
            friction_bullet: number("shot.friction_bullet"),
            lies: number("shot.lies"),
            speed_power: number("shot.speed_power"),
            penetrates: number("shot.penetrates"),
            penetrates_by_shield: number("shot.penetrates_by_shield"),
            power_draw: number("shot.power_draw"),
            power_throw: number("shot.power_throw"),
            spread: number("shot.spread"),
            spread_by_proficiency: number("shot.spread_by_proficiency"),
        }
    }
}

impl Default for Shooting {
    fn default() -> Self {
        Self::of(&Parameters::of(&SHOOTING))
    }
}

/// The movements of a weapon that shoots, or that is thrown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shot {
    pub ready: Option<u16>,
    pub release: Option<u16>,
    /// Only for those that have to be loaded after each shot.
    pub reload: Option<u16>,
}

/// By the number of [`shot`].
const NAMES: [&str; 9] = [
    "bow",
    "bow_mounted",
    "crossbow",
    "javelin",
    "throwing_knife",
    "throwing_axe",
    "stone",
    "pistol",
    "musket",
];

pub(crate) fn shots(actions: &Actions) -> [Shot; NAMES.len()] {
    NAMES.map(|name| {
        let find = |start: &str| actions.find(&format!("{start}_{name}"));
        Shot { ready: find("ready"), release: find("release"), reload: find("reload") }
    })
}

/// Which of the movements belong to a weapon: `itcf_shoot_mask` in `header_items.py`.
pub(crate) fn shot(kind: &ItemKind, rides: bool) -> Option<usize> {
    Some(match kind.capabilities >> 12 & 0xff {
        0x01 if rides => 1,
        0x01 => 0,
        0x04 => 2,
        0x02 | 0x40 => 3,
        0x20 => 4,
        0x30 => 5,
        0x10 => 6,
        0x70 => 7,
        0x80 => 8,
        _ => return None,
    })
}

/// Metres around something that flies which hit, and the bone that carries a shield.
const THICK: f32 = 0.01;
const ARM: usize = 12;

/// Where a shield is that somebody has on him and not in his hand, by `itcf_carry_`: the bone, the place on it, and how it
/// is turned there.
fn carried_at(place: u64) -> Option<(usize, Vec3, Quat)> {
    let (bone, at, aside, up) = match place {
        0x12 => (8, Vec3::new(-0.19, 0.04, -0.18), 3.299, 1.1),
        0x13 => (8, Vec3::new(-0.22, -0.06, -0.20), 3.138, 1.1),
        0x14 => (0, Vec3::new(0.18, -0.10, -0.10), 2.199, 0.0),
        0x18 => (8, Vec3::new(-0.06, 0.18, -0.20), -3.299, 1.571),
        _ => return None,
    };
    Some((bone, at, Quat::from_rotation_y(aside) * Quat::from_rotation_z(up)))
}

/// Seconds for which something that flies meets others where the one who shot it has seen them.
const FRESH: f64 = 0.4;

/// Something that flies, or that has hit the ground and lies there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Missile {
    /// Counted from the beginning of the mission.
    pub number: u32,
    pub by: AgentId,
    pub weapon: Item,
    /// The arrow, the bolt, or the thrown weapon itself.
    pub item: Item,
    pub at: Vec3,
    /// Metres a second.
    pub flies: Vec3,
    /// How fast it was at first, and the points that it has carried along since.
    pub launched: f32,
    pub damage: f32,
    pub born: f64,
    pub lies: bool,
    /// Where it was let go, and how fast.
    pub begins: [Vec3; 2],
    /// Through how many people it still goes on, and the last ones that it has gone through.
    pub pierces: u32,
    pub(crate) met: [Option<AgentId>; 4],
    /// When it is taken away, once it lies there.
    pub ends: Option<f64>,
    /// The prop that it has hit.
    pub on: Option<ThingId>,
}

/// Something that was shot, at the moment that it meets somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub by: AgentId,
    pub weapon: Item,
    /// The arrow, the bolt, or the thrown weapon itself.
    pub item: Item,
    /// The points that it has carried along.
    pub points: f32,
    /// How fast both meet, as a share of how fast it was at first.
    pub speed: f32,
    /// What is left of it: 1 at first, and less once it has gone through something.
    pub left: f32,
}

/// The points that a shot carries along: those of a bow and of its arrow together, or those of what was thrown.
fn carries(kinds: &[ItemKind], weapon: Item, item: Item) -> f32 {
    let adds = weapon
        .of(kinds)
        .is_some_and(|kind| matches!(kind.what, ItemType::Bow | ItemType::Crossbow));
    let more = if adds { item.damage(kinds, true).points } else { 0 };
    (weapon.damage(kinds, true).points + more) as f32
}

/// What a shot does without armor: the usual rule for [`crate::Laws`]. It hurts as the weapon says.
pub(crate) fn hardness(mission: &Mission, flight: &Flight) -> (f32, Hurts) {
    let (rules, able) = (&mission.shooting, &mission.agents.able[flight.by]);
    let Some(own) = flight.weapon.of(&mission.rules.items) else { return (0.0, Hurts::Cut) };
    let which = fight::proficiency(own.what, false);
    let flying = Flying {
        what: own.what,
        points: flight.points,
        speed: flight.speed,
        left: flight.left,
        factor: mission.agents.factors[flight.by].ranged_damage,
        strength: able.strength,
        proficiency: which.map_or(0, |which| able.proficiencies[which]).max(0),
        power: if own.what == ItemType::Bow { able.power_draw } else { able.power_throw }.max(0),
        difficulty: own.difficulty,
        rides: mission.agents.riding[flight.by].horse.map(|_| able.horse_archery.max(0)),
        rain: mission.rains,
    };
    let powers = [rules.speed_power, rules.power_draw, rules.power_throw];
    (damage::shot(&mission.fighting, &flying, powers), own.thrust.hurts)
}

impl Mission {
    /// The place of what the weapon in his hand shoots: arrows for a bow, or the thrown weapon itself.
    pub fn ammo_for(&self, id: AgentId) -> Option<usize> {
        let kinds = &self.rules.items;
        let gear = &self.agents.gear[id];
        let held = usize::from(gear.held[0]?);
        let wanted = match gear.items.get(held)?.as_ref()?.of(kinds)?.what {
            ItemType::Bow => ItemType::Arrows,
            ItemType::Crossbow => ItemType::Bolts,
            ItemType::Pistol | ItemType::Musket => ItemType::Bullets,
            ItemType::Thrown => return gear.items[held].filter(|item| item.ammo > 0).map(|_| held),
            _ => return None,
        };
        let good = |item: &Item| item.ammo > 0 && item.of(kinds).is_some_and(|k| k.what == wanted);
        gear.items[..crate::WEAPON_SLOTS].iter().position(|item| item.as_ref().is_some_and(good))
    }

    /// Metres a second of what he shoots.
    pub(crate) fn shot_speed(&self, id: AgentId) -> f32 {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        kind.map_or(0.0, |kind| kind.missile_speed.clamp(1, 2000) as f32)
    }

    /// Where a shot of somebody begins.
    pub(crate) fn muzzle(&self, id: AgentId) -> Vec3 {
        let body = &self.agents.bodies[id];
        let ahead = Quat::from_rotation_z(body.look.x) * Vec3::Y;
        self.agents.at(id) + Vec3::Z * HIGH + ahead * AHEAD
    }

    /// Lets go what he has drawn or holds, and takes one from his ammunition.
    pub(crate) fn launch(&mut self, id: AgentId) {
        let (Some(weapon), Some(place)) = (self.held(id), self.ammo_for(id)) else { return };
        let Some(own) = self.agents.gear[id].items[place].as_mut() else { return };
        let missile = *own;
        own.ammo -= 1;
        if own.ammo <= 0 && missile.kind == weapon.kind {
            let gear = &mut self.agents.gear[id];
            gear.items[place] = None;
            gear.held[0] = None;
        }
        let is_gone =
            |kind: &ItemKind| kind.what == ItemType::Thrown && kind.has(itp::REMOVE_ON_USE);
        if missile.of(&self.rules.items).is_some_and(is_gone) {
            self.note(id, Handled::Spent(missile));
        }
        let look = self.agents.bodies[id].look;
        let which = match weapon.of(&self.rules.items).map(|kind| kind.what) {
            Some(ItemType::Bow) => 3,
            Some(ItemType::Crossbow) => 4,
            Some(ItemType::Thrown) => 5,
            _ => 6,
        };
        let practised = self.agents.able[id].proficiencies[which].max(0) as f32;
        let accuracy = self.agents.factors[id].accuracy.max(0.01);
        let spread = self.shooting.spread
            / (1.0 + practised * self.shooting.spread_by_proficiency)
            / accuracy;
        let off = [self.draw(id), self.draw(id)].map(|share| (share * 2.0 - 1.0) * spread);
        let way = Quat::from_rotation_z(look.x + off[0]) * Quat::from_rotation_x(look.y + off[1]);
        let flies = way * Vec3::Y * self.shot_speed(id);
        // It flies only once, however often he goes through it. One without room is not there.
        if self.replays {
            return;
        }
        let _ = self.add_missile(id, self.muzzle(id), flies, weapon, missile);
    }

    /// Lets something fly that somebody has shot. The error says why there is no room for it.
    pub fn add_missile(
        &mut self,
        by: AgentId,
        at: Vec3,
        flies: Vec3,
        weapon: Item,
        item: Item,
    ) -> Result<(), Words> {
        let flying = self.missiles.iter().filter(|missile| !missile.lies).count();
        // Those that a script has taken away again are still told to the others.
        if flying.max(self.shots.len()) >= MOST_FLYING {
            return Err(say!(
                "{MOST_FLYING} missiles are flying, and there is no room for more",
                "已有 {MOST_FLYING} 支箭在飞，放不下更多"
            ));
        }
        let missile = Missile {
            number: self.shot_count,
            by,
            weapon,
            item,
            at,
            flies,
            launched: flies.length(),
            damage: carries(&self.rules.items, weapon, item),
            born: self.time,
            lies: false,
            begins: [at, flies],
            pierces: self.agents.extras(by).map_or(0, |own| own.pierces),
            met: [None; 4],
            ends: None,
            on: None,
        };
        self.shot_count = self.shot_count.wrapping_add(1);
        self.missiles.push(missile);
        self.shots.push(missile);
        Ok(())
    }

    /// What was shot since the last call, as it left the weapon.
    pub fn take_shots(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.shots)
    }

    /// What has gone under water since the last call, where it did. It is gone from there on.
    pub fn take_dives(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.dives)
    }

    /// What has come to lie on something since the last call.
    pub fn take_lands(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.lands)
    }

    /// Where something that flies is so many steps after it was let go, if nothing is in its way.
    pub fn path_point(&self, missile: &Missile, point: usize) -> Vec3 {
        let bullet =
            missile.item.of(&self.rules.items).is_some_and(|k| k.what == ItemType::Bullets);
        let friction = if bullet { self.shooting.friction_bullet } else { self.shooting.friction };
        let [mut at, mut flies] = missile.begins;
        for _ in 0..point.min(500) {
            flies += (Vec3::NEG_Z * GRAVITY - flies * flies.length() * friction) * STEP;
            at += flies * STEP;
        }
        at
    }

    /// Something that flies, by its number.
    pub fn missile(&self, number: i64) -> Option<&Missile> {
        self.missiles.iter().find(|own| i64::from(own.number) == number && !own.lies)
    }

    /// Lets all missiles fly on, and finds what they hit.
    pub(crate) fn fly(&mut self, ground: &dyn Ground, seconds: f32) {
        if self.missiles.iter().all(|missile| missile.lies && missile.ends.is_none()) {
            return;
        }
        let rules = self.rules.clone();
        let mut missiles = std::mem::take(&mut self.missiles);
        let fastest = missiles.iter().map(|missile| missile.flies.length()).fold(0.0, f32::max);
        let late = if self.has_late() { fight::LATE } else { 0.0 };
        let squares = self.gather((fastest * seconds + 2.0 + late).min(200.0));
        let (mut blows, mut struck, mut dives) = (vec![], vec![], vec![]);
        let mut lands = vec![];
        let (now, water) = (self.time, self.water);
        missiles.retain_mut(|missile| {
            if missile.lies {
                return missile.ends.is_none_or(|ends| now < ends);
            }
            let bullet = missile.item.of(&rules.items).is_some_and(|k| k.what == ItemType::Bullets);
            let friction =
                if bullet { self.shooting.friction_bullet } else { self.shooting.friction };
            let slows = missile.flies * missile.flies.length() * friction;
            missile.flies += (Vec3::NEG_Z * GRAVITY - slows) * seconds;
            (missile.at + missile.flies * seconds).is_finite() && now - missile.born <= LONGEST
        });
        let flying: Vec<&Missile> = missiles.iter().filter(|missile| !missile.lies).collect();
        let lines: Vec<[Vec3; 2]> =
            flying.iter().map(|own| [own.at, own.at + own.flies * seconds]).collect();
        let ways = lines.iter().zip(ground.touch_all(&lines)).map(|([at, to], wall)| {
            let end = wall.map_or(*to, |wall| wall.at);
            // Whatever lies above the water is met first.
            let dives_in = at.z > water && end.z <= water;
            let wall = wall.filter(|_| !dives_in);
            let part = (at.z - water) / (at.z - end.z);
            (if dives_in { at.lerp(end, part).with_z(water) } else { end }, dives_in, wall)
        });
        let ways: Vec<_> = flying.into_iter().zip(ways).collect();
        let met = each_hard(&ways, |(missile, (end, ..))| self.touches(missile, *end, &squares));
        let ways: Vec<_> = ways.into_iter().map(|(_, way)| way).collect();
        let mut ways = ways.into_iter().zip(met);
        missiles.retain_mut(|missile| {
            if missile.lies {
                return true;
            }
            let Some(((end, dives_in, wall), met)) = ways.next() else { return true };
            if let Some(None) = met {
                // It ends at somebody whom it does nothing to.
                return false;
            }
            if let Some(blow) = met.flatten() {
                blows.push((blow, *missile));
                if missile.pierces == 0 || blow.blocked {
                    return false;
                }
                missile.pierces -= 1;
                missile.met.rotate_right(1);
                missile.met[0] = Some(blow.to);
                missile.at = end;
                return true;
            }
            if dives_in {
                dives.push(Missile { at: end, ..*missile });
                return false;
            }
            if let Some(wall) = wall {
                let (damage, _) = self.hits_with(missile, missile.flies, 1.0);
                let (by, weapon) = (missile.by, Some(missile.weapon));
                let own = Struck { by, weapon, missile: Some(missile.item), damage, at: end };
                struck.push((wall.thing, own));
            }
            (missile.at, missile.lies) = (end, wall.is_some());
            if let Some(wall) = wall {
                let own = self.agents.extras(missile.by).and_then(|own| own.missiles);
                missile.ends = Some(now + f64::from(own.unwrap_or(self.shooting.lies)));
                missile.on = wall.thing;
                lands.push(*missile);
            }
            true
        });
        let lying = missiles.iter().filter(|missile| missile.lies).count();
        let mut gone = lying.saturating_sub(MOST_LYING);
        missiles.retain(|missile| {
            let goes = missile.lies && gone > 0;
            gone -= usize::from(goes);
            !goes
        });
        (self.missiles, self.lists.people) = (missiles, squares);
        for (blow, missile) in &mut blows {
            let mut hit = (blow.raw, blow.hurts);
            if blow.pierces {
                // What is left of it behind the shield.
                let left = 0.4 + 0.2 * self.draw(blow.to);
                hit = self.hits_with(missile, missile.flies - self.over_ground(blow.to), left);
            }
            let more = self.shield_behind(blow, missile.flies);
            blow.beyond = self.hurts_more(blow.to, blow.bone, hit, blow.weapon, more);
            blow.hold(blow.blocked);
        }
        self.blows.extend(blows.into_iter().map(|(blow, _)| blow));
        self.dives.append(&mut dives);
        self.lands.append(&mut lands);
        for (thing, own) in struck {
            self.meet_prop(thing, own);
        }
    }

    /// What something does that flies at somebody with this velocity, seen from him, and how it hurts.
    fn hits_with(&self, missile: &Missile, meets: Vec3, left: f32) -> (f32, Hurts) {
        let &Missile { by, weapon, item, damage: points, launched, .. } = missile;
        let speed = meets.length() / launched.max(1.0);
        (self.rules.laws.shot.run)(self, &Flight { by, weapon, item, points, speed, left })
    }

    /// The first person whom a missile meets on its way to a place, and what it does to him. To a friend of whoever it
    /// comes from it does nothing, unless that is the player.
    fn touches(&self, missile: &Missile, to: Vec3, squares: &Squares) -> Option<Option<Blow>> {
        let rules = &self.rules;
        let (from, by) = (missile.at, missile.by);
        let (middle, half) = ((from + to) / 2.0, from.distance(to) / 2.0);
        // What has just been shot meets the others where the one who shot has seen them.
        let is_new = self.time - missile.born <= FRESH;
        let where_is = |id: AgentId| {
            if is_new { self.seen(by, id) } else { self.agents.frame(id) }
        };
        let horse = self.agents.riding[by].horse;
        let good = |id: &AgentId| {
            *id != by
                && Some(*id) != horse
                && !missile.met.contains(&Some(*id))
                && (self.relation(by, *id) < 0 || !self.online)
                && (where_is(*id).at + Vec3::Z).distance(middle) < half + 2.0
        };
        let hits = squares.near(from).filter(good).filter_map(|id| {
            let figure = rules.body(self.agents.kinds[id])?;
            if !self.is_near_body(id, where_is(id).at, [from, to], THICK)
                || !self.meets_hull(id, [from, to])
            {
                return None;
            }
            let bones = match is_new {
                true => self.bones_seen(figure, by, id),
                false => self.bones(figure, id),
            };
            // A shield is met before the body behind it.
            if self.meets_shield(id, [from, to], &bones) {
                let arm = bones.get(ARM).map_or(middle, |own| own.translation.into());
                let way = (to - from).normalize_or_zero();
                let at = from + way * (arm - from).dot(way).clamp(0.0, from.distance(to));
                return Some((from.distance(at), id, ARM, at, true));
            }
            let size = self.size(id);
            let (bone, at, inside) = first_bone([from, to], THICK, &figure.capsules, &bones, size)?;
            // Where it goes in, and not where it is deepest.
            let at = at - (to - from).normalize_or_zero() * inside.min(from.distance(at));
            Some((from.distance(at), id, bone, at, false))
        });
        let (_, to, bone, at, shield) =
            hits.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        let relation = self.relation(by, to);
        let is_free =
            self.agents.kinds[to] == Kind::Horse && self.agents.riding[to].rider.is_none();
        if relation >= 0 && !is_free && !(relation > 0 && self.player == Some(by)) {
            return Some(None);
        }
        let (raw, hurts) = self.hits_with(missile, missile.flies - self.over_ground(to), 1.0);
        let can = |item: Item| {
            item.of(&rules.items).is_some_and(|kind| kind.has(itp::CAN_PENETRATE_SHIELD))
        };
        let pierces = shield && (can(missile.item) || can(missile.weapon));
        let blow = Blow {
            by,
            to,
            weapon: Some(missile.weapon),
            missile: Some(missile.item),
            horse: None,
            way: Way::Thrust,
            hurts,
            raw,
            // What it costs him is counted once all of them have flown.
            damage: 0.0,
            at,
            from: (-missile.flies).with_z(0.0).normalize_or(Vec3::Y),
            along: missile.flies.normalize_or(Vec3::Y),
            bone,
            beyond: 0.0,
            met: if shield { Defence::Blocking } else { Defence::None },
            blocked: shield,
            pierces,
            how: How::default(),
        };
        let goes = pierces && self.goes_through_shield(to, self.against_shield(&blow));
        Some(Some(Blow { blocked: shield && !goes, ..blow }))
    }

    /// Whether the shield in the left hand of somebody is in the way of something that flies there.
    fn meets_shield(&self, id: AgentId, flies: [Vec3; 2], bones: &[Affine3A]) -> bool {
        let Some(kind) = self.shield(id).and_then(|own| own.of(&self.rules.items)) else {
            return false;
        };
        let (Some(body), Some(arm)) = (self.trunk(bones, self.size(id)), bones.get(ARM)) else {
            return false;
        };
        if shape::apart(flies, body.0) >= body.1 + THICK {
            return false;
        }
        let shield = melee::Shield {
            width: kind.length.max(0) as f32 / 100.0,
            height: kind.missile_speed.max(0) as f32 / 100.0,
            skill: self.agents.able[id].shield.max(0),
            raised: self.agents.doing[id].defence == Defence::Blocking,
        };
        let yaw = self.agents.frame(id).yaw() + self.agents.doing[id].twist;
        melee::shield_meets(flies, body, arm, Vec2::new(-yaw.sin(), yaw.cos()), &shield)
    }

    /// The armor that a shield on the back adds against something that flies at its face.
    fn shield_behind(&self, blow: &Blow, flies: Vec3) -> f32 {
        let (gear, kinds) = (&self.agents.gear[blow.to], &self.rules.items);
        let carried = gear.items[..crate::WEAPON_SLOTS].iter().enumerate();
        let mut shields = carried.filter_map(|(place, item)| {
            let (item, kind) = (item.as_ref()?, item.as_ref()?.of(kinds)?);
            let is_held = gear.held[1].map(usize::from) == Some(place);
            (kind.what == ItemType::Shield && !is_held).then_some((item, kind))
        });
        // Of several, only the last one is there to be seen.
        let Some((item, kind)) = shields.next_back() else { return 0.0 };
        let Some((bone, at, turn)) = carried_at(kind.capabilities >> 28 & 0x7f) else { return 0.0 };
        let Some(figure) = &self.rules.figure else { return 0.0 };
        let bones = self.bones(figure, blow.to);
        let Some(bone) = bones.get(bone) else { return 0.0 };
        let (middle, way) = (bone.transform_point3(at), flies.normalize_or_zero());
        let face = bone.transform_vector3(turn * Vec3::Z).normalize_or_zero();
        let past = (middle - blow.at).reject_from(way).length();
        let is_met = way.dot(face) < -0.5 && past < kind.length as f32 / 100.0;
        if is_met { item.armor(kinds, damage::Cover::Body) as f32 + 10.0 } else { 0.0 }
    }

    /// Whether a missile that can go through shields does so with this damage to the one that somebody holds.
    pub fn goes_through_shield(&self, id: AgentId, damage: f32) -> bool {
        let shield = self.shield(id).and_then(|item| item.of(&self.rules.items));
        let armor = shield.map_or(0, |shield| shield.body_armor.max(0)) as f32;
        damage > self.shooting.penetrates + armor * self.shooting.penetrates_by_shield
    }

    /// Whether somebody has something in his hand that shoots, and what he needs for it.
    pub fn can_shoot(&self, id: AgentId) -> bool {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        kind.is_some_and(|kind| shot(kind, false).is_some()) && self.ammo_for(id).is_some()
    }

    /// Whether anything changes now with the shot of somebody, as [`Self::draw_and_shoot`] lets him go on.
    pub(crate) fn changes_shot(&self, id: AgentId, which: usize, wants: bool) -> bool {
        let shot = &self.rules.blows.shots[which];
        let doing = &self.agents.doing[id];
        let (upper, has) = (&doing.channels[1], self.ammo_for(id).is_some());
        let begins = |action: Option<u16>| upper.would_start(&self.rules.actions, action);
        match doing.attack {
            Attack::Readying => !has || !wants && upper.progress >= 1.0,
            Attack::Releasing => upper.action() != shot.release,
            Attack::Reloading => upper.action() != shot.reload,
            Attack::None if !has => false,
            Attack::None if self.held(id).is_some_and(|item| item.is_empty) => begins(shot.reload),
            Attack::None => wants && begins(shot.ready),
            _ => true,
        }
    }

    /// What somebody does with a weapon that shoots, instead of striking. It is drawn as long as he wants to, and
    /// flies when he lets go.
    pub(crate) fn draw_and_shoot(&mut self, id: AgentId, which: usize) {
        let rules = self.rules.clone();
        let shot = rules.blows.shots[which];
        let has = self.ammo_for(id).is_some();
        let is_empty = self.held(id).is_some_and(|item| item.is_empty);
        let mut now_empty = None;
        let factors = self.agents.factors[id];
        let wants = self.agents.controls[id].attack.is_some();
        let start = |action: Option<u16>, factor: f32| {
            let own = action.map_or_else(Start::default, |action| self.start(id, action));
            Start { speed: own.speed * factor, ..own }
        };
        let (readies, goes) =
            (start(shot.ready, factors.use_speed), start(shot.release, factors.use_speed));
        let loads = start(shot.reload, factors.reload);
        let doing = &mut self.agents.doing[id];
        let upper = &mut doing.channels[1];
        match doing.attack {
            Attack::Readying => {
                if !has {
                    upper.stop();
                    doing.attack = Attack::None;
                } else if !wants && upper.progress >= 1.0 {
                    let released = shot
                        .release
                        .is_some_and(|release| upper.start(&rules.actions, release, &goes));
                    doing.attack = if released { Attack::Releasing } else { Attack::None };
                    self.launch(id);
                    now_empty = Some(shot.reload.is_some());
                }
            }
            Attack::Releasing if upper.action() != shot.release => doing.attack = Attack::None,
            Attack::Reloading if upper.action() != shot.reload => {
                // It is loaded once the movement is over, and not if something else has ended it.
                now_empty = Some(upper.action().is_some());
                doing.attack = Attack::None;
            }
            Attack::Releasing | Attack::Reloading => (),
            _ if !has => doing.attack = Attack::None,
            _ if is_empty => {
                let loads =
                    shot.reload.is_some_and(|reload| upper.start(&rules.actions, reload, &loads));
                if loads {
                    doing.attack = Attack::Reloading;
                }
            }
            _ if wants => {
                let ready =
                    shot.ready.is_some_and(|ready| upper.start(&rules.actions, ready, &readies));
                if ready {
                    (doing.attack, doing.direction) = (Attack::Readying, Way::Thrust as i32);
                    doing.strikes = None;
                    doing.begun = doing.begun.wrapping_add(1);
                }
            }
            _ => doing.attack = Attack::None,
        }
        // Each weapon keeps that for itself, also while another one is in his hands.
        let gear = &mut self.agents.gear[id];
        let held = gear.held[0].and_then(|place| gear.items.get_mut(usize::from(place))?.as_mut());
        if let Some((item, now)) = held.zip(now_empty) {
            item.is_empty = now;
        }
    }
}

/// Shots that are worked out side by side, as many as a processor takes at once.
pub(crate) const LANES: usize = 8;

impl Shooting {
    /// The angles above the horizon at which shots have to begin that are so fast, to hit something so far away and so much
    /// higher, and how many seconds they fly. Nothing for one that does not get there.
    pub(crate) fn aims(&self, shots: &[Option<[f32; 3]>; LANES]) -> [Option<(f32, f32)>; LANES] {
        let of = |which: usize| shots.map(|shot| shot.map_or(0.0, |shot| shot[which]));
        let [speed, far, higher] = [0, 1, 2].map(of);
        let mut angle: [f32; LANES] =
            std::array::from_fn(|n| f32::atan2(higher[n], far[n].max(0.1)));
        let mut goes_on = shots.map(|shot| shot.is_some());
        let mut out = [None; LANES];
        for _ in 0..6 {
            if !goes_on.contains(&true) {
                break;
            }
            let (x, rise, time) = self.flights(&angle, &speed, &far, &goes_on);
            for n in 0..LANES {
                if !goes_on[n] {
                    continue;
                }
                let off = higher[n] - rise[n];
                let gets_there = x[n] >= far[n];
                if gets_there && off.abs() < 0.1 {
                    out[n] = Some((angle[n], time[n]));
                }
                angle[n] += off.atan2(far[n].max(0.1));
                goes_on[n] = gets_there && out[n].is_none() && angle[n] <= 0.8;
            }
        }
        out
    }

    /// How far away and how high shots are at these angles when they have gone so far, and after how many seconds.
    fn flights(
        &self,
        angle: &[f32; LANES],
        speed: &[f32; LANES],
        far: &[f32; LANES],
        goes_on: &[bool; LANES],
    ) -> ([f32; LANES], [f32; LANES], [f32; LANES]) {
        // Each by itself: a compiler that finds both together asks another function, whose last digit is another one.
        #[inline(never)]
        fn sine(angle: f32) -> f32 {
            angle.sin()
        }
        let begins: [[f32; 2]; LANES] =
            std::array::from_fn(|n| [angle[n].cos() * speed[n], sine(angle[n]) * speed[n]]);
        let four = |all: &dyn Fn(usize) -> f32, half: usize| {
            Vec4::from_array(std::array::from_fn(|n| all(half * 4 + n)))
        };
        let mut both: [Four; LANES / 4] = std::array::from_fn(|half| Four {
            flies: [four(&|n| begins[n][0], half), four(&|n| begins[n][1], half)],
            at: [Vec4::ZERO; 2],
            time: Vec4::ZERO,
            far: four(&|n| far[n], half),
            goes_on: four(&|n| f32::from(u8::from(goes_on[n])), half).cmpgt(Vec4::ZERO),
        });
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            both.iter_mut().for_each(|four| goes_on |= four.go_on(self.friction));
        }
        let all =
            |which: &dyn Fn(&Four) -> Vec4| std::array::from_fn(|n| which(&both[n / 4])[n % 4]);
        (all(&|own| own.at[0]), all(&|own| own.at[1]), all(&|own| own.time))
    }
}

/// Four shots side by side: how fast they fly ahead and up, where they are, for how many seconds they have flown, how far
/// they have to get, and which of them go on.
struct Four {
    flies: [Vec4; 2],
    at: [Vec4; 2],
    time: Vec4,
    far: Vec4,
    goes_on: BVec4A,
}

impl Four {
    /// Lets them fly for two steps. The answer is whether any of them has not got there yet.
    fn go_on(&mut self, friction: f32) -> bool {
        let Self { flies, at, time, .. } = self;
        let longest = time.cmplt(Vec4::splat(10.0)) & flies[0].cmpgt(Vec4::splat(0.1));
        self.goes_on &= at[0].cmplt(self.far) & longest;
        let fast = (flies[0] * flies[0] + flies[1] * flies[1]).sqrt();
        let keep = |new: Vec4, old: &mut Vec4| *old = Vec4::select(self.goes_on, new, *old);
        for ((flies, at), falls) in flies.iter_mut().zip(at).zip([0.0, -GRAVITY]) {
            let slows = Vec4::splat(falls) - *flies * fast * friction;
            keep(*flies + slows * STEP * 2.0, flies);
            keep(*at + *flies * STEP * 2.0, at);
        }
        keep(*time + STEP * 2.0, time);
        self.goes_on.any()
    }
}

/// The horizontal distance between two places.
pub(crate) fn flat(a: Vec3, b: Vec3) -> f32 {
    a.xy().distance(b.xy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_side_by_side_are_aimed_like_each_of_them_alone() {
        let shooting = Shooting::default();
        let shot = |n: usize| [40.0 + n as f32 * 5.0, 10.0 + n as f32 * 15.0, n as f32 - 3.0];
        let all: [_; LANES] = std::array::from_fn(|n| (n != 2).then(|| shot(n)));
        let together = shooting.aims(&all);
        let alone: [_; LANES] = std::array::from_fn(|n| {
            shooting.aims(&std::array::from_fn(|own| all[own].filter(|_| own == n)))[n]
        });
        assert_eq!(together, alone);
        assert!(together[2].is_none() && together[7].is_some());
        // It gets there: 115 metres away and four metres higher.
        let (angle, time) = together[7].unwrap();
        assert!((0.0..0.8).contains(&angle) && (1.0..4.0).contains(&time), "{angle} {time}");
        // Nothing flies so far.
        let far = std::array::from_fn(|_| Some([20.0, 500.0, 0.0]));
        assert_eq!(shooting.aims(&far), [None; LANES]);
    }
}
