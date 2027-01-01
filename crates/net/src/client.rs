//! The game of a guest. It runs the mission itself, so that everybody moves and strikes at once, and corrects it by
//! what the server says.
//!
//! His own person does at once what he wants. The server does it a moment later, and says where he was after that
//! step. If he was somewhere else here, he is moved by the difference. All others are shown as they were a tenth of
//! a second ago, between two moments that the server has told.

use crate::{
    edition::Edition,
    key::{Identity, Key},
    link::{Channel, Happening, Limits, Link, PeerId, Silence},
    message::{
        About, Asks, Head, House, MOST_STEPS, OF_SERVER, Object, Standing, Steers, Tells, Whole,
        counted, counted_tally, known, known_gear, points,
    },
    row::{Keys, Row, between},
    server::clean,
    wire::{Reader, Wire, written},
};
use glam::{Vec2, Vec3};
use openwarband_mission::{AgentId, Body, Ground, Item, Mission, STEP, Start, Status, TEAMS};
use openwarband_script::{Machine, Newcomer, Struck, Tally};
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeMap, VecDeque},
    net::SocketAddr,
    time::{Duration, Instant},
};

/// How far a guest is.
#[derive(Clone, Debug, PartialEq)]
pub enum Going {
    /// He goes to the server, or back to it.
    Connects,
    /// He is there, and waits for a mission or loads it.
    Waits,
    Plays,
    /// It is over, and this is why.
    Over(Words),
}

/// Something that somebody has said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub from: i64,
    pub text: String,
    pub is_for_team: bool,
}

/// Who somebody says he is, and what he plays.
#[derive(Clone, Debug)]
pub struct Visitor {
    pub about: About,
    pub password: String,
    pub edition: Edition,
    /// The key that this server had the last time. If it has another one now, it is not the same server, and does
    /// not get the password.
    pub trusts: Option<Identity>,
}

pub struct Client {
    link: Link,
    address: SocketAddr,
    visitor: Visitor,
    peer: Option<PeerId>,
    pub going: Going,
    /// Whether he has been in, so that he goes back if the connection is lost, until when, and when he tries again.
    was_in: bool,
    until: Option<Instant>,
    again: Option<Instant>,
    /// The missions that this machine had begun when it was told of the present one.
    begun: Option<u64>,
    /// Messages for a mission that is not loaded yet.
    waiting: Queue,
    show: Show,
    /// What the server has said about players and teams. Scripts here count, too, but the server is right.
    standings: BTreeMap<i64, Standing>,
    tallies: [Tally; TEAMS],
    is_busy: bool,
    said: Vec<Line>,
    /// How many lines of players the module has been asked about in this step.
    asked: usize,
    silence: Silence,
    /// The server has sent something that cannot be. He leaves at the end of the step, and this is why.
    refuses: Option<Words>,
}

/// What is known of the present mission.
#[derive(Debug, Default)]
struct Show {
    count: u32,
    /// By the numbers of the agents.
    tracks: Vec<Option<Track>>,
    /// What happens when the picture is so far.
    coming: Queue,
    /// The clock of the server for what comes now.
    tick: u32,
    clock: Clock,
    /// The last packet that has come, and which of those before it.
    newest: u32,
    before: u64,
    /// His own steps that the server has not done yet, and where he was after each.
    steps: VecDeque<(u32, Keys)>,
    was: VecDeque<(u32, AgentId, Body)>,
    number: u32,
    done: u32,
}

/// Messages that wait, each with the clock of the server, and what they take in memory.
#[derive(Debug, Default)]
struct Queue {
    all: VecDeque<(u32, Tells)>,
    bytes: usize,
}

fn too_much() -> Words {
    say!("the server has sent too much", "服务器发来的东西太多")
}

impl Queue {
    fn push(&mut self, tick: u32, tells: Tells) -> Result<(), Words> {
        self.bytes += tells.bytes();
        if self.bytes > MOST_QUEUED {
            return Err(too_much());
        }
        self.all.push_back((tick, tells));
        Ok(())
    }
}

