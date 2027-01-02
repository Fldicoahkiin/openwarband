//! What comes of a blow for both: who stumbles, who falls and how, whose strike ends, and what a shield loses.

use crate::{
    AgentId, Attack, Blow, Defence, Handled, Hurts, Item, ItemKind, ItemType, Kind, Mission, Start,
    Status, Way,
    damage::{self, Hit, Impact, Reaction, Stumbles},
    fight::Effect,
    itp,
    melee::{self, Heft, Stops, Weight},
};
use glam::{Quat, Vec3};
use std::collections::BTreeMap;

/// Seconds for which somebody cannot control himself who was pushed, and whose horse has fallen under him.
const OFF_BALANCE: [f64; 2] = [0.6, 2.4];

/// Metres a second from which on a horse rolls over when it falls.
const ROLLS: f32 = 3.5;

/// The movements for that, by place, from the head to the legs, and by side: from the left, the right, the front and behind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reactions {
    rider: [[Option<u16>; 4]; 4],
    lightly: [[Option<u16>; 4]; 4],
    badly: [[Option<u16>; 4]; 4],
    /// Somebody is thrown to the ground and gets up again: his legs, and his upper body.
    down: [Option<u16>; 2],
    falls: [Option<u16>; 6],
    /// How riders fall from a horse that stands, and together with theirs, and how horses do.
    from_horse: [Option<u16>; 3],
    with_horse: [Option<u16>; 2],
    horse_falls: [Option<u16>; 2],
}

const PLACES: [&str; 4] = ["head", "chest", "abdomen", "legs"];
const SIDES: [&str; 4] = ["left", "right", "front", "back"];
const FRONT: usize = 2;
const BACK: usize = 3;

/// The places of these in [`Reactions::falls`].
const FALLS: [&str; 6] = [
    "fall_body_back",
    "fall_face_hold",
    "fall_head_front",
    "fall_abdomen_hold_front",
    "fall_right_front",
    "fall_chest_front",
];

impl Reactions {
    pub fn new(actions: &crate::Actions) -> Self {
        let all = |name: &str| {
            PLACES.map(|place| SIDES.map(|side| actions.find(&format!("{name}_{place}_{side}"))))
        };
        let find = |name: &str| actions.find(name);
        let lightly = all("strike2");
        // There is no such movement for the legs, and none for the chest from behind.
        let mut badly = all("strike3");
        badly[3] = badly[2];
        badly[1][BACK] = badly[1][BACK].or(badly[2][BACK]);
        for (badly, lightly) in badly.iter_mut().flatten().zip(lightly.iter().flatten()) {
            *badly = badly.or(*lightly);
        }
        Self {
            rider: all("strike"),
            lightly,
            badly,
            down: ["strike_fall_back_rise", "strike_fall_back_rise_upper"].map(find),
            falls: FALLS.map(find),
            from_horse: ["fall_rider_right_forward", "fall_rider_right", "fall_rider_left"]
                .map(find),
            with_horse: ["rider_fall_right", "rider_fall_roll"].map(find),
            horse_falls: ["horse_fall_right", "horse_fall_roll"].map(find),
        }
    }
}

/// The place of a bone among [`PLACES`].
fn place_of(bone: usize) -> usize {
    match bone {
        9 => 0,
        0 | 7 => 2,
        1..=6 => 3,
        _ => 1,
    }
}

/// A weapon that goes so much to the right of somebody makes him fall there: within about 73 degrees.
const FALLS_RIGHT: f32 = 0.3;
/// He stumbles to a side to which a blow goes within 60 degrees.
const ASIDE: f32 = 0.5;

impl Mission {
    /// Of several blows that somebody gets in the same step, only the hardest one counts.
    pub(crate) fn keep_hardest(&mut self) {
        if self.blows.len() < 2 {
            return;
        }
        let mut hardest: BTreeMap<AgentId, (f32, usize)> = BTreeMap::new();
        for (at, blow) in self.blows.iter().enumerate().filter(|(_, blow)| !blow.blocked) {
            let own = hardest.entry(blow.to).or_insert((blow.damage, at));
            if blow.damage > own.0 {
                *own = (blow.damage, at);
            }
        }
        let mut at = 0..;
        self.blows.retain(|blow| {
            let at = at.next();
            blow.blocked || hardest.get(&blow.to).map(|(_, own)| *own) == at
        });
    }

