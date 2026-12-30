//! Someone who moves as an animation graph says.

use crate::{
    Figure, Ground, Leftover, PersonId, Rigid, Trunk,
    adding::Adding,
    crowd::{Crowd, Stander, Yielding},
    feet::{Feet, Walk, Wish},
    footing::{Around, Footing, smooth},
    graph::{Fact, Facts, Graph, Rule, Take},
    leftover::{Fade, PLACE, SPEED},
    movement::Curve,
    parameters::{Gait, Rules},
    playing::{Cause, Part, Playing, Told, pose, way},
    rigid::{between, spin_of, wrap},
};
use glam::{Quat, Vec3, Vec3Swizzles};
use std::sync::Arc;

/// Seconds between two steps.
pub const STEP: f32 = 1.0 / 60.0;

/// Metres per second and second at which what is left of a movement may speed bones up, on average:
/// where the graph does not say how long it takes, and where it does.
const GENTLE: f32 = 46.0;
const SUDDEN: f32 = 130.0;
/// Seconds that joining a movement takes at least and at most.
const SHORTEST: f32 = 0.15;
const LONGEST: f32 = 2.0;
/// Metres per second and second at which a figure is brought to the speed of its next movement.
const BRAKE: f32 = 18.0;
/// Metres a second from which on the height goes with the slope and not with the feet, for a figure of
/// 1.8 m, and how closely the root follows it.
const GOES: f32 = 0.7;
const FOLLOWS: f32 = 16.0;
pub(crate) const GRAVITY: f32 = 9.81;
const FASTEST_FALL: f32 = 25.0;
/// Seconds on his way for which somebody has only the first share of his speed, and in which he gets
/// the rest.
const FIRST: f32 = 2.0;
const THEN: f32 = 1.0;
/// Metres that the ground rises for each metre from which on that is climbing, how much it falls when
/// it has come to its end, and the seconds that it lasts on level ground.
const CLIMBS: f32 = 0.2;
const DESCENDS: f32 = -0.1;
const CLIMBS_ON: f32 = 1.5;
/// Metres a second below which somebody is not on his way.
const STANDS: f32 = 0.1;
/// Half the thickness, in metres, of what looks for obstacles that are only a little too high to step on.
const FEELER: f32 = 0.008;
/// How high the hips are, as a share of the length of the legs, when feet take hold of the ground and
/// when they let go of it. Someone who lies does not stand.
const UPRIGHT: [f32; 2] = [0.55, 0.45];
/// How far the hips may lean for that, as the upward part of what points up when they stand.
const LEANS: [f32; 2] = [0.75, 0.6];
/// How long a leg is, as a share of its bones, when its foot takes hold of the ground.
const OPEN: f32 = 0.4;
/// How many times as fast as it is a walk may be played.
const FASTEST: f32 = 2.2;
/// Radians a second at which the trunk bends away from a blow that pushes a metre, and the most metres
/// a second at which the whole figure gives way at once.
const FLINCH: f32 = 3.0;
const MOST_GIVE: f32 = 1.5;
/// How quickly the length of the steps follows the speed.
const STRIDES: f32 = 14.0;
/// How quickly a body that lies is lifted out of the ground.
const LIFTS: f32 = 16.0;
/// Seconds for which someone may be stopped.
const LONGEST_HOLD: f32 = 60.0;
/// Seconds that the speed of someone who is pushed takes to turn into that of the push, for each metre a
/// second that they differ, and at least.
const SWAYS: f32 = 0.13;
const LEAST_SWAY: f32 = 0.15;
/// Events that wait at the same time, and blows that are remembered.
const MOST_EVENTS: usize = 32;
const MOST_BLOWS: usize = 64;

/// A blow that counts at this moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    /// The same as long as it is the same blow.
    pub number: u64,
    /// Which of the graph's states strikes it.
    pub state: usize,
}

/// What a body or a layer of it does at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doing<'a> {
    pub state: &'a str,
    /// Seconds since that began.
    pub time: f32,
    /// Whether its movement is over.
    pub done: bool,
    /// Whether a blow counts at this moment.
    pub strikes: bool,
    /// Whether physics moves the body: it flies, rolls or lies there.
    pub loose: bool,
}

struct Waiting {
    event: String,
    told: Told,
    /// Seconds since it was sent.
    since: f32,
}

/// Where the bones of someone were at the end of a step.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shown {
    pub root: Rigid,
    /// Relative to the parents, before the feet were put on the ground.
    pub local: Vec<Rigid>,
    /// In the world, as they are drawn.
    pub world: Vec<Rigid>,
    /// The same without what was added at the end, if there was something.
    pub bare: Option<Vec<Rigid>>,
}

/// What a person asks of the physics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Loosen {
    /// Become a body. A push gives it another speed.
    Begin { push: Option<Vec3>, height: f32 },
    /// Go on as a body, but with another speed.
    Push { push: Vec3, height: f32 },
}

pub struct Person {
    pub figure: Arc<Figure>,
    graph: Arc<Graph>,
    /// On the ground, facing where the figure faces.
    pub root: Rigid,
    /// The direction to face, as an angle to the left of +Y.
    pub facing: Option<f32>,
    pub alive: bool,
    takes: Vec<f32>,
    goals: Vec<f32>,
    base: Playing,
    layers: Vec<Option<Playing>>,
    waiting: Vec<Waiting>,
    /// What is put on top of all that, and which conditions of rules that only add something hold.
    adding: Adding,
    held_rules: Vec<bool>,
    blows: Vec<u64>,
    begun: u64,
    left: Vec<Leftover>,
    /// The speed over the ground that is left from the movement before.
    slide: Fade,
    /// The same for someone who is pushed, as a way that leads back to where it began, so that he ends
    /// up as far away as the push says.
    sway: Fade,
    /// How he gets out of the way of others.
    yielding: Yielding,
    /// Steps for which nothing moves.
    held: u32,
    /// Whether the graph has changed since the last step.
    renewed: bool,
    jumped: bool,
    /// Radians a second.
    turning: f32,
    /// How fast a walk goes round, compared with its movements.
    pace: f32,
    /// Where the movements alone have the bones.
    target: Vec<Rigid>,
    local: Vec<Rigid>,
    world: Vec<Rigid>,
    /// One step ago and two steps ago.
    pub(crate) before: [Shown; 2],
    feet: Feet,
    /// The ground around, and metres a second at which the root goes up.
    around: Around,
    rises: f32,
    /// How deep a body that lies is in the ground, and how much of that is left from before.
    lies: bool,
    deep: f32,
    sunk: Fade,
    /// How far it is lifted so that it does not sink deeper, and how fast that changes.
    lift: [f32; 2],
    /// Seconds that he has been on his way, and that he still climbs.
    walks: f32,
    climbs: f32,
    /// Seconds for which a loose body has hardly moved.
    at_rest: f32,
    /// Whether physics moves the bones, and why.
    pub(crate) loose: bool,
    pub(crate) cause: Cause,
    pub(crate) ask: Option<Loosen>,
    spare: Spare,
    /// Something that is done wrong on purpose.
    #[cfg(test)]
    pub(crate) broken: Option<Broken>,
}

/// Mistakes that the tests have to find.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Broken {
    /// New movements are joined from the right place, but at rest.
    Speed,
    /// Feet go where the movement has them.
    Feet,
}