/// The moments at which somebody was told, the oldest first.
#[derive(Clone, Debug)]
struct Track {
    row: Row,
    moments: VecDeque<(u32, Row)>,
    /// Steps for which his legs and his upper body have done something else here.
    odd: [u8; 2],
}

/// Which moment is shown, in steps of the server.
#[derive(Clone, Copy, Debug, Default)]
struct Clock {
    /// Steps that have passed here.
    here: f64,
    /// How far the server is ahead of that, by the packets that came fastest.
    ahead: Option<f64>,
    shown: f64,
}

/// Steps between what the server does and what is shown: a tenth of a second.
pub(crate) const LATER: f64 = 6.0;

/// How long a connection is tried again, and how often.
const GOES_BACK: Duration = Duration::from_secs(60);
const TRIES: Duration = Duration::from_secs(4);

/// Bytes that messages take while they wait. All things of a mission take half of that.
const MOST_QUEUED: usize = 1 << 26;

/// Lines that somebody has said and nobody has taken yet, and the letters of one and of a name.
const MOST_LINES: usize = 100;
const LONGEST_LINE: usize = 1000;
const LONGEST_NAME: usize = 256;

/// Metres a second of something that is shot, along each axis.
const FASTEST: Vec3 = Vec3::splat(1000.0);

/// Moments that are kept: more than are ever shown.
const MOST_MOMENTS: usize = 32;

/// Metres: a smaller difference is none, and with a larger one he is put there at once.
const NOTHING: f32 = 0.02;
const FAR: f32 = 2.0;

/// The share of the difference that is made up for with each packet.
const MENDS: f32 = 0.2;

/// Steps for which the legs and the upper body of somebody may do something else here than on the server. What follows
/// from his keys begins here at the same time, so the upper body only differs if there is more to it.
const ODD: [u8; 2] = [15, 4];

impl Clock {
    /// A packet has come with this clock.
    fn hear(&mut self, tick: u32) {
        let ahead = f64::from(tick) - self.here;
        // Slowly backwards, in case the way has become longer.
        self.ahead = Some(self.ahead.map_or(ahead, |before| ahead.max(before - 0.02)));
    }

    fn step(&mut self) {
        self.here += 1.0;
        let Some(ahead) = self.ahead else { return };
        let off = self.here + ahead - LATER - (self.shown + 1.0);
        self.shown += match off.abs() > 30.0 {
            true => off + 1.0,
            false => 1.0 + (off * 0.05).clamp(-0.25, 0.25),
        };
    }
}

impl Track {
    fn new(tick: u32, row: Row) -> Self {
        Self { row, moments: [(tick, row)].into(), odd: [0; 2] }
    }

    fn hear(&mut self, tick: u32, row: Row) {
        self.row = row;
        let last = self.moments.back().map_or(0, |(tick, _)| *tick);
        if tick <= last {
            return;
        }
        // If nothing was told for longer, he has stood there until just now.
        if tick - last > 6
            && let Some((_, still)) = self.moments.back().copied()
        {
            self.moments.push_back((tick - 2, still));
        }
        self.moments.push_back((tick, row));
        while self.moments.len() > MOST_MOMENTS {
            self.moments.pop_front();
        }
    }

    /// What was told for this moment, and where he was.
    fn at(&self, shown: f64, scale: f32, fixed: bool) -> (Row, Body) {
        let body = |row: &Row| row.body(scale, fixed);
        let behind = self.moments.partition_point(|(tick, _)| f64::from(*tick) <= shown);
        let Some(last) = behind.checked_sub(1).map(|at| &self.moments[at]) else {
            return self
                .moments
                .front()
                .map_or((self.row, body(&self.row)), |(_, r)| (*r, body(r)));
        };
        let Some(next) = self.moments.get(behind) else {
            // Nothing newer has come yet, so he goes on for a moment.
            let mut own = body(&last.1);
            let time = ((shown - f64::from(last.0)) as f32).min(LATER as f32) * STEP;
            let way = Vec2::from_angle(own.yaw).rotate(own.speed.truncate());
            own.at += (way * time).extend(0.0);
            return (last.1, own);
        };
        let part = (shown - f64::from(last.0)) / f64::from(next.0 - last.0);
        (last.1, between(&body(&last.1), &body(&next.1), part as f32))
    }
}