    /// How somebody begins a movement: as fast as he is with what he holds, if it goes by that.
    pub(crate) fn start(&self, id: AgentId, action: u16) -> Start {
        use crate::Master;
        let master = self.rules.actions.get(action).map_or(Master::default(), |own| own.master);
        let speed = match master {
            _ if master.has(Master::USE_WEAPON_SPEED) => self.weapon_speed(id),
            _ if master.has(Master::USE_DEFEND_SPEED) => self.guard_speed(id),
            _ => 1.0,
        };
        let (choice, blend) = (self.agents.origins[id].dna, self.walking.blend);
        Start { choice, blend, speed: speed.clamp(0.1, 10.0), ..Start::default() }
    }

    /// Lets one half of somebody begin a movement. False if there is none, or if he does something more important.
    pub(crate) fn begin(&mut self, id: AgentId, channel: usize, action: Option<u16>) -> bool {
        let Some(action) = action else { return false };
        let start = self.start(id, action);
        self.agents.doing[id].channels[channel].start(&self.rules.actions, action, &start)
    }

    /// Damage from which on a blow stops what somebody does with his hands.
    pub(crate) fn interrupts(&self) -> f32 {
        if self.online { self.fighting.interrupts_online } else { self.fighting.interrupts }
    }

    /// The strike of somebody ends because something has stopped it, and he can begin no other one for a while.
    pub(crate) fn stop(&mut self, id: AgentId, stops: Stops, off_balance: f32) {
        let doing = &self.agents.doing[id];
        let Some((way, grip)) = doing.strikes else { return };
        let strike = self.rules.blows.strike(grip, way);
        let (usual, other) = match stops {
            Stops::Raised => (strike.parried, strike.blocked),
            _ => (strike.blocked, strike.parried),
        };
        let seconds = melee::stuns(stops, way, self.has_spear(id), off_balance);
        self.begin(id, 1, usual.or(other));
        let until = self.time + f64::from(seconds);
        let doing = &mut self.agents.doing[id];
        (doing.attack, doing.has_hit) = (Attack::Parried, true);
        doing.recovers = doing.recovers.max(until);
    }

    /// Whoever holds a blow off does what belongs to it, and the strike of the other one ends.
    fn held_off(&mut self, blow: &Blow) {
        if blow.missile.is_none() && !blow.how.charges {
            self.stop(blow.by, blow.how.stops, blow.how.off_balance);
        }
        // Somebody whose own strike has met it goes on with that, and so does whoever only has a shield at his side.
        if blow.how.stops == Stops::Strike || self.agents.doing[blow.to].defence == Defence::None {
            return;
        }
        let parry = self.rules.blows.guard(self.agents.doing[blow.to].guard);
        let [usual, _, heavy] = parry.parries;
        self.begin(blow.to, 1, if blow.how.heavy { heavy.or(usual) } else { usual });
        let until = self.time + f64::from(melee::RECOVERS[usize::from(blow.how.heavy)]);
        let recovers = &mut self.agents.doing[blow.to].recovers;
        *recovers = recovers.max(until);
    }

    /// Whether a strike throws back whoever holds it off.
    pub(crate) fn is_heavy(&self, by: AgentId, to: AgentId, way: Way, hurts: Hurts) -> bool {
        let kinds = &self.rules.items;
        let heft = |item: Item| {
            let kind = item.of(kinds)?;
            let speed = if kind.what == ItemType::Shield { kind.length } else { item.speed(kinds) };
            Some(Heft { what: kind.what, weight: kind.weight, speed })
        };
        let doing = &self.agents.doing[by];
        let weapon = self.held(by);
        let strike = Weight {
            with: weapon.and_then(heft),
            way,
            upper_stab: weapon
                .and_then(|own| own.of(kinds))
                .is_some_and(|kind| kind.has(itp::HAS_UPPER_STAB)),
            hurts,
            left: doing.left,
            held: doing.held,
        };
        melee::is_heavy(&strike, self.shield(to).or(self.held(to)).and_then(heft))
    }