#[derive(Default)]
struct Spare {
    a: Vec<Rigid>,
    b: Vec<Rigid>,
    c: Vec<Rigid>,
}

/// What a condition may ask about.
struct Now<'a> {
    person: &'a Person,
    playing: &'a Playing,
    told: Told,
}

impl Facts for Now<'_> {
    fn take(&self, take: usize) -> f32 {
        self.person.takes[take]
    }

    fn fact(&self, fact: Fact) -> f32 {
        let truth = |truth: bool| f32::from(u8::from(truth));
        match fact {
            Fact::Time => self.playing.time,
            Fact::Done => truth(self.person.is_done(self.playing)),
            Fact::AtRest => self.person.at_rest,
            Fact::Alive => truth(self.person.alive),
            Fact::Push => self.told.push,
            Fact::Height => self.told.height,
            Fact::Lift => self.told.lift,
            Fact::Dx => self.told.dx,
            Fact::Dy => self.told.dy,
        }
    }
}

/// What has begun in a step.
#[derive(Clone, Copy, Debug, Default)]
struct Begun {
    base: bool,
    /// The layers that changed, as bits.
    layers: u32,
    over: Option<f32>,
}

impl Person {
    pub fn new(figure: Arc<Figure>, graph: Arc<Graph>, at: Vec3, yaw: f32) -> Self {
        let takes: Vec<f32> = graph.takes.iter().map(|take| take.start).collect();
        Self::placed(figure, graph, at, yaw, &takes)
    }

    fn placed(figure: Arc<Figure>, graph: Arc<Graph>, at: Vec3, yaw: f32, takes: &[f32]) -> Self {
        let takes = takes.to_vec();
        let at = if at.is_finite() { at } else { Vec3::ZERO };
        let mut person = Self {
            left: vec![Leftover::default(); figure.bones.len()],
            layers: vec![None; graph.layers.len()],
            root: Rigid::standing(at, wrap(yaw)),
            facing: None,
            alive: true,
            goals: takes.clone(),
            takes,
            base: Playing::new(graph.start, Told::default(), false, 1),
            waiting: vec![],
            adding: Adding::default(),
            held_rules: vec![],
            blows: vec![],
            begun: 1,
            slide: Fade::default(),
            sway: Fade::default(),
            yielding: Yielding::default(),
            held: 0,
            renewed: false,
            jumped: false,
            turning: 0.0,
            pace: 1.0,
            target: vec![],
            local: vec![],
            world: vec![],
            before: Default::default(),
            feet: Feet::default(),
            around: Around::default(),
            rises: 0.0,
            lies: false,
            deep: 0.0,
            sunk: Fade::default(),
            lift: [0.0; 2],
            walks: 0.0,
            climbs: 0.0,
            at_rest: 0.0,
            loose: false,
            cause: Cause::default(),
            ask: None,
            #[cfg(test)]
            broken: None,
            spare: Spare::default(),
            figure,
            graph,
        };
        person.local = person.poses();
        person.target = person.local.clone();
        person.figure.solve(person.root, &person.local, &mut person.world);
        let shown = person.shown(person.local.clone());
        person.before = [shown.clone(), shown];
        person
    }

    /// Where every bone is in the world.
    pub fn bones(&self) -> &[Rigid] {
        &self.world
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub(crate) fn follows(&self, graph: &Arc<Graph>) -> bool {
        Arc::ptr_eq(&self.graph, graph)
    }

    /// Follows another version of the graph from the next step on, for the same figure. What the person is
    /// doing goes on where it is, and the pose goes over into that of the new version without a jump.
    /// Values keep their size as far as their limits allow. If the new version does not have the state,
    /// the person begins anew.
    pub fn change_graph(&mut self, graph: Arc<Graph>) {
        let old = std::mem::replace(&mut self.graph, graph);
        let graph = self.graph.clone();
        let of = |values: &[f32]| -> Vec<f32> {
            let value = |take: &Take| match old.take(&take.name) {
                Some(n) => values[n].clamp(take.from, take.to),
                None => take.start,
            };
            graph.takes.iter().map(value).collect()
        };
        (self.takes, self.goals) = (of(&self.takes), of(&self.goals));
        let layers = std::mem::take(&mut self.layers);
        self.layers = vec![None; graph.layers.len()];
        for playing in layers.into_iter().flatten() {
            let state = graph.state(&old.states[playing.state].name);
            if let Some((state, layer)) = state.and_then(|n| Some((n, graph.states[n].layer?))) {
                self.layers[layer] = Some(Playing { state, ..playing });
            }
        }
        match graph.state(&old.states[self.base.state].name) {
            Some(state) if graph.states[state].layer.is_none() => self.base.state = state,
            _ => {
                self.begun += 1;
                self.base = Playing::new(graph.start, Told::default(), false, self.begun);
            }
        }
        self.adding.follow(&old, &graph);
        self.held_rules.clear();
        self.renewed = true;
    }

    /// Tells that something has happened. The graph decides what follows from it, in the next step.
    /// A blow that has been told before is not felt again, and the answer is false.
    pub fn send(&mut self, event: &str, told: Told) -> bool {
        let told = told.sound();
        if let Some(blow) = told.blow {
            if self.blows.contains(&blow) {
                return false;
            }
            if self.blows.len() == MOST_BLOWS {
                self.blows.remove(0);
            }
            self.blows.push(blow);
        }
        if self.waiting.len() < MOST_EVENTS {
            self.waiting.push(Waiting { event: event.to_owned(), told, since: 0.0 });
        }
        true
    }

    /// Begins anew somewhere else, as if somebody new had been put there: in the first state, at rest,
    /// with whole time before him. The values that were set stay, and so does [`Self::alive`].
    pub fn begin_anew(&mut self, at: Vec3, yaw: f32) {
        let mut anew = Self::placed(self.figure.clone(), self.graph.clone(), at, yaw, &self.goals);
        anew.alive = self.alive;
        anew.blows = std::mem::take(&mut self.blows);
        anew.begun = self.begun + 1;
        anew.base.number = anew.begun;
        anew.jumped = true;
        *self = anew;
    }

    /// Whether he has begun somewhere else since the last call, and has not gone there.
    pub fn jumped(&mut self) -> bool {
        std::mem::take(&mut self.jumped)
    }

    /// Stops everything about this person for some seconds, a whole number of steps: movements, the way
    /// over the ground, and a body in the air. After that it goes on with the pose and the speed that it
    /// had. Events wait until then. Of two stops at the same time the longer one counts.
    pub fn hold(&mut self, seconds: f32) {
        let steps = (seconds.clamp(0.0, LONGEST_HOLD) / STEP).round();
        self.held = self.held.max(steps as u32);
    }

    /// Seconds for which a loose body has hardly moved.
    pub fn rests(&self) -> f32 {
        self.at_rest
    }

    pub fn is_held(&self) -> bool {
        self.held > 0
    }

    /// Lets one step of a stop go by. False if there is none.
    pub(crate) fn wait(&mut self) -> bool {
        let held = self.held > 0;
        self.held = self.held.saturating_sub(1);
        held
    }

    /// Sets one of the graph's values. False if it has none of this name.
    pub fn set(&mut self, name: &str, value: f32) -> bool {
        let Some(take) = self.graph.take(name) else { return false };
        let of = &self.graph.takes[take];
        self.goals[take] = if value.is_finite() { value.clamp(of.from, of.to) } else { of.start };
        true
    }

    /// What one of the graph's values is at this moment.
    pub fn get(&self, name: &str) -> Option<f32> {
        self.graph.take(name).map(|take| self.takes[take])
    }

    /// The state of the uppermost layer that has one, or else that of the whole body.
    pub fn state(&self) -> &str {
        &self.graph.states[self.top().state].name
    }

    /// The state that moves the whole body.
    pub fn base_state(&self) -> &str {
        &self.graph.states[self.base.state].name
    }

    pub(crate) fn base_index(&self) -> usize {
        self.base.state
    }

    /// What the whole body does, or what one layer does if it does something.
    pub fn doing(&self, layer: Option<usize>) -> Option<Doing<'_>> {
        let playing = match layer {
            Some(layer) => self.layers.get(layer)?.as_ref()?,
            None => &self.base,
        };
        let state = &self.graph.states[playing.state];
        Some(Doing {
            state: &state.name,
            time: playing.time,
            done: self.is_done(playing),
            strikes: playing.counts(&self.graph, &self.figure, &self.takes),
            loose: self.loose && layer.is_none(),
        })
    }