impl Client {
    /// Goes to a server.
    pub fn new(
        now: Instant,
        key: &Key,
        address: SocketAddr,
        visitor: Visitor,
    ) -> Result<Self, Words> {
        let mut link = Link::client(key, Limits::default());
        let peer = link.connect(now, address)?;
        Ok(Self {
            link,
            address,
            visitor,
            peer: Some(peer),
            going: Going::Connects,
            was_in: false,
            until: None,
            again: None,
            begun: None,
            waiting: Queue::default(),
            show: Show::default(),
            standings: BTreeMap::new(),
            tallies: Default::default(),
            is_busy: false,
            said: vec![],
            asked: 0,
            silence: Silence::default(),
            refuses: None,
        })
    }

    /// The connection, for whoever has the socket.
    pub fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    /// What others have said since the last time.
    pub fn take_said(&mut self) -> Vec<Line> {
        std::mem::take(&mut self.said)
    }

    /// Says something to all, or to his team.
    pub fn say(&mut self, now: Instant, text: &str, is_for_team: bool) {
        self.ask(now, &Asks::Say { text: text.to_owned(), is_for_team });
    }

    /// The key of the server, once it has shown that it has it.
    pub fn server(&self) -> Option<Identity> {
        self.visitor.trusts
    }

    /// How long a message takes there and back.
    pub fn delay(&self) -> Option<Duration> {
        self.link.delay(self.peer?)
    }

    /// Leaves the server.
    pub fn leave(&mut self, now: Instant, machine: &mut Machine) {
        self.leave_for(now, machine, say!("you have left", "你离开了"));
    }

    fn leave_for(&mut self, now: Instant, machine: &mut Machine, why: Words) {
        if let Some(peer) = self.peer {
            self.link.close(now, peer, say!("he has left", "离开了"));
            self.link.step(now);
        }
        self.end(machine, why);
    }

    fn end(&mut self, machine: &mut Machine, why: Words) {
        self.going = Going::Over(why);
        (self.peer, self.until, self.again) = (None, None, None);
        self.show = Show::default();
        self.waiting = Queue::default();
        machine.mission = None;
        machine.close();
    }

    fn ask(&mut self, now: Instant, asks: &Asks) {
        if let Some(peer) = self.peer {
            self.link.send(now, peer, Channel::Game, &written(asks));
        }
    }

    /// The first part of a step: takes in what the server has sent.
    pub fn before(&mut self, now: Instant, machine: &mut Machine) {
        self.asked = 0;
        if matches!(self.going, Going::Over(_)) {
            self.link.step(now);
            return;
        }
        if self.again.is_some_and(|again| again <= now) {
            // One that has had no answer yet asks less and less often, so a new one is begun.
            if let Some(peer) = self.peer.take() {
                self.link.close(now, peer, say!("he tries again", "重新连接"));
            }
            if self.until.is_some_and(|until| until <= now) {
                let why = say!("the server does not answer", "服务器没有回应");
                return self.end(machine, why);
            }
            self.again = Some(now + TRIES);
            self.peer = self.link.connect(now, self.address).ok();
        }
        if self.going == Going::Plays
            && let Some(peer) = self.peer
            && self.silence.step(self.link.heard(peer))
        {
            self.silence = Silence::default();
            self.link.miss(now, peer);
        }
        self.link.step(now);
        let happened: Vec<_> = self.link.take().collect();
        for happening in happened {
            match happening {
                Happening::Arrived { peer, identity, .. } if self.peer == Some(peer) => {
                    let Visitor { about, password, edition, trusts } = self.visitor.clone();
                    if trusts.is_some_and(|trusts| trusts != identity) {
                        let why = say!(
                            "at this address is another server than the last time",
                            "这个地址现在是另一台服务器，和上次的不是同一台"
                        );
                        self.link.close(now, peer, why.clone());
                        return self.end(machine, why);
                    }
                    self.again = None;
                    // Whoever comes back wants the same one.
                    self.visitor.trusts = Some(identity);
                    self.ask(now, &Asks::Hello { edition: edition.into(), about, password });
                }
                Happening::Message { peer, bytes, .. } if self.peer == Some(peer) => {
                    if let Err(why) = self.receive(machine, &bytes) {
                        return self.leave_for(now, machine, why);
                    }
                }
                Happening::Packet { peer, bytes } if self.peer == Some(peer) => self.look(&bytes),
                Happening::Gone { peer, why, is_lost } if self.peer == Some(peer) => {
                    self.lose(now, machine, why, is_lost);
                }
                _ => {}
            }
        }
        // The mission that the server plays has been loaded here.
        let has_begun = self.begun.is_some_and(|begun| machine.missions_begun() > begun);
        if self.going == Going::Waits && has_begun && machine.mission.is_some() {
            self.begun = None;
            self.going = Going::Plays;
            self.ask(now, &Asks::Ready { count: self.show.count });
        }
        if self.going == Going::Plays {
            for (_, tells) in std::mem::take(&mut self.waiting).all {
                if let Err(why) = self.hear(machine, tells) {
                    return self.leave_for(now, machine, why);
                }
            }
        }
    }