    /// Lets a blow have its effect, with the damage that is left when everybody has been asked.
    pub fn strike(&mut self, blow: &Blow, damage: f32) -> Effect {
        let to = blow.to;
        if blow.blocked {
            self.held_off(blow);
            if blow.met == Defence::Blocking {
                self.wear_shield(to, damage);
            }
            return Effect::default();
        }
        if !self.agents.is_alive(to) {
            return Effect::default();
        }
        let (rides, fast) = (self.agents.riding[to], self.agents.bodies[to].speed.y);
        let is_horse = self.agents.kinds[to] == Kind::Horse;
        let left = self.agents.lives[to].health - damage;
        if left < 1.0 && self.agents.lives[to].cannot_die {
            let life = &mut self.agents.lives[to];
            life.health = life.most;
            self.throw_down(to);
            return Effect { down: true, ..Effect::default() };
        }
        let dies = is_horse || left < 1.0 && self.dies(blow);
        if self.hurt(to, damage, !dies) {
            self.fall(blow, rides.horse.is_some(), fast);
            // Whoever sat on it lies on the ground, and gets up again.
            if let Some(rider) = rides.rider.filter(|_| is_horse) {
                self.end_hands(rider);
                self.begin(
                    rider,
                    0,
                    self.rules.blows.reactions.with_horse[usize::from(fast > ROLLS)],
                );
                self.agents.doing[rider].balance = self.time + OFF_BALANCE[1];
            }
            let own = self.agents.sides[blow.by].team == self.agents.sides[to].team;
            let dies = self.agents.lives[to].status == Status::Dead;
            let by = &mut self.agents.lives[blow.by];
            let count = match (own, dies) {
                (false, true) => &mut by.kills,
                (false, false) => &mut by.wounds,
                (true, true) => &mut by.own_kills,
                (true, false) => &mut by.own_wounds,
            };
            *count += 1;
            return Effect { falls: true, dies, down: false };
        }
        if is_horse {
            self.stop_by_pike(blow, fast);
        } else {
            self.react(blow, damage);
        }
        Effect::default()
    }

    /// Whether somebody who falls by this blow is dead, and not only wounded.
    fn dies(&mut self, blow: &Blow) -> bool {
        let surgery = self.surgery.filter(|_| self.is_ally(blow.to));
        let (who, arena) = (self.agents.lives[blow.to].falls, self.arena);
        let mut chance = self.chance(blow.to);
        let dies = damage::dies(who, arena, blow.hurts, surgery, &mut || chance.draw());
        self.keep_chance(blow.to, chance);
        dies
    }

    /// Whatever somebody was doing with his hands ends.
    pub(crate) fn end_hands(&mut self, id: AgentId) {
        let doing = &mut self.agents.doing[id];
        (doing.attack, doing.strikes) = (Attack::None, None);
        doing.end_guard();
        doing.channels[1].stop();
    }

    fn throw_down(&mut self, id: AgentId) {
        self.end_hands(id);
        let down = self.rules.blows.reactions.down;
        self.begin(id, 0, down[0]);
        self.begin(id, 1, down[1]);
    }

    /// The movement with which somebody falls.
    fn fall(&mut self, blow: &Blow, rode: bool, fast: f32) {
        let to = blow.to;
        self.end_hands(to);
        let reactions = self.rules.blows.reactions;
        let side = self.side(blow);
        let is_horse = self.agents.kinds[to] == Kind::Horse;
        let falls = match () {
            () if is_horse => reactions.horse_falls[usize::from(fast > ROLLS)],
            () if rode => reactions.from_horse[(self.draw(to) * 3.0) as usize % 3],
            () => {
                let strikes = blow.missile.is_none() && blow.horse.is_none();
                reactions.falls[match place_of(blow.bone) {
                    _ if side == BACK => 0,
                    0 if strikes && self.draw(to) < 0.3 => 2,
                    0 => 1,
                    2 => 3,
                    _ if strikes && self.to_the_right(blow) > FALLS_RIGHT => 4,
                    _ => 5,
                }]
            }
        };
        let start = |action| Start { forced: true, ..self.start(to, action) };
        if let Some((falls, start)) = falls.map(|falls| (falls, start(falls))) {
            self.agents.doing[to].channels[0].start(&self.rules.actions, falls, &start);
        }
    }

    /// What somebody does about a blow that he survives.
    fn react(&mut self, blow: &Blow, damage: f32) {
        let to = blow.to;
        let kinds = &self.rules.items;
        let kind = blow.weapon.and_then(|own| own.of(kinds));
        let impact = Impact {
            hit: blow.raw,
            damage,
            hurts: blow.hurts,
            what: kind.map(|kind| kind.what),
            weight: kind.map_or(0.0, |kind| kind.weight),
            knocks: kind.is_some_and(|kind| kind.has(itp::CAN_KNOCK_DOWN)),
            charges: blow.how.charges,
            horse: blow.horse.is_some(),
            kick: blow.how.kick,
            crushed: blow.how.crushed,
            always: blow.how.falls,
            along: blow.along,
        };
        let doing = &self.agents.doing[to];
        let legs = doing.channels[0].action();
        let who = Hit {
            strength: self.agents.able[to].strength,
            yaw: self.agents.frame(to).yaw(),
            rides: self.agents.riding[to].horse.is_some(),
            falls: legs.is_some() && self.rules.blows.reactions.down.contains(&legs),
            floats: self.time < doing.balance && self.agents.bodies[to].lifts.is_some(),
            crouches: doing.crouches,
        };
        let mut chance = self.chance(to);
        let reaction = damage::reaction(&impact, &who, self.interrupts(), &mut || chance.draw());
        self.keep_chance(to, chance);
        self.stagger(blow, &reaction, who.rides);
    }