    /// Seconds since [`Self::state`] began.
    pub fn time(&self) -> f32 {
        self.top().time
    }

    /// Whether a leg stands, and the place on the ground that the ball of its foot has to keep.
    pub fn standing(&self, leg: usize) -> Option<Vec3> {
        self.feet.standing(leg)
    }

    /// The movements that move the whole body: which of `Figure::movements`, how much of each, and
    /// the second that it is at.
    pub fn movements(&self) -> Vec<(usize, f32, f32)> {
        let parts = self.base.parts(&self.graph, &self.figure, &self.takes, 0.0);
        let of = |part: &Part| &self.figure.movements[part.movement];
        parts.iter().map(|part| (part.movement, part.weight, of(part).moment(part.time))).collect()
    }

    /// What is played, the uppermost layer first.
    fn playing(&self) -> impl Iterator<Item = &Playing> {
        self.layers.iter().rev().flatten().chain([&self.base])
    }

    fn top(&self) -> &Playing {
        self.playing().next().unwrap_or(&self.base)
    }

    /// Whether an event would be followed at once.
    pub fn can(&self, event: &str) -> bool {
        self.graph.rules.iter().filter(|rule| rule.on.as_deref() == Some(event)).any(|rule| {
            let holds = |playing| self.holds(rule, playing, Told::default());
            self.may(rule).is_some_and(holds)
        })
    }

    /// The blow that counts at this moment, if there is one.
    pub fn blow(&self) -> Option<Blow> {
        self.playing()
            .find(|playing| playing.counts(&self.graph, &self.figure, &self.takes))
            .map(|playing| Blow { number: playing.number, state: playing.state })
    }

    fn is_done(&self, playing: &Playing) -> bool {
        let length = playing.length(&self.graph, &self.figure, &self.takes);
        length.is_some_and(|length| playing.time >= length - 1e-4)
    }

    fn holds(&self, rule: &Rule, playing: &Playing, told: Told) -> bool {
        rule.when.as_ref().is_none_or(|when| when.holds(&Now { person: self, playing, told }))
    }

    /// The state that a rule would lead away from, if the figure is in it and it lets go.
    fn may(&self, rule: &Rule) -> Option<&Playing> {
        // Whatever comes from any state breaks into what is going on. All others wait for it.
        let Some(from) = &rule.from else { return Some(self.top()) };
        let from = self.playing().find(|playing| from.contains(&playing.state))?;
        let layer = rule.to.and_then(|to| self.graph.states[to].layer);
        let busy = match layer {
            Some(layer) => self.layers[layer].as_ref(),
            None => Some(&self.base),
        };
        let lets_go = |playing: &Playing| {
            let next = &self.graph.states[playing.state].next_from;
            next.as_ref().is_none_or(|next| playing.time >= next.at(&self.takes))
        };
        busy.into_iter().chain([from]).all(lets_go).then_some(from)
    }

    /// Follows the first rule that applies, for the whole body and for each layer. No more than one
    /// for each, so states that lead to each other in a circle take a step for every change.
    fn decide(&mut self) -> Begun {
        let mut begun = Begun::default();
        let mut used = vec![false; self.waiting.len()];
        let mut moved = vec![false; self.layers.len() + 1];
        let graph = self.graph.clone();
        self.held_rules.resize(graph.rules.len(), false);
        for (n, rule) in graph.rules.iter().enumerate() {
            let Some(to) = rule.to else {
                self.add(n, rule, &used);
                continue;
            };
            let layer = graph.states[to].layer;
            let slot = layer.map_or(0, |layer| layer + 1);
            if moved[slot] {
                continue;
            }
            let Some(playing) = self.may(rule) else { continue };
            let told = match &rule.on {
                None => {
                    // Going on in the same state is not beginning it anew.
                    let now = layer.map_or(Some(&self.base), |layer| self.layers[layer].as_ref());
                    let same = now.is_some_and(|now| now.state == to);
                    if same || !self.holds(rule, playing, Told::default()) {
                        continue;
                    }
                    Told::default()
                }
                Some(on) => {
                    let found = self.waiting.iter().zip(&used).position(|(waiting, used)| {
                        !used && waiting.event == *on && self.holds(rule, playing, waiting.told)
                    });
                    let Some(found) = found else { continue };
                    used[found] = true;
                    self.waiting[found].told
                }
            };
            moved[slot] = true;
            let over = rule.over.as_ref().map(|over| over.at(&self.takes));
            begun.over = match (begun.over, over) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let stops = rule.from.is_none() || graph.states[to].push;
            self.begin(to, told, stops && !rule.stays, &mut begun);
            if let Some(add) = rule.add {
                self.adding.begin(add, told);
            }
        }
        // An event is kept as long as the most patient rule for it says.
        let mut used = used.into_iter();
        self.waiting.retain_mut(|waiting| {
            let keep = graph.rules.iter().filter(|rule| rule.on.as_deref() == Some(&waiting.event));
            let keep = keep.map(|rule| rule.keep).fold(0.0, f32::max);
            waiting.since += STEP;
            used.next() != Some(true) && waiting.since <= keep
        });
        begun
    }

    /// Follows a rule that leads nowhere, but adds something. It takes no event away from the others. An
    /// event begins it in the step in which it is told, and a condition when it comes to hold.
    fn add(&mut self, n: usize, rule: &Rule, used: &[bool]) {
        let Some(add) = rule.add else { return };
        let playing = match &rule.from {
            None => Some(self.top()),
            Some(from) => self.playing().find(|playing| from.contains(&playing.state)),
        };
        let told: Vec<Told> = match (&rule.on, playing) {
            (_, None) => vec![],
            (Some(on), Some(playing)) => {
                let new = self.waiting.iter().zip(used).filter(|(waiting, used)| {
                    !*used && waiting.since == 0.0 && waiting.event == *on
                });
                let told = new.map(|(waiting, _)| waiting.told);
                told.filter(|told| self.holds(rule, playing, *told)).collect()
            }
            (None, Some(playing)) => {
                let holds = self.holds(rule, playing, Told::default());
                if holds && !self.held_rules[n] { vec![Told::default()] } else { vec![] }
            }
        };
        if rule.on.is_none() {
            self.held_rules[n] = playing.is_some_and(|p| self.holds(rule, p, Told::default()));
        }
        told.into_iter().for_each(|told| self.adding.begin(add, told));
    }