    /// The connection is gone. If it was lost, he tries to come back for a while.
    fn lose(&mut self, now: Instant, machine: &mut Machine, why: Words, is_lost: bool) {
        if !is_lost || !self.was_in {
            return self.end(machine, why);
        }
        self.until.get_or_insert(now + GOES_BACK);
        (self.peer, self.again) = (None, Some(now + TRIES));
        self.going = Going::Connects;
    }

    /// Takes in one message of the server. If it cannot be, this is why he does not stay.
    pub(crate) fn receive(&mut self, machine: &mut Machine, bytes: &[u8]) -> Result<(), Words> {
        let odd = || say!("the server says something odd", "服务器发来了看不懂的内容");
        self.hear(machine, Tells::from_server(bytes).ok_or_else(odd)?)
    }

    fn hear(&mut self, machine: &mut Machine, tells: Tells) -> Result<(), Words> {
        // What belongs to a mission waits until it is loaded.
        let is_for_all = matches!(
            tells,
            Tells::Welcome { .. }
                | Tells::House { .. }
                | Tells::Tallies { .. }
                | Tells::Player { .. }
                | Tells::Left { .. }
                | Tells::Standing { .. }
                | Tells::Gold { .. }
                | Tells::Mission { .. }
                | Tells::Said { .. }
        );
        if !is_for_all && self.going != Going::Plays {
            return self.waiting.push(0, tells);
        }
        match tells {
            Tells::Welcome { me, house, tallies, players } => {
                if !self.was_in {
                    machine.quick_start();
                }
                machine.visit(me);
                (self.was_in, self.until, self.going) = (true, None, Going::Waits);
                self.standings.clear();
                take_house(machine, house);
                self.tallies = tallies.map(counted_tally);
                machine.online.tallies = self.tallies;
                for (number, about) in players {
                    machine.set_player(number, Some(newcomer(about)));
                }
            }
            Tells::House { house } => take_house(machine, house),
            Tells::Tallies { tallies } => {
                self.tallies = tallies.map(counted_tally);
                machine.online.tallies = self.tallies;
            }
            Tells::Player { number, about } => match machine.online.player_mut(number) {
                Some(player) => player.about = newcomer(about),
                None => machine.set_player(number, Some(newcomer(about))),
            },
            Tells::Left { number } => {
                self.standings.remove(&number);
                machine.set_player(number, None);
            }
            Tells::Standing { number, standing: told } => {
                let standing = Standing {
                    team: counted(told.team),
                    troop: counted(told.troop),
                    score: counted(told.score),
                    kills: counted(told.kills),
                    deaths: counted(told.deaths),
                    ping: counted(told.ping),
                    ..told
                };
                self.standings.insert(number, standing);
                if let Some(player) = machine.online.player_mut(number) {
                    // His own choice counts until the server has answered it.
                    (player.team, player.troop) = (standing.team, standing.troop);
                    (player.ping, player.is_muted) = (standing.ping, standing.is_muted);
                    player.is_busy = standing.is_busy;
                }
            }
            Tells::Gold { gold } => {
                let me = machine.online.me.unwrap_or(-1);
                machine
                    .online
                    .player_mut(me)
                    .into_iter()
                    .for_each(|player| player.gold = counted(gold));
            }
            Tells::Mission { count, template, scene } => {
                let data = machine.data();
                let has = |number: i64, count: usize| {
                    usize::try_from(number).is_ok_and(|number| number < count)
                };
                if !has(template, data.missions.len()) || !has(scene, data.names.scenes.len()) {
                    return Err(say!(
                        "the server plays a mission or a scene that your module does not have",
                        "服务器上的任务或场景，你的模组里没有"
                    ));
                }
                self.show = Show { count, ..Show::default() };
                self.waiting = Queue::default();
                (self.begun, self.going) = (Some(machine.missions_begun()), Going::Waits);
                machine.go_to_mission(template, scene);
            }
            Tells::Said { from, text, is_for_team } => {
                let text = clean(&text, LONGEST_LINE);
                if text.is_empty() || self.said.len() >= MOST_LINES {
                    return Ok(());
                }
                // What the server says by itself is from nobody, and the module has no say in it.
                if from == OF_SERVER {
                    self.said.push(Line { from, text, is_for_team });
                    return Ok(());
                }
                // A line counts as soon as the module is asked about it, or a server could let a script that keeps
                // every line to itself run on and on.
                if self.asked >= MOST_LINES || machine.online.player(from).is_none() {
                    return Ok(());
                }
                self.asked += 1;
                if let Some(text) = machine.hear_chat(from, &text, is_for_team) {
                    let text = clean(&text, LONGEST_LINE);
                    self.said.push(Line { from, text, is_for_team });
                }
            }
            Tells::Letter { letter } => _ = machine.online.arrive_from_server(letter.mail()),
            Tells::Now { tick } => self.show.tick = tick,
            Tells::Come { all } => {
                let tick = self.show.tick;
                for one in &all {
                    if self.show.tracks.len() <= one.id {
                        self.show.tracks.resize(one.id + 1, None);
                    }
                    self.show.tracks[one.id] = Some(Track::new(tick, one.row));
                }
                let lies = all.iter().filter(|one| one.row.status() != Status::Alive);
                let lies: Vec<_> = lies.map(|one| (one.id, one.row.legs())).collect();
                let rules = machine.mission.as_ref().map(|mission| mission.rules.clone());
                let Some(rules) = rules else { return Ok(()) };
                let known = |one: Whole| Whole {
                    gear: known_gear(one.gear, &rules),
                    ways: one.ways.bounded(&rules),
                    ..one
                };
                let all: Vec<_> = all.into_iter().map(known).collect();
                let ways: Vec<_> = all.iter().map(|one| (one.id, one.ways.clone())).collect();
                let all = all.into_iter().map(Whole::received).collect();
                machine.receive_agents(all)?;
                let Some(mission) = &mut machine.mission else { return Ok(()) };
                if !ways.into_iter().all(|(id, ways)| ways.give(mission, id)) {
                    return Err(too_much());
                }
                for (id, legs) in lies {
                    does(mission, id, 0, legs, 1.0);
                }
            }
            tells => return self.show.coming.push(self.show.tick, tells),
        }
        Ok(())
    }