    fn stagger(&mut self, blow: &Blow, reaction: &Reaction, rides: bool) {
        let to = blow.to;
        if reaction.lower.is_none() && reaction.upper.is_none() {
            return;
        }
        let (place, side) = (place_of(blow.bone), self.side(blow));
        let all = self.rules.blows.reactions;
        let action = |does: Option<Stumbles>, half: usize| match does? {
            Stumbles::Lightly if rides => all.rider[place][side],
            Stumbles::Lightly => all.lightly[place][side],
            Stumbles::Badly => all.badly[place][side],
            Stumbles::Falls => all.down[half],
        };
        let halves = [action(reaction.lower, 0), action(reaction.upper, 1)];
        self.end_hands(to);
        for (half, action) in halves.into_iter().enumerate() {
            self.begin(to, half, action);
        }
        if let Some(push) = reaction.push {
            self.push(to, push);
            self.agents.strides[to].pushed_by = Some(blow.by);
        }
    }

    /// Makes somebody faster by this at once. He cannot control himself for a while.
    fn push(&mut self, id: AgentId, by: Vec3) {
        let body = &mut self.agents.bodies[id];
        body.speed += Quat::from_rotation_z(-body.yaw) * by.with_z(0.0);
        if by.z > 0.0 {
            body.lifts = Some(body.lifts.unwrap_or(0.0) + by.z);
        }
        let doing = &mut self.agents.doing[id];
        (doing.balance, doing.crouches) = (self.time + OFF_BALANCE[0], false);
    }

    /// How much of a blow a shield feels.
    pub fn against_shield(&self, blow: &Blow) -> f32 {
        let has = |item: Option<Item>, flag: u64| {
            item.and_then(|own| own.of(&self.rules.items))
                .is_some_and(|kind: &ItemKind| kind.has(flag))
        };
        let strong = has(blow.weapon, itp::BONUS_AGAINST_SHIELD);
        let couched = blow.how.charges && blow.horse.is_none();
        let raised = self.agents.doing[blow.to].defence != Defence::None;
        let twice = |is: bool| if is { 2.0 } else { 1.0 };
        blow.raw * twice(strong) * twice(couched) * if raised { 0.5 } else { 1.0 }
    }

    /// Takes points from the shield that somebody holds, unless a script has made it hold. It is gone if none are left.
    pub fn wear_shield(&mut self, id: AgentId, blow: f32) {
        let Some(shield) = self.shield(id).filter(|_| !self.agents.gear[id].shield_holds) else {
            return;
        };
        let armor = shield.armor(&self.rules.items, damage::Cover::Body);
        let loses = melee::shield_loses(blow, armor, self.agents.able[id].shield.max(0));
        let gear = &mut self.agents.gear[id];
        let Some(place) = gear.held[1].map(usize::from) else { return };
        let Some(own) = gear.items[place].as_mut() else { return };
        own.hit_points = own.hit_points.saturating_sub(loses);
        let shield = *own;
        if shield.hit_points <= 0 {
            gear.items[place] = None;
            gear.held[1] = None;
            self.note(id, Handled::Broken(shield));
            self.end_hands(id);
            self.begin(id, 1, self.rules.blows.reactions.rider[1][FRONT]);
        }
    }

    /// How much of where a blow goes is to the right of whoever it hits, from -1 to 1.
    fn to_the_right(&self, blow: &Blow) -> f32 {
        self.agents.frame(blow.to).axes.x_axis.dot(blow.along)
    }

    /// How somebody stumbles, by the numbers of [`SIDES`]. Whatever comes from behind him does so in one way, and otherwise it
    /// depends on where the blow goes.
    fn side(&self, blow: &Blow) -> usize {
        if self.agents.frame(blow.to).axes.y_axis.dot(blow.from) < 0.0 {
            return BACK;
        }
        match self.to_the_right(blow) {
            right if right > ASIDE => 1,
            right if right < -ASIDE => 0,
            _ => FRONT,
        }
    }
}