    fn begin(&mut self, state: usize, told: Told, stops: bool, begun: &mut Begun) {
        self.begun += 1;
        if let (Some(way), Some(take)) = (told.way(), self.graph.take("given")) {
            // The direction of a push, seen from the figure, for states that mix by it.
            let given = wrap((-way.x).atan2(way.y) - self.root.yaw());
            (self.takes[take], self.goals[take]) = (given, given);
        }
        let playing = Playing::new(state, told, self.lies_on_front(), self.begun);
        let of = &self.graph.states[state];
        if let Some(layer) = of.layer {
            self.layers[layer] = Some(playing);
            begun.layers |= 1 << layer;
            return;
        }
        if stops || of.loose.is_some() {
            for (n, layer) in self.layers.iter_mut().enumerate() {
                if layer.take().is_some() {
                    begun.layers |= 1 << n;
                }
            }
        }
        if of.loose.is_some() {
            let push = throw(&told);
            let height = told.height;
            if push.is_some() || !self.loose {
                self.cause = told.cause;
            }
            self.ask = match (self.loose, push) {
                (true, Some(push)) => Some(Loosen::Push { push, height }),
                (true, None) => None,
                (false, push) => Some(Loosen::Begin { push, height }),
            };
            self.at_rest = 0.0;
        }
        self.base = playing;
        begun.base = true;
    }

    /// Whether the body faces the ground.
    fn lies_on_front(&self) -> bool {
        let hips = self.figure.hips;
        let rest = self.figure.stands[hips].turn;
        (self.world[hips].turn * rest.conjugate() * Vec3::Y).z < 0.0
    }

    /// Where the movements alone have every bone at this moment.
    fn poses(&mut self) -> Vec<Rigid> {
        let figure = self.figure.clone();
        let mut spare = std::mem::take(&mut self.spare);
        let mut out = vec![];
        let mut parts = self.base.parts(&self.graph, &figure, &self.takes, 0.0);
        if let Some(towards) = self.graph.states[self.base.state].loose.and_then(|l| l.towards) {
            parts = vec![Part { movement: towards, weight: 1.0, time: self.base.time }];
        }
        pose(&figure, &parts, &mut out, &mut spare.a);
        for (n, playing) in self.layers.iter().enumerate() {
            let Some(playing) = playing else { continue };
            let parts = playing.parts(&self.graph, &figure, &self.takes, 0.0);
            pose(&figure, &parts, &mut spare.b, &mut spare.a);
            // The turns of both, seen from the figure, so that a layer keeps its direction whatever
            // the bones below it do.
            figure.solve(Rigid::IDENTITY, &spare.b, &mut spare.c);
            figure.solve(Rigid::IDENTITY, &out, &mut spare.a);
            let layer = &self.graph.layers[n];
            let mut mixed: Vec<(Quat, bool)> = Vec::with_capacity(figure.bones.len());
            for (n, bone) in figure.bones.iter().enumerate() {
                let share = layer.share(n, &self.takes);
                let (above, whole) =
                    bone.parent.map_or((Quat::IDENTITY, false), |parent| mixed[parent]);
                if share >= 1.0 && whole {
                    out[n] = spare.b[n];
                } else if share > 0.0 {
                    let turn = between(spare.a[n].turn, spare.c[n].turn, share);
                    out[n].turn = (above.conjugate() * turn).normalize();
                    out[n].at = out[n].at.lerp(spare.b[n].at, share);
                }
                mixed.push((above * out[n].turn, share >= 1.0));
            }
        }
        self.spare = spare;
        out
    }

    /// One step, up to where physics takes over.
    pub(crate) fn step(&mut self, id: PersonId, ground: &dyn Ground, crowd: &Crowd) {
        let rules = *crowd.rules();
        self.follow(&rules.walk);
        let was_loose = self.loose;
        let mut begun = self.decide();
        self.end_layers(&mut begun);
        self.loose = self.graph.states[self.base.state].loose.is_some();
        if self.loose {
            self.lies = false;
            self.adding.clear();
            self.feet.release();
            self.advance_time();
            self.target = self.poses();
            return;
        }
        if was_loose {
            self.stand_where_it_lies();
            begun.base = true;
        }
        if begun.base {
            self.match_steps();
        }
        let renewed = std::mem::take(&mut self.renewed) && !begun.base;
        if renewed {
            begun.layers = u32::MAX;
        }
        let joins = begun.base || begun.layers != 0;
        let start = if joins { self.poses() } else { std::mem::take(&mut self.target) };
        // Both the body and the movement have to be up, not only one of them on its way.
        let stands = self.graph.states[self.base.state].ground && !self.figure.legs.is_empty();
        let was = self.root.at;
        let footing = self.around.look(ground, was, self.figure.height);
        let on_ground = stands
            && footing.is_some()
            && self.is_upright(&self.before[0].local)
            && self.is_upright(&start)
            && (!self.feet.is_free() || self.legs_are_open());
        // When the feet take hold of the ground or let go of it, the pose goes on from where the ground
        // had brought it.
        let switches = on_ground == self.feet.is_free();
        if switches {
            let figure = self.figure.clone();
            for shown in &mut self.before {
                let world = shown.bare.as_ref().unwrap_or(&shown.world);
                figure.locals(shown.root, world, &mut shown.local);
            }
        }
        if !on_ground {
            self.feet.release();
        }
        let around = (ground, crowd, self.stander(id, rules.width));
        let speed = self.advance(&begun, switches || renewed, on_ground, around);
        // The feet want to know where the new movement, with steps as long as they are now, would have
        // had them a step ago.
        let cut = (begun.base || renewed).then(|| self.balls(&start));
        self.target = self.poses();
        begun.base |= switches || renewed;
        let joined = (joins || switches).then(|| self.join(&begun, &start));
        if begun.base {
            self.flinch(&rules);
        }
        self.local.clear();
        self.local.extend_from_slice(&self.target);
        for (bone, left) in self.local.iter_mut().zip(&mut self.left) {
            left.pass(STEP);
            left.apply(bone);
        }
        self.turn_to_face(&rules.walk);
        let settled = self.local.clone();
        if on_ground {
            self.lies = false;
        }
        let footing = footing.map(|footing| {
            let height = footing.height + footing.slope.dot((self.root.at - was).xy());
            Footing { height, ..footing }
        });
        self.keep_height(footing, speed, on_ground);
        match footing.filter(|_| on_ground) {
            Some(footing) => self.stand(ground, footing, speed, cut.as_deref(), was_loose),
            None => self.lie(ground, joined),
        }
        let graph = self.graph.clone();
        let (figure, world) = (&self.figure, &mut self.world);
        let bare = self.adding.apply(&graph, figure, &self.takes, self.root, world);
        self.remember(settled);
        self.before[0].bare = bare;
    }