    /// Takes in a packet with those who move.
    pub(crate) fn look(&mut self, bytes: &[u8]) {
        if self.going != Going::Plays {
            return;
        }
        let mut from = Reader::new(bytes);
        let Some(head) = Head::take(&mut from) else { return };
        let show = &mut self.show;
        let is_new = head.number > show.newest
            || show.newest - head.number <= 64
                && head.number < show.newest
                && show.before & 1 << (show.newest - head.number - 1) == 0;
        if head.count != show.count || !is_new {
            return;
        }
        let mut rows = vec![];
        while !from.is_empty() {
            let Some(id) = AgentId::take(&mut from) else { return };
            // Whoever is not known yet comes with a message that is still on its way. This packet is not
            // confirmed, so all of it will be told again.
            let Some(track) = show.tracks.get(id).and_then(Option::as_ref) else { return };
            let mut row = track.row;
            if row.take_groups(&mut from).is_none() {
                return;
            }
            rows.push((id, row));
        }
        // One that comes late says nothing about later moments, and yet is confirmed.
        let is_late = head.number < show.newest;
        if is_late {
            // The server takes it for known now, which it is not, because a later one may have changed only some of
            // it. So it counts as lost.
            return;
        }
        let far = head.number - show.newest;
        show.before = match far {
            1..=63 if show.newest > 0 => show.before << far | 1 << (far - 1),
            64 if show.newest > 0 => 1 << 63,
            _ => 0,
        };
        show.newest = head.number;
        show.clock.hear(head.tick);
        for (id, row) in rows {
            if let Some(track) = &mut show.tracks[id] {
                track.hear(head.tick, row);
            }
        }
        if head.done >= show.done {
            show.done = head.done;
            show.steps.retain(|(number, _)| *number > head.done);
        }
    }

    /// The second part of a step, when the player has said what he wants: lets the mission go on.
    pub fn step(&mut self, machine: &mut Machine, ground: &dyn Ground) {
        if self.going != Going::Plays {
            return;
        }
        self.show.clock.step();
        if let Err(why) = self.happen(machine) {
            self.refuses = Some(why);
            return;
        }
        let Some(mission) = &mut machine.mission else { return };
        let me = mission.player;
        let mine = me.map(|me| mission.agents.carrier(me));
        self.show.follow(mission, me, mine);
        self.show.mend(mission, mine);
        // The server hears it no finer than this.
        let control = me.map_or_else(Default::default, |me| mission.agents.controls[me]);
        let keys = Keys::of(&control);
        if let Some(me) = me {
            mission.agents.controls[me] = keys.control();
        }
        // What is shot and what falls to the ground comes from the server.
        mission.follows = true;
        if !machine.step_mission(ground) {
            return;
        }
        let Some(mission) = &mut machine.mission else { return };
        self.show.place(mission, me, mine);
        let show = &mut self.show;
        show.number += 1;
        show.steps.push_back((show.number, keys));
        while show.steps.len() > MOST_STEPS {
            show.steps.pop_front();
        }
        if let Some(mine) = mine {
            show.was.push_back((show.number, mine, mission.agents.bodies[mine]));
        }
        while show.was.len() > 256 {
            show.was.pop_front();
        }
    }