    /// Takes the root up and down with the ground. Where there is none, someone falls.
    fn keep_height(&mut self, footing: Option<Footing>, speed: Vec3, on_ground: bool) {
        let Some(footing) = footing else {
            self.rises = (self.rises - GRAVITY * STEP).max(-FASTEST_FALL);
            self.root.at.z += self.rises * STEP;
            return;
        };
        let size = self.figure.height / 1.8;
        // On the way, the hips do not go up and down with every stair. Someone who stands is as high as
        // his feet.
        let goes = smooth(speed.xy().length() / (GOES * size));
        let feet = self.feet.height().filter(|_| on_ground).unwrap_or(footing.height);
        let goal = feet + (footing.height - feet) * goes;
        let climbs = footing.slope.dot(speed.xy()) * goes;
        let pull = FOLLOWS * FOLLOWS * (goal - self.root.at.z);
        self.rises += (pull + 2.0 * FOLLOWS * (climbs - self.rises)) * STEP;
        self.root.at.z += self.rises * STEP;
    }

    /// Lets a walk begin with the step that the feet are nearest to.
    fn match_steps(&mut self) {
        const TRIES: usize = 24;
        let Some(round) = self.base.round(&self.graph, &self.figure, &self.takes) else { return };
        if self.figure.legs.is_empty() || !self.graph.states[self.base.state].ground {
            return;
        }
        let [now, before] = &self.before;
        let speed = (now.root.at - before.root.at) / STEP;
        let share = (speed.length() / round.speed()).min(FASTEST);
        let pace = share.sqrt().max(0.5);
        let ball = |shown: &Shown, leg: &crate::Leg| shown.world[leg.ball].at;
        let legs = self.figure.legs.iter();
        let feet: Vec<[Vec3; 2]> = legs
            .map(|leg| {
                let at = now.root.inverse().point(ball(now, leg));
                let moves = (ball(now, leg) - ball(before, leg)) / STEP - speed;
                [at, now.root.turn.conjugate() * moves]
            })
            .collect();
        self.base.stride = share / pace;
        let mut tries: Vec<Vec<Rigid>> = Vec::with_capacity(TRIES);
        for n in 0..TRIES {
            self.base.rounds = n as f32 / TRIES as f32;
            let local = self.poses();
            tries.push(self.balls(&local));
        }
        let apart = round.length / pace / TRIES as f32;
        let off = |n: usize| -> f32 {
            let next = &tries[(n + 1) % TRIES];
            let legs = tries[n].iter().zip(next).zip(&feet);
            legs.map(|((ball, next), [at, moves])| {
                let own = (next.at - ball.at) / apart;
                ball.at.distance_squared(*at) + 0.01 * own.distance_squared(*moves)
            })
            .sum()
        };
        let best = (0..TRIES).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(0);
        self.base.rounds = best as f32 / TRIES as f32;
    }

    /// Whether the hips are high enough and straight enough in a pose for the feet to carry them.
    fn is_upright(&self, local: &[Rigid]) -> bool {
        let figure = &self.figure;
        let line = std::iter::successors(Some(figure.hips), |bone| figure.bones[*bone].parent);
        let hips = line.fold(Rigid::IDENTITY, |place, bone| local[bone] * place);
        let up = hips.turn * (figure.stands[figure.hips].turn.conjugate() * Vec3::Z);
        let holds = usize::from(!self.feet.is_free());
        hips.at.z > figure.leg_length * UPRIGHT[holds] && up.z > LEANS[holds]
    }

    /// Whether no foot is drawn up to its hip. The direction of such a leg means nothing, and it would
    /// turn over if the foot were taken to a place on the ground.
    fn legs_are_open(&self) -> bool {
        let world = &self.before[0].world;
        self.figure.legs.iter().all(|leg| {
            let [hip, knee, foot] = [leg.thigh, leg.shin, leg.foot].map(|bone| world[bone].at);
            hip.distance(foot) >= OPEN * (hip.distance(knee) + knee.distance(foot))
        })
    }

    fn shown(&self, local: Vec<Rigid>) -> Shown {
        Shown { root: self.root, local, world: self.world.clone(), bare: None }
    }

    fn remember(&mut self, local: Vec<Rigid>) {
        self.before.swap(0, 1);
        self.before[0] = self.shown(local);
    }

    /// Lets the values go where the game wants them.
    fn follow(&mut self, walk: &Gait) {
        let share = self.share_of_speed(walk);
        for (n, take) in self.graph.takes.iter().enumerate() {
            let goes = Some(n) == self.graph.speed;
            let goal = if goes { self.goals[n] * share } else { self.goals[n] };
            let change = goal - self.takes[n];
            let own = if goal.abs() > self.takes[n].abs() { walk.gains } else { walk.loses };
            let most = take.change.or(goes.then_some(own)).map_or(f32::MAX, |most| most * STEP);
            self.takes[n] += change.clamp(-most, most);
        }
    }

    /// How much of the speed that he is told somebody goes with: less at first, and less uphill.
    fn share_of_speed(&mut self, walk: &Gait) -> f32 {
        let goes = (self.before[0].root.at - self.before[1].root.at).xy() / STEP;
        let Some(way) = goes.try_normalize().filter(|_| goes.length() > STANDS) else {
            (self.walks, self.climbs) = (0.0, 0.0);
            return walk.first;
        };
        self.walks += STEP;
        let rises = self.around.slope().dot(way);
        self.climbs = match rises {
            _ if rises > CLIMBS => CLIMBS_ON,
            _ if rises < DESCENDS => 0.0,
            _ => (self.climbs - STEP).max(0.0),
        };
        let first = walk.first + (1.0 - walk.first) * ((self.walks - FIRST) / THEN).clamp(0.0, 1.0);
        if self.climbs <= 0.0 || walk.climbs >= 1.0 {
            return first;
        }
        // He has that speed along the slope, and what he goes with counts over the ground.
        first.min(walk.climbs / (1.0 + rises.max(0.0).powi(2)).sqrt())
    }

    /// Takes away the states of layers that have come to their end.
    fn end_layers(&mut self, begun: &mut Begun) {
        for n in 0..self.layers.len() {
            let done = self.layers[n].as_ref().is_some_and(|playing| self.is_done(playing));
            if done && begun.layers & (1 << n) == 0 {
                self.layers[n] = None;
                begun.layers |= 1 << n;
                let over = self.graph.layers[n].over.as_ref().map(|over| over.at(&self.takes));
                begun.over = begun.over.or(over);
            }
        }
    }

    fn advance_time(&mut self) {
        for playing in self.layers.iter_mut().flatten().chain([&mut self.base]) {
            playing.time += STEP * self.graph.states[playing.state].rate.at(&self.takes);
        }
    }