    /// Lets happen what has happened at the moment that is shown. What concerns himself does not wait.
    fn happen(&mut self, machine: &mut Machine) -> Result<(), Words> {
        let me = machine.mission.as_ref().and_then(|mission| mission.player);
        let coming = std::mem::take(&mut self.show.coming);
        for (tick, tells) in coming.all {
            let is_mine = match &tells {
                Tells::Struck { struck } => {
                    Some(struck.blow.to) == me || Some(struck.blow.by) == me
                }
                Tells::Shot { shot } => Some(shot.by) == me,
                Tells::Gear { id, .. } | Tells::Ways { id, .. } => Some(*id) == me,
                _ => false,
            };
            if !is_mine && f64::from(tick) > self.show.clock.shown {
                self.show.coming.push(tick, tells)?;
                continue;
            }
            let there = |id: AgentId| {
                let agents = machine.mission.as_ref().map(|mission| &mission.agents);
                agents.is_some_and(|agents| agents.there.get(id) == Some(&true))
            };
            match tells {
                Tells::Struck { struck } => {
                    let (damage, health) = (points(struck.damage), points(struck.health));
                    machine.receive_blow(&Struck { damage, health, ..struck });
                }
                Tells::End { id, status } => machine.receive_end(id, status),
                Tells::Go { all } => all.into_iter().for_each(|id| machine.take_away(id)),
                Tells::Gear { id, gear } if there(id) => {
                    let Some(mission) = &mut machine.mission else { continue };
                    mission.agents.gear[id] = known_gear(gear, &mission.rules);
                }
                Tells::Ways { id, ways } if there(id) => {
                    let Some(mission) = &mut machine.mission else { continue };
                    let rules = mission.rules.clone();
                    if !ways.bounded(&rules).give(mission, id) {
                        return Err(too_much());
                    }
                }
                Tells::Thing { id, thing } => {
                    let Some(mission) = &mut machine.mission else { continue };
                    let item = thing.item.and_then(|item| known(item, &mission.rules));
                    let thing = Object { item, ..thing }.thing(mission.time);
                    mission.receive_thing(id, thing)?;
                }
                Tells::Shot { shot } if there(shot.by) => {
                    let Some(mission) = &mut machine.mission else { continue };
                    let known = |item: Item| known(item, &mission.rules);
                    let Some((weapon, item)) = known(shot.weapon).zip(known(shot.item)) else {
                        continue;
                    };
                    let flies = shot.flies.clamp(-FASTEST, FASTEST);
                    // Whoever has no room for it does not see it.
                    _ = mission.add_missile(shot.by, shot.at, flies, weapon, item);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The last part of a step, when scripts have run: sends what the server has to know.
    pub fn after(&mut self, now: Instant, machine: &mut Machine) {
        if let Some(why) = self.refuses.take() {
            return self.leave_for(now, machine, why);
        }
        if !matches!(self.going, Going::Over(_)) && self.was_in {
            // Scripts here count, too, when somebody falls.
            machine.online.tallies = self.tallies;
            for (number, standing) in &self.standings {
                if let Some(player) = machine.online.player_mut(*number) {
                    (player.score, player.kills) = (standing.score, standing.kills);
                    (player.deaths, player.agent) = (standing.deaths, standing.agent);
                }
            }
        }
        if self.going == Going::Plays && machine.mission.is_none() {
            // Scripts have ended the mission here, which the player does to leave.
            return self.leave(now, machine);
        }
        let mail = machine.online.take_mail();
        if self.going == Going::Plays {
            for mail in mail {
                self.ask(now, &Asks::Letter { letter: mail.into() });
            }
            let is_busy = machine.screens.screens().iter().any(|screen| !screen.read_only);
            if self.is_busy != is_busy {
                self.is_busy = is_busy;
                self.ask(now, &Asks::Busy { is_busy });
            }
            self.send_steps();
        }
        self.link.step(now);
    }

    fn send_steps(&mut self) {
        let show = &self.show;
        let (Some(peer), Some((first, _))) = (self.peer, show.steps.front()) else { return };
        if !show.number.is_multiple_of(2) {
            return;
        }
        let steers = Steers {
            count: show.count,
            newest: show.newest,
            before: show.before,
            first: *first,
            steps: show.steps.iter().map(|(_, keys)| *keys).collect(),
        };
        self.link.toss(peer, written(&steers));
    }
}

fn newcomer(about: About) -> Newcomer {
    let name = clean(&about.name, LONGEST_NAME);
    About { name, ..about }.newcomer()
}

fn take_house(machine: &mut Machine, house: House) {
    let hosting = &mut machine.online.hosting;
    (hosting.name, hosting.welcome) = (clean(&house.name, LONGEST_NAME), house.welcome);
    hosting.most_players = house.most_players.clamp(0, 250);
    hosting.take_settings(&house.settings);
}

/// Lets a part of somebody do this from now on, that far.
fn does(mission: &mut Mission, id: AgentId, part: usize, action: Option<u16>, progress: f32) {
    let rules = mission.rules.clone();
    let start = Start { choice: mission.agents.origins[id].dna, forced: true, ..Start::default() };
    let channel = &mut mission.agents.doing[id].channels[part];
    match action {
        Some(action) if channel.start(&rules.actions, action, &start) => channel.jump(progress),
        Some(_) => {}
        None => channel.stop(),
    }
}

impl Show {
    /// Lets everybody else want what he wanted at the moment that is shown, and have what he had.
    fn follow(&mut self, mission: &mut Mission, me: Option<AgentId>, mine: Option<AgentId>) {
        let shown = self.clock.shown;
        for id in 0..self.tracks.len().min(mission.agents.len()) {
            let Some(track) = self.tracks[id].as_mut().filter(|_| mission.agents.there[id]) else {
                continue;
            };
            let old = mission.agents.bodies[id];
            let is_me = Some(id) == me;
            let (row, body) = match is_me {
                true => (track.row, old),
                false => track.at(shown, old.scale, old.fixed),
            };
            let agents = &mut mission.agents;
            if agents.is_alive(id) && row.status() == Status::Alive {
                agents.lives[id].health = row.health().max(f32::MIN_POSITIVE);
            }
            (agents.gear[id].held, agents.gear[id].other_way) = (row.held(), row.other_way());
            let horse = row.horse().filter(|horse| agents.can_mount(id, *horse));
            if agents.riding[id].horse != horse && agents.is_alive(id) {
                agents.mount(id, horse);
            }
            if is_me || Some(id) == mine {
                continue;
            }
            agents.controls[id] = row.control();
            if agents.riding[id].horse.is_none() {
                agents.bodies[id].speed = body.speed;
            }
            // What follows from his keys is done here. Whatever scripts have let him do has to be told.
            let told = [row.legs().map(|legs| (legs, 0.0)), row.upper()];
            for (part, told) in told.into_iter().enumerate() {
                let does_here = mission.agents.doing[id].channels[part].action();
                let odd = &mut track.odd[part];
                *odd = if does_here == told.map(|told| told.0) { 0 } else { *odd + 1 };
                if *odd > ODD[part] {
                    *odd = 0;
                    does(
                        mission,
                        id,
                        part,
                        told.map(|told| told.0),
                        told.map_or(0.0, |told| told.1),
                    );
                }
            }
        }
    }

    /// Moves himself, or his horse, to where the server has him after the same step.
    fn mend(&mut self, mission: &mut Mission, mine: Option<AgentId>) {
        let Some(mine) = mine else { return };
        while self.was.front().is_some_and(|(number, ..)| *number < self.done) {
            self.was.pop_front();
        }
        let Some((number, who, was)) = self.was.front().copied() else { return };
        let Some(track) = self.tracks.get(mine).and_then(Option::as_ref) else { return };
        if number != self.done || who != mine {
            return;
        }
        self.was.pop_front();
        let there = track.row.body(was.scale, was.fixed);
        let off = there.at - was.at;
        let far = off.length();
        let share = match far {
            _ if far < NOTHING => 0.0,
            _ if far > FAR => 1.0,
            _ => MENDS,
        };
        let turned = between(&was, &there, share).yaw - was.yaw;
        let faster = (there.speed - was.speed) * share;
        let move_by = |body: &mut Body, off: Vec3| {
            (body.at, body.yaw) = (body.at + off, body.yaw + turned);
            body.speed += faster;
        };
        move_by(&mut mission.agents.bodies[mine], off * share);
        self.was.iter_mut().for_each(|(.., body)| move_by(body, off * share));
    }

    /// Puts all others where they were at the moment that is shown.
    fn place(&mut self, mission: &mut Mission, me: Option<AgentId>, mine: Option<AgentId>) {
        let agents = &mut mission.agents;
        for id in 0..self.tracks.len().min(agents.len()) {
            let is_mine = Some(id) == me || Some(id) == mine;
            let Some(track) = self.tracks[id].as_ref().filter(|_| agents.there[id] && !is_mine)
            else {
                continue;
            };
            let old = agents.bodies[id];
            agents.bodies[id] = track.at(self.clock.shown, old.scale, old.fixed).1;
        }
        for id in 0..agents.len() {
            if let Some(horse) = agents.riding[id].horse.filter(|_| Some(id) != me) {
                let carries = agents.bodies[horse];
                let body = &mut agents.bodies[id];
                (body.at, body.yaw, body.speed) = (carries.at, carries.yaw, carries.speed);
            }
        }
    }
}