    /// Curve on by a step, and says how fast the root goes over the ground.
    fn advance(
        &mut self,
        begun: &Begun,
        changes: bool,
        on_ground: bool,
        (ground, crowd, own): (&dyn Ground, &Crowd, Stander),
    ) -> Vec3 {
        let (figure, graph) = (self.figure.clone(), self.graph.clone());
        let round = self.base.round(&graph, &figure, &self.takes);
        let state = &graph.states[self.base.state];
        let facing = self.root.turn;
        // The speed that a walk should have, once the figure is on its feet.
        let feet = state.ground && !figure.legs.is_empty();
        let wanted = round.map(|round| {
            if feet && !on_ground {
                return Vec3::ZERO;
            }
            let speed = match graph.speed.filter(|_| state.in_step) {
                Some(take) => self.takes[take],
                None => round.speed(),
            };
            facing * round.way.normalize_or_zero() * speed
        });
        let from = self.base.parts(&graph, &figure, &self.takes, 0.0);
        let pushed = self.base.told.way().filter(|_| state.push);
        let begun = begun.base || changes && pushed.is_none();
        if begun {
            let old = (self.before[0].root.at - self.before[1].root.at) / STEP;
            let new = wanted.unwrap_or_else(|| {
                let to = self.base.parts(&graph, &figure, &self.takes, STEP);
                facing * self.carried(&from, &to).at / STEP
            });
            let off = Vec3::new(old.x - new.x, old.y - new.y, 0.0);
            (self.slide, self.sway) = match pushed {
                Some(way) => {
                    // Whoever is struck gives way at once.
                    let off = off + way * self.base.told.push.clamp(0.0, MOST_GIVE);
                    let of = |p: &Part| figure.movements[p.movement].pushes() * p.weight;
                    let whole = from.iter().map(of).sum();
                    let over = (off.length() * SWAYS).max(LEAST_SWAY).min(whole);
                    (Fade::default(), Fade::new(Vec3::ZERO, off, over))
                }
                None => {
                    let over = off.length() * 1.9 / BRAKE;
                    (Fade::new(off, Vec3::ZERO, over), Fade::default())
                }
            };
        }
        let sways = self.sway.value();
        self.sway.pass(STEP);
        let sways = (self.sway.value() - sways) / STEP;
        self.slide.pass(STEP);
        let slide = self.slide.value() + sways;
        let before = self.root.at;
        self.advance_time();
        if let (Some(round), Some(wanted)) = (round, wanted) {
            let speed = crowd.make_room(&own, wanted + slide, &mut self.yielding);
            let speed = self.keep_clear(speed, ground, &crowd.rules().walk);
            let ahead = facing * round.way.normalize_or_zero();
            // Someone who still goes much faster than this walk is meant for does not take faster steps
            // than legs can.
            let share = (speed.dot(ahead) / round.speed()).clamp(0.0, FASTEST);
            // A slow walk takes shorter steps as well as slower ones, if there are feet to place.
            self.pace = if feet { share.sqrt().max(0.5) } else { share };
            let stride = if self.pace > 0.0 { share / self.pace } else { 1.0 };
            let of = &mut self.base;
            if begun || !feet {
                (of.stride, of.striding) = (stride, 0.0);
            } else {
                of.striding +=
                    (STRIDES * STRIDES * (stride - of.stride) - 2.0 * STRIDES * of.striding) * STEP;
                of.stride += of.striding * STEP;
            }
            self.base.rounds += self.pace * STEP / round.length;
            self.root.at += speed * STEP;
        } else {
            self.pace = 1.0;
            let to = self.base.parts(&graph, &figure, &self.takes, 0.0);
            self.root = self.root * self.carried(&from, &to);
            let speed = (self.root.at - before) / STEP + slide;
            let speed = crowd.make_room(&own, speed, &mut self.yielding);
            self.root.at = before + self.keep_clear(speed, ground, &crowd.rules().walk) * STEP;
        }
        (self.root.at - before) / STEP
    }

    /// The speed with which a figure does not run into a wall: it goes on along it.
    fn keep_clear(&self, mut speed: Vec3, ground: &dyn Ground, walk: &Gait) -> Vec3 {
        let size = self.figure.height / 1.8;
        // The hips go up a slope or a step earlier than his middle is over it.
        let floor = ground.under(self.root.at, walk.step * size, walk.step * size);
        let floor = floor.map_or(self.root.at.z, |floor| floor.height.min(self.root.at.z));
        let at = |metres: f32| self.root.at.with_z(floor + metres * size);
        let low = walk.step + walk.side;
        // What is lower than a step stands in nobody's way.
        let high = at((walk.head - walk.side).max(low));
        let trunk = Trunk { low: at(low), high, radius: walk.side * size };
        let feeler = at(walk.step + FEELER);
        let feeler = Trunk { low: feeler, high: feeler, radius: FEELER * size };
        let feels = self.around.highest() > floor + walk.step * size;
        let slope = self.around.slope();
        // On its way up with the ground, a trunk does not meet a slope that is too steep. That rises
        // by more than a step where the steepest one rises by just a step.
        let level = speed.with_z(0.0).normalize_or_zero();
        let flat = walk.step * size * (1.0 - walk.steepest * walk.steepest).sqrt() / walk.steepest;
        if feels && level != Vec3::ZERO {
            let ahead = at(0.0) + level * flat;
            let next = ground.under(ahead, 2.0 * walk.step * size, 0.0);
            if next.is_some_and(|next| next.height - floor > walk.step * size + 1e-3) {
                speed -= level * speed.dot(level);
            }
        }
        for round in 0..=3 {
            // It goes up and down with the ground.
            let goes = speed + Vec3::Z * slope.dot(speed.xy());
            // A wall that he walks into stops him earlier than one that is beside him.
            let look = |(trunk, goes): (Trunk, Vec3)| {
                let fast = goes.length();
                let way = goes.try_normalize().filter(|_| fast > 0.01)?;
                let brakes = if walk.brakes { fast * fast / (2.0 * BRAKE) } else { 0.0 };
                let more = (walk.ahead * size - trunk.radius).max(0.0);
                let obstacle = ground.ahead(trunk, way, brakes + fast * STEP + more)?;
                let normal = Vec3::new(obstacle.normal.x, obstacle.normal.y, 0.0);
                let away = match obstacle.normal.z < 0.0 {
                    // Something above that is too low, and that he only touches from below.
                    true => normal.normalize_or(-Vec3::new(way.x, way.y, 0.0).normalize_or_zero()),
                    // A slope that can be walked is none.
                    false => normal.try_normalize().filter(|_| normal.length() > walk.steepest)?,
                };
                let left = obstacle.far * -way.dot(away) - more;
                let most = match walk.brakes {
                    true => (2.0 * BRAKE * (left - fast * STEP).max(0.0)).sqrt(),
                    false => left.max(0.0) / STEP,
                };
                let into = -speed.dot(away);
                (into > most + 1e-4).then_some(away * (into - most))
            };
            let looks = [Some((trunk, goes)), feels.then_some((feeler, goes))];
            let found = looks.into_iter().flatten().filter_map(look);
            let Some(back) = found.max_by(|a, b| a.length().total_cmp(&b.length())) else { break };
            // Between walls that give him no way on, he stands.
            speed = if round < 3 { speed + back } else { Vec3::ZERO };
        }
        speed
    }

    /// The way of a movement, or that of the push that began it: as far, in its direction.
    fn carried(&self, from: &[Part], to: &[Part]) -> Rigid {
        let own = way(&self.figure, from, to);
        let state = &self.graph.states[self.base.state];
        let Some(push) = self.base.told.way().filter(|_| state.push) else { return own };
        let pushed = |parts: &[Part]| -> f32 {
            let of = |p: &Part| &self.figure.movements[p.movement];
            parts.iter().map(|p| of(p).pushed(&self.figure, p.time) * p.weight).sum()
        };
        let share = pushed(to) - pushed(from);
        let push = self.root.turn.conjugate() * push * self.base.told.push;
        Rigid::new(own.turn, push * share)
    }

    fn turn_to_face(&mut self, walk: &Gait) {
        let off = self.facing.map_or(0.0, |facing| wrap(facing - self.root.yaw()));
        let turns = self.graph.turns.as_ref().map_or(walk.turns, |turns| turns.at(&self.takes));
        let most = turns.min(off.abs() / STEP);
        if walk.turn_gains <= 0.0 {
            self.turning = most.copysign(off);
        } else {
            // As fast as it can still be stopped in time.
            let most = (2.0 * walk.turn_gains * 0.8 * off.abs()).sqrt().min(most);
            let change = most.copysign(off) - self.turning;
            self.turning += change.clamp(-walk.turn_gains * STEP, walk.turn_gains * STEP);
        }
        self.root.turn = (Quat::from_rotation_z(self.turning * STEP) * self.root.turn).normalize();
    }

    /// Puts the root where the movement that begins has its hips over where the body lies.
    fn stand_where_it_lies(&mut self) {
        let figure = self.figure.clone();
        let start = self.poses();
        let mut world = vec![];
        figure.solve(Rigid::IDENTITY, &start, &mut world);
        // From the hips to the head, over the ground.
        let angle = |bones: &[Rigid]| {
            let v = bones[figure.top].at - bones[figure.hips].at;
            (-v.x).atan2(v.y)
        };
        let turn = Quat::from_rotation_z(wrap(angle(&self.world) - angle(&world)));
        let hips = self.world[figure.hips].at - turn * world[figure.hips].at;
        self.root = Rigid::new(turn, Vec3::new(hips.x, hips.y, self.root.at.z));
        for shown in &mut self.before {
            shown.root = self.root;
            // What only carries the hips starts where the movement has it.
            let mut place: Vec<Rigid> = Vec::with_capacity(start.len());
            for (n, bone) in figure.bones.iter().enumerate() {
                let above = bone.parent.map_or(self.root, |parent| place[parent]);
                let own = if figure.carries[n] { above * start[n] } else { shown.world[n] };
                shown.local[n] = above.inverse() * own;
                place.push(own);
            }
        }
        self.left.fill(Leftover::default());
        self.turning = 0.0;
    }

    /// Keeps the difference between where the bones are and where the new movement has them, in place
    /// and in speed, for every bone that has another movement now. `start` is the pose of the new
    /// movement one step ago. Returns the seconds in which the difference goes away.
    fn join(&mut self, begun: &Begun, start: &[Rigid]) -> f32 {
        let figure = self.figure.clone();
        let layers = &self.graph.layers;
        let touched: Vec<bool> = (0..figure.bones.len())
            .map(|bone| {
                let share = |layer: usize| layers[layer].share(bone, &self.takes);
                let covered = |layer: usize| self.layers[layer].is_some() && share(layer) >= 1.0;
                let changed = |layer: usize| begun.layers & (1 << layer) != 0 && share(layer) > 0.0;
                begun.base && !(0..layers.len()).any(covered) || (0..layers.len()).any(changed)
            })
            .collect();
        // Where the new movement would have been one step earlier, at the speed it starts with.
        let earlier: Vec<Rigid> =
            start.iter().zip(&self.target).map(|(now, next)| back(*now, *next)).collect();
        let over = self.over(begun.over, start, &earlier, &touched);
        for n in (0..figure.bones.len()).filter(|n| touched[*n]) {
            let was = [self.before[0].local[n], self.before[1].local[n]];
            #[cfg(test)]
            let was = if self.broken == Some(Broken::Speed) { [was[0]; 2] } else { was };
            self.left[n] = Leftover::between(was, [start[n], earlier[n]], STEP, over);
        }
        over
    }

    /// Lets the trunk bend away from a push at once, before the movement that answers it gets going.
    fn flinch(&mut self, rules: &Rules) {
        let state = &self.graph.states[self.base.state];
        let now = rules.bends && state.push && self.base.time < 1.5 * STEP;
        let Some(way) = self.base.told.way().filter(|_| now) else {
            return;
        };
        let figure = &self.figure;
        let strong = self.base.told.push.clamp(0.3, 1.5);
        let axis = Vec3::Z.cross(way) * (FLINCH * strong / figure.spine.len().max(1) as f32);
        for &bone in &figure.spine {
            let above = figure.bones[bone].parent.map_or(self.root, |parent| self.world[parent]);
            self.left[bone].push(above.turn.conjugate() * axis, 0.25);
        }
    }

    /// Seconds in which the difference to a new movement goes away: as long as the graph says, but
    /// not so short that the body would jump.
    fn over(&self, over: Option<f32>, start: &[Rigid], earlier: &[Rigid], touched: &[bool]) -> f32 {
        let solve = |local: &[Rigid]| {
            let mut world = vec![];
            self.figure.solve(Rigid::IDENTITY, local, &mut world);
            world
        };
        let (new, new_before) = (solve(start), solve(earlier));
        let (old, old_before) = (solve(&self.before[0].local), solve(&self.before[1].local));
        // Every joint turns back by itself and takes along what hangs on it. That way round is longer
        // than the straight one, but not all of them go in the same direction.
        let (hips, bones) = (self.figure.hips, &self.figure.bones);
        let turns: Vec<f32> = (0..bones.len())
            .map(|n| {
                let off = self.before[0].local[n].turn * start[n].turn.conjugate();
                if touched[n] && !self.figure.carries[n] { spin_of(off).length() } else { 0.0 }
            })
            .collect();
        let round = |n: usize| {
            let above = std::iter::successors(bones[n].parent, |bone| bones[*bone].parent);
            let ways = above.map(|above| turns[above] * new[n].at.distance(new[above].at));
            ways.sum::<f32>() * 0.6
        };
        let (mut apart, mut faster, mut count) = (0.0, 0.0, 0.0);
        for &n in self.figure.main.iter().filter(|n| touched[**n]) {
            apart += old[n].at.distance(new[n].at).max(round(n));
            let speed = (old[n].at - old_before[n].at) - (new[n].at - new_before[n].at);
            faster += speed.length() / STEP;
            count += 1.0;
        }
        if count == 0.0 {
            return over.unwrap_or(SHORTEST);
        }
        let (apart, faster) = (apart / count * PLACE, faster / count * SPEED);
        // The time for which `apart / t² + faster / t` is the most that is allowed.
        let needed =
            |most: f32| (faster + (faster * faster + 4.0 * most * apart).sqrt()) / (2.0 * most);
        let over = match over {
            Some(over) => over.max(needed(SUDDEN)),
            None => needed(GENTLE).max(SHORTEST),
        };
        // Nobody who lies is up at once, and the ground is in the way as well.
        let up = |bones: &[Rigid]| {
            bones[hips].turn * (self.figure.stands[hips].turn.conjugate() * Vec3::Z)
        };
        let tilts = if touched[hips] { up(&old).angle_between(up(&new)) } else { 0.0 };
        (over * (1.0 + 1.6 * (tilts - 0.5).max(0.0))).min(LONGEST)
    }

    /// How much longer the steps of the walk are than those of its movements, along its way.
    fn stretch(&self, ball: Vec3) -> Vec3 {
        let round = self.base.round(&self.graph, &self.figure, &self.takes);
        let ahead = round.map_or(Vec3::ZERO, |round| round.way.normalize_or_zero());
        ball + ahead * (ball.dot(ahead) * (self.base.stride - 1.0))
    }

    /// The feet in a pose, seen from the root.
    fn balls(&self, local: &[Rigid]) -> Vec<Rigid> {
        let mut world = vec![];
        self.figure.solve(Rigid::IDENTITY, local, &mut world);
        let legs = self.figure.legs.iter();
        legs.map(|l| Rigid::new(world[l.foot].turn, self.stretch(world[l.ball].at))).collect()
    }

    /// Keeps a body that does not stand from sinking into the ground on its way to another pose. As
    /// deep as the movement itself has it, it may be.
    fn lie(&mut self, ground: &dyn Ground, changes: Option<f32>) {
        let figure = self.figure.clone();
        let height = figure.height;
        figure.solve(self.root, &self.local, &mut self.world);
        let mut own = vec![];
        figure.solve(Rigid::IDENTITY, &self.target, &mut own);
        let physique = figure.physique();
        let floor = |at: Vec3| ground.under(at, height * 0.5, height).map(|floor| floor.height);
        if !std::mem::replace(&mut self.lies, true) {
            self.deep = physique.depth(&self.before[0].world, floor);
            self.lift = [0.0; 2];
        }
        let (deep, own) = (physique.depth(&self.world, floor), physique.depth(&own, |_| Some(0.0)));
        // What was deep enough a moment ago does not become too deep at once.
        if let Some(over) = changes {
            self.sunk = Fade::new(Vec3::Z * (self.deep - own), Vec3::ZERO, over);
        }
        self.sunk.pass(STEP);
        let sinks = (deep - own - self.sunk.value().z).max(0.0);
        let [up, speed] = &mut self.lift;
        *speed += (LIFTS * LIFTS * (sinks - *up) - 2.0 * LIFTS * *speed) * STEP;
        *up = (*up + *speed * STEP).max(0.0);
        let up = *up;
        self.deep = deep - up;
        if up > 0.0 {
            let above = figure.bones[figure.hips].parent;
            let above = above.map_or(self.root, |parent| self.world[parent]);
            self.local[figure.hips].at += above.turn.conjugate() * (Vec3::Z * up);
            figure.solve(self.root, &self.local, &mut self.world);
        }
    }

    /// Puts the feet on the ground.
    fn stand(
        &mut self,
        ground: &dyn Ground,
        footing: Footing,
        speed: Vec3,
        cut: Option<&[Rigid]>,
        was_loose: bool,
    ) {
        let figure = self.figure.clone();
        let goals = self.balls(&self.target);
        let wishes = self.wishes();
        let walk = Walk {
            figure: &figure,
            ground,
            footing,
            root: self.root,
            speed,
            goals: &goals,
            cut,
            wishes: &wishes,
            step: STEP,
        };
        if self.feet.is_free() || was_loose {
            let ball = |n: usize, leg: &crate::Leg| self.before[n].world[leg.ball].at;
            let balls: Vec<Vec3> = figure.legs.iter().map(|leg| ball(0, leg)).collect();
            let speeds = figure.legs.iter().map(|leg| (ball(0, leg) - ball(1, leg)) / STEP);
            self.feet.hold(&walk, &balls, &speeds.collect::<Vec<_>>());
        }
        self.feet.plan(&walk);
        figure.solve(self.root, &self.local, &mut self.world);
        #[cfg(test)]
        if self.broken == Some(Broken::Feet) {
            return;
        }
        self.feet.bend(&walk, &mut self.local, &mut self.world);
    }

    /// What the movements want of each foot.
    fn wishes(&self) -> Vec<Wish> {
        let (figure, graph) = (&self.figure, &self.graph);
        let parts = self.base.parts(graph, figure, &self.takes, 0.0);
        let rate = graph.states[self.base.state].rate.at(&self.takes);
        // Seconds of the movement in one of the game, a little of it even when it stands still.
        let pace = (self.pace * rate).max(0.05);
        let of = |leg: usize| {
            let (mut down, mut stays, mut lands) = (0.0, 0.0, 0.0);
            let (mut ball, mut weight) = (Vec3::ZERO, 0.0);
            let mut goes = Curve::ZERO;
            for part in &parts {
                let movement = &figure.movements[part.movement];
                if let Some(stand) = movement.stand(leg, part.time) {
                    down += part.weight;
                    stays += part.weight * (movement.until(&stand, part.time) / pace).min(1e3);
                } else if let Some((left, stand)) = movement.landing(leg, part.time) {
                    lands += part.weight * left / pace;
                    ball += part.weight * self.stretch(stand.ball);
                    weight += part.weight;
                    let gone = if stand.air > 0.0 { 1.0 - left / stand.air } else { 0.0 };
                    let own = stand.comes.after(gone);
                    goes.0.iter_mut().zip(own.0).for_each(|(goes, own)| *goes += part.weight * own);
                }
            }
            if down >= 0.5 {
                Wish { down: true, next: stays, landing: None, goes: Curve::default() }
            } else if weight > 0.0 {
                goes.0.iter_mut().for_each(|goes| *goes /= weight);
                Wish { down: false, next: lands / weight, landing: Some(ball / weight), goes }
            } else {
                Wish { down: false, next: 0.3, landing: None, goes: Curve::default() }
            }
        };
        (0..figure.legs.len()).map(of).collect()
    }

    /// Takes the bones as physics has moved them, over a floor at some height. `still` says whether
    /// they hardly move.
    pub(crate) fn moved(&mut self, world: &[Rigid], still: bool, floor: Option<f32>) {
        self.world.clear();
        self.world.extend_from_slice(world);
        self.at_rest = if still { self.at_rest + STEP } else { 0.0 };
        let hips = self.world[self.figure.hips].at;
        self.root.at = Vec3::new(hips.x, hips.y, floor.unwrap_or(self.root.at.z));
        self.rises = 0.0;
        self.figure.locals(self.root, &self.world, &mut self.local);
        self.remember(self.local.clone());
    }

    /// The same for a body that sleeps: nothing about it has moved.
    pub(crate) fn sleeps(&mut self) {
        self.at_rest += STEP;
        let [now, before] = &mut self.before;
        before.clone_from(now);
    }

    /// The pose that the muscles of a loose body pull towards.
    pub(crate) fn wanted(&self) -> &[Rigid] {
        &self.target
    }
}

/// Where a bone was a step before `now`, if it goes on from there to `next` at an even pace.
fn back(now: Rigid, next: Rigid) -> Rigid {
    let turn = now.turn * next.turn.conjugate() * now.turn;
    Rigid::new(turn.normalize(), now.at * 2.0 - next.at)
}

/// The speed that throws someone as far as a push says, on level ground, and as high as its lift says.
fn throw(told: &Told) -> Option<Vec3> {
    /// How much of the speed along the ground goes upwards as well, if no lift says it.
    const RISE: f32 = 0.5;
    /// The least lift for each metre of a push, so that nobody has to be faster than an arrow.
    const FLAT: f32 = 0.03;
    let way = told.way().filter(|_| told.lift <= 0.0 || told.push > 0.0);
    let Some(way) = way else {
        return (told.lift > 0.0).then(|| Vec3::Z * (2.0 * GRAVITY * told.lift).sqrt());
    };
    let push = told.push.max(0.0);
    if told.lift <= 0.0 {
        // A body with the speed `v` ahead is in the air for `2 v rise / g`.
        let speed = (push * GRAVITY / (2.0 * RISE)).sqrt();
        return Some(way * speed + Vec3::Z * speed * RISE);
    }
    let up = (2.0 * GRAVITY * told.lift.max(push * FLAT)).sqrt();
    Some(way * (push * GRAVITY / (2.0 * up)) + Vec3::Z * up)
}
