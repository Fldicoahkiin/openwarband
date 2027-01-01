//! The server: works everything out, and tells each guest what he has to know.

use crate::{
    book::Book,
    client::LATER,
    edition::Edition,
    key::{Identity, Key},
    link::{Channel, Happening, Limits, Link, PeerId, Silence},
    message::{
        About, Asks, Head, House, Letter, MOST_STEPS, OF_SERVER, Object, Shot, Standing, Steers,
        Tells, Ways, Whole, flies,
    },
    row::{Keys, Row},
    socket::Sign,
    wire::{Wire, read, written},
};
use openwarband_mission::{AgentId, Control, Gear, Mission, STEP, Status, TEAMS};
use openwarband_script::{Chat, Machine, Newcomer, Seat, Tally, To};
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};

/// Seconds that strikes and shots of a guest look back at most, however slow his connection is. Whoever was hit must
/// not have been behind a wall for long.
const MOST_LATE: f32 = 0.3;

/// How the server treats its guests.
#[derive(Clone, Debug)]
pub struct Rules {
    /// Whoever loses his connection has this long to come back to his place.
    pub waits: Duration,
    /// Messages and bytes that somebody may send in a second. For a moment it may be four times as much.
    pub messages: f64,
    pub bytes: f64,
    /// Packets with moving people that one guest gets at a time, 30 times a second.
    pub packets: usize,
}

impl Default for Rules {
    fn default() -> Self {
        Self { waits: Duration::from_secs(60), messages: 100.0, bytes: 32_768.0, packets: 3 }
    }
}

/// Something that whoever runs the server wants to know.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Came {
        number: i64,
        name: String,
        identity: Identity,
        address: SocketAddr,
    },
    /// His connection is gone, but he may come back.
    Lost {
        number: i64,
        why: Words,
    },
    Left {
        number: i64,
        name: String,
    },
    Refused {
        address: SocketAddr,
        why: Words,
    },
    Said {
        number: i64,
        text: String,
        is_for_team: bool,
    },
    /// Something could not be written into the files of the server.
    NotKept(String),
}

pub struct Server {
    link: Link,
    edition: Edition,
    pub rules: Rules,
    /// Who has been here before, and who leads the server. Nothing that a guest says about himself makes him a leader.
    book: Option<Book>,
    leaders: BTreeSet<Identity>,
    /// How many people may still come who have never been here.
    strangers: Purse,
    pub(crate) guests: Vec<Guest>,
    /// Steps that have passed.
    tick: u32,
    known: Known,
    notes: Vec<Note>,
}

/// Messages of a guest that wait until he is let in.
const MOST_EARLY: usize = 64;

/// How far a guest is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// He has not said who he is.
    Greets,
    /// He is told of the players, and loads the mission.
    Loads,
    /// He has loaded the mission with this count, and will hear who is there.
    Ready,
    Plays,
}

pub(crate) struct Guest {
    /// Nothing while he is away.
    pub(crate) peer: Option<PeerId>,
    /// Since when he greets, or is away.
    since: Instant,
    pub(crate) identity: Identity,
    pub(crate) address: SocketAddr,
    seat: Option<Seat>,
    stage: Stage,
    /// The module has heard of him.
    is_known: bool,
    silence: Silence,
    messages: Purse,
    bytes: Purse,
    steps: Steps,
    view: View,
    gold: Option<i64>,
    /// What his scripts have sent before he is let in, which is in the same step.
    early: Vec<Letter>,
}

impl Guest {
    pub(crate) fn new(
        now: Instant,
        peer: PeerId,
        identity: Identity,
        address: SocketAddr,
        rules: &Rules,
    ) -> Self {
        Self {
            peer: Some(peer),
            since: now,
            identity,
            address,
            seat: None,
            stage: Stage::Greets,
            is_known: false,
            silence: Silence::default(),
            messages: Purse::new(now, rules.messages),
            bytes: Purse::new(now, rules.bytes),
            steps: Steps::default(),
            view: View::default(),
            gold: None,
            early: vec![],
        }
    }
}

/// What somebody may still spend. It fills up with time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Purse {
    left: f64,
    /// What it gets in a second, and what it holds.
    second: f64,
    most: f64,
    at: Instant,
}

impl Purse {
    fn new(now: Instant, second: f64) -> Self {
        Self { left: second * 4.0, second, most: second * 4.0, at: now }
    }

    fn spend(&mut self, now: Instant, costs: f64) -> bool {
        let passed = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + passed * self.second).min(self.most) - costs;
        self.at = now;
        self.left >= 0.0
    }
}

/// The steps of a guest that wait to be done. One is done in each step of the server, whatever comes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Steps {
    waiting: VecDeque<(u32, Keys)>,
    done: u32,
    last: Keys,
    /// Steps in a row for which nothing has come.
    idle: u32,
    /// The fewest that have waited lately, and since how many steps that counts.
    fewest: usize,
    counted: u32,
}

/// Steps that wait at most. More only come from somebody whose clock runs too fast.
const MOST_WAITING: usize = 60;

/// Steps for which somebody goes on with what he did last, and over which one is counted who sends too early.
const GOES_ON: u32 = 20;
const COUNTS: u32 = 120;

impl Steps {
    fn add(&mut self, first: u32, steps: &[Keys]) {
        let newest = self.waiting.back().map_or(self.done, |(number, _)| *number);
        for (number, keys) in (first..=u32::MAX).zip(steps) {
            if number > newest && self.waiting.len() < MOST_WAITING {
                self.waiting.push_back((number, *keys));
            }
        }
    }

    fn next(&mut self) -> Control {
        self.counted += 1;
        self.fewest = self.fewest.min(self.waiting.len());
        if self.counted >= COUNTS {
            // If there has always been more than one, he sends earlier than he has to, and everything that he
            // does comes too late by as much.
            for _ in 1..self.fewest {
                self.done = self.waiting.pop_front().map_or(self.done, |(number, _)| number);
            }
            (self.counted, self.fewest) = (0, usize::MAX);
        }
        match self.waiting.pop_front() {
            Some((number, keys)) => (self.done, self.last, self.idle) = (number, keys, 0),
            None => self.idle += 1,
        }
        let control = self.last.control();
        match self.idle {
            0 => control,
            // What is done once is not done again.
            1..=GOES_ON => Control { jumps: false, kicks: false, carries: None, ..control },
            _ => Control { look: control.look, ..Control::default() },
        }
    }
}

/// What a guest knows about those who move.
#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    seen: Vec<Seen>,
    /// Packets that he has not confirmed, by their numbers.
    flying: VecDeque<(u32, Vec<Told>)>,
    number: u32,
}

/// What a packet says about somebody, and which groups of that are in it.
#[derive(Clone, Copy, Debug)]
struct Told {
    id: AgentId,
    row: Row,
    groups: u8,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    /// What he had when he last confirmed something about this one.
    has: Row,
    /// Groups that are on their way. Whether he has them already is not known, so they are told again.
    open: u8,
    /// Grows until he is told again.
    waits: f32,
}

/// Packets that are remembered until they are confirmed: two seconds and more.
const MOST_IN_FLIGHT: usize = 256;

impl View {
    /// Marks what has come: the packet with the number `newest`, and those of the 64 before it whose bits are set.
    fn confirm(&mut self, newest: u32, before: u64) {
        if newest > self.number {
            return;
        }
        while let Some((number, _)) = self.flying.front()
            && *number <= newest
        {
            let Some((number, rows)) = self.flying.pop_front() else { return };
            let far = newest - number;
            let came = far == 0 || far <= 64 && before & 1 << (far - 1) != 0;
            for told in rows.into_iter().filter(|_| came) {
                self.seen[told.id].has = told.row;
            }
        }
        self.seen.iter_mut().for_each(|seen| seen.open = 0);
        for told in self.flying.iter().flat_map(|(_, rows)| rows) {
            self.seen[told.id].open |= told.groups;
        }
    }
}

/// What has been told to all, so that only changes are told.
#[derive(Default)]
struct Known {
    /// Missions that the machine has begun, and those that guests are told of.
    begun: u64,
    count: u32,
    /// By the number of the agent.
    there: Vec<bool>,
    status: Vec<Status>,
    gear: Vec<Gear>,
    ways: Vec<Ways>,
    /// By the number of the thing.
    things: Vec<Object>,
    /// Until when shots have been told.
    shots: f64,
    players: BTreeMap<i64, (About, Standing)>,
    tallies: [Tally; TEAMS],
    house: House,
}

impl Known {
    fn mission(&self, machine: &Machine) -> Option<Tells> {
        let mission = machine.mission.as_ref()?;
        let (count, scene) = (self.count, mission.scene);
        Some(Tells::Mission { count, template: i64::from(mission.template), scene })
    }
}

/// People whom the server has never seen, and who may come at once. After that it is one in a second, so that
/// nobody can fill its files with keys.
const MOST_STRANGERS: f64 = 120.0;

/// Time for the first message.
const GREETS: Duration = Duration::from_secs(10);

/// Time to load a scene. Meanwhile somebody takes a place without playing.
const LOADS: Duration = Duration::from_secs(300);

/// People in one message.
const TOGETHER: usize = 200;

/// Letters in what somebody says, and in a name.
const MOST_SAID: usize = 200;
const LONGEST_NAME: usize = 28;

/// Letters in each line of what the server says about itself. All of them together fit into the answer to a
/// question for servers.
const MOST_ON_SIGN: usize = 28;

fn whole(machine: &Machine, mission: &Mission, id: AgentId) -> Whole {
    let agents = &mission.agents;
    Whole {
        id,
        kind: agents.kinds[id],
        origin: agents.origins[id],
        ways: Ways::of(mission, id),
        gear: agents.gear[id],
        scale: agents.bodies[id].scale,
        begun: agents.lives[id].begun,
        player: machine.online.leads(id as i64),
        row: Row::of(agents, id),
    }
}

fn house(machine: &Machine) -> House {
    let hosting = &machine.online.hosting;
    House {
        name: hosting.name.clone(),
        welcome: hosting.welcome.clone(),
        most_players: hosting.most_players,
        settings: hosting.settings().to_vec(),
    }
}

/// All things of the mission, as guests who have loaded it have them.
fn objects(machine: &Machine) -> Vec<Object> {
    let things = machine.mission.iter().flat_map(|mission| mission.things.iter());
    things.map(|(_, thing)| Object::news(thing)).collect()
}

/// One line without anything that is not seen.
pub(crate) fn clean(text: &str, most: usize) -> String {
    let seen = text.trim().chars().filter(|letter| !letter.is_control());
    seen.take(most).collect::<String>().trim().to_owned()
}

impl Server {
    /// Waits for guests who play the same, and remembers them in this folder. The machine has to be
    /// a server already, see [`Machine::host`].
    pub fn open(
        now: Instant,
        folder: &Path,
        edition: Edition,
        machine: &mut Machine,
    ) -> Result<Self, Words> {
        let (book, key) = Book::open(folder).map_err(|error| {
            let folder = folder.display();
            say!("{folder} cannot be used: {error}", "{folder} 不能用：{error}")
        })?;
        machine.online.banned = book.banned.clone();
        let leaders = book.leaders.clone();
        Ok(Self { book: Some(book), leaders, ..Self::new(now, &key, edition)? })
    }

    /// The same without remembering anybody.
    pub fn new(now: Instant, key: &Key, edition: Edition) -> Result<Self, Words> {
        // Only the greeting and what scripts send come from guests.
        let limits = Limits { message: 1 << 16, ..Limits::default() };
        Ok(Self {
            link: Link::server(key, limits)?,
            edition,
            rules: Rules::default(),
            book: None,
            leaders: BTreeSet::new(),
            strangers: Purse { left: MOST_STRANGERS, second: 1.0, most: MOST_STRANGERS, at: now },
            guests: vec![],
            tick: 0,
            known: Known::default(),
            notes: vec![],
        })
    }

    /// The connections, for whoever has the socket.
    pub fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    pub fn take_notes(&mut self) -> Vec<Note> {
        std::mem::take(&mut self.notes)
    }

    /// The first half of a step: takes in what guests have sent, and lets their people do what they want.
    pub fn before(&mut self, now: Instant, machine: &mut Machine) {
        self.link.step(now);
        let happened: Vec<_> = self.link.take().collect();
        for happening in happened {
            match happening {
                Happening::Arrived { peer, identity, address } => {
                    self.guests.push(Guest::new(now, peer, identity, address, &self.rules));
                }
                Happening::Message { peer, bytes, .. } => self.hear(now, machine, peer, &bytes),
                Happening::Packet { peer, bytes } => self.hear_steps(now, peer, &bytes),
                Happening::Gone { peer, why, is_lost } => {
                    self.lose(now, machine, peer, why, is_lost);
                }
            }
        }
        self.look_after(now, machine);
        let Some(mission) = &mut machine.mission else { return };
        mission.keep_past(MOST_LATE);
        for guest in &mut self.guests {
            let control = guest.steps.next();
            let delay = guest.peer.and_then(|peer| self.link.delay(peer)).unwrap_or_default();
            let player = guest.seat.and_then(|seat| machine.online.player(seat.number));
            let agent = player.and_then(|player| mission.agents.find(player.agent?));
            if let Some(agent) = agent {
                // Whoever is away stands still.
                let look = mission.agents.controls[agent].look;
                mission.agents.controls[agent] = match guest.stage {
                    Stage::Plays => control,
                    _ => Control { look, ..Control::default() },
                };
                mission.agents.minds[agent].steered = true;
                // What he sees has been on its way to him, is shown a moment later, and what he does about it has
                // been on its way here.
                let late = match guest.stage {
                    Stage::Plays => delay.as_secs_f32() + LATER as f32 * STEP,
                    _ => 0.0,
                };
                mission.sees_late(agent, late.min(MOST_LATE));
            }
        }
    }

    /// Those who wait too long, and those whom a script has thrown out.
    fn look_after(&mut self, now: Instant, machine: &mut Machine) {
        for guest in self.guests.iter_mut().filter(|guest| guest.stage == Stage::Plays) {
            if let Some(peer) = guest.peer
                && guest.silence.step(self.link.heard(peer))
            {
                guest.silence = Silence::default();
                self.link.miss(now, peer);
            }
        }
        for at in (0..self.guests.len()).rev() {
            let guest = &self.guests[at];
            let since = now.saturating_duration_since(guest.since);
            let is_out = guest.seat.is_some_and(|seat| !machine.online.has(seat));
            let why = match (guest.peer, guest.stage) {
                _ if is_out => say!("the server has thrown you out", "服务器请你离开了"),
                (Some(_), Stage::Loads) if since > LOADS => {
                    say!("you have not loaded the scene in time", "载入场景用了太久")
                }
                (Some(_), Stage::Greets) if since > GREETS => {
                    say!("nobody has said who comes", "没有说是谁要进来")
                }
                (None, _) if since > self.rules.waits => say!("he did not come back", "没有再回来"),
                _ => continue,
            };
            self.dismiss(now, machine, at, why);
        }
    }

    /// Lets a guest go for good.
    fn dismiss(&mut self, now: Instant, machine: &mut Machine, at: usize, why: Words) {
        let guest = self.guests.swap_remove(at);
        if let Some(peer) = guest.peer {
            self.link.close(now, peer, why);
        }
        let Some(seat) = guest.seat else { return };
        if let Some(player) =
            machine.online.player(seat.number).filter(|_| machine.online.has(seat))
        {
            let name = player.about.name.clone();
            machine.drop_player(seat.number);
            self.notes.push(Note::Left { number: seat.number, name });
        }
    }

    fn refuse(&mut self, now: Instant, at: usize, why: Words) {
        let guest = self.guests.swap_remove(at);
        self.notes.push(Note::Refused { address: guest.address, why: why.clone() });
        if let Some(peer) = guest.peer {
            self.link.close(now, peer, why);
        }
    }

    fn find(&self, peer: PeerId) -> Option<usize> {
        self.guests.iter().position(|guest| guest.peer == Some(peer))
    }

    /// The connection of somebody is gone.
    fn lose(
        &mut self,
        now: Instant,
        machine: &mut Machine,
        peer: PeerId,
        why: Words,
        is_lost: bool,
    ) {
        let Some(at) = self.find(peer) else { return };
        let guest = &mut self.guests[at];
        (guest.peer, guest.since) = (None, now);
        match guest.seat {
            None => _ = self.guests.swap_remove(at),
            // Whoever has gone by himself does not come back in a moment.
            Some(_) if !is_lost => self.dismiss(now, machine, at, why),
            Some(seat) => {
                (guest.stage, guest.steps) = (Stage::Loads, Steps::default());
                guest.early.clear();
                self.notes.push(Note::Lost { number: seat.number, why });
            }
        }
    }

    pub(crate) fn hear(&mut self, now: Instant, machine: &mut Machine, peer: PeerId, bytes: &[u8]) {
        let Some(at) = self.find(peer) else { return };
        let guest = &mut self.guests[at];
        let fits = guest.messages.spend(now, 1.0) & guest.bytes.spend(now, bytes.len() as f64);
        if !fits {
            let why = say!("you have sent too much", "你发来的东西太多");
            return self.dismiss(now, machine, at, why);
        }
        match (read::<Asks>(bytes), guest.stage) {
            (Some(Asks::Hello { edition, about, password }), Stage::Greets) => {
                self.greet(now, machine, at, &edition, about, &password);
            }
            (None, _) | (_, Stage::Greets) | (Some(Asks::Hello { .. }), _) => {
                let why = say!("your game says something odd", "你的游戏发来了看不懂的内容");
                self.dismiss(now, machine, at, why);
            }
            // It may have been on its way when another mission began.
            (Some(Asks::Ready { count }), Stage::Loads) if count == self.known.count => {
                guest.stage = Stage::Ready;
            }
            (Some(Asks::Ready { .. }), _) => {}
            (Some(asks), stage) => {
                let Some(seat) = guest.seat else { return };
                match asks {
                    Asks::Letter { letter } if stage == Stage::Plays => {
                        // One that does not fit gets lost, as if nobody had sent it.
                        machine.online.arrive(seat, letter.mail());
                    }
                    // The module hears of him first, and then what he has to say.
                    Asks::Letter { letter } if stage == Stage::Ready => {
                        if guest.early.len() < MOST_EARLY {
                            guest.early.push(letter);
                        }
                    }
                    Asks::Busy { is_busy } => {
                        if let Some(player) = machine.online.player_mut(seat.number) {
                            player.is_busy = is_busy;
                        }
                    }
                    Asks::Say { text, is_for_team } => {
                        self.say(now, machine, seat.number, &text, is_for_team);
                    }
                    _ => {}
                }
            }
        }
    }

    fn greet(
        &mut self,
        now: Instant,
        machine: &mut Machine,
        at: usize,
        edition: &Edition,
        about: About,
        password: &str,
    ) {
        let (identity, address) = (self.guests[at].identity, self.guests[at].address);
        let hosting = &machine.online.hosting;
        if let Some(why) = self.edition.asks_of(edition) {
            return self.refuse(now, at, why);
        }
        if !hosting.password.is_empty() && hosting.password != password {
            return self.refuse(now, at, say!("the password is wrong", "密码不对"));
        }
        // Whoever comes back finds his seat, also if the old connection has not noticed yet that it is gone.
        let old = self.guests.iter().position(|guest| {
            guest.identity == identity && guest.seat.is_some_and(|seat| machine.online.has(seat))
        });
        if let Some(old) = old {
            let was = &mut self.guests[old];
            let (seat, is_known) = (was.seat.take(), was.is_known);
            if let Some(peer) = was.peer {
                let why = say!("you have come in from somewhere else", "你从另一处进来了");
                self.link.close(now, peer, why);
            }
            (self.guests[at].seat, self.guests[at].is_known) = (seat, is_known);
            (self.guests[at].stage, self.guests[at].since) = (Stage::Loads, now);
            self.welcome(now, machine, at);
            self.guests.swap_remove(old);
            return;
        }
        let name = Some(clean(&about.name, LONGEST_NAME)).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| "Player".into());
        let is_stranger = self.book.as_ref().is_some_and(|book| !book.knows(identity));
        if is_stranger && !self.strangers.spend(now, 1.0) {
            let why =
                say!("too many come at once, try again soon", "一下子来的人太多，请过会儿再试");
            return self.refuse(now, at, why);
        }
        let who = Newcomer {
            name: name.clone(),
            identity: identity.to_string(),
            address: address.ip().to_canonical().to_string(),
            is_admin: self.leaders.contains(&identity),
            ..about.newcomer()
        };
        let Some(seat) = machine.seat(who) else {
            let why = say!("there is no place for you", "没有你的位置：人满了，或者你被禁止进入");
            return self.refuse(now, at, why);
        };
        if let Some(number) = self.book.as_mut().map(|book| book.number(identity, &name)) {
            let number = self.keep(number);
            if let Some(player) = machine.online.player_mut(seat.number) {
                player.about.unique = number;
            }
        }
        self.guests[at].seat = Some(seat);
        (self.guests[at].stage, self.guests[at].since) = (Stage::Loads, now);
        self.notes.push(Note::Came { number: seat.number, name, identity, address });
        self.welcome(now, machine, at);
    }

    /// What came of writing something down.
    fn keep<T>(&mut self, kept: io::Result<T>) -> Option<T> {
        match kept {
            Ok(value) => Some(value),
            Err(error) => {
                self.notes.push(Note::NotKept(error.to_string()));
                None
            }
        }
    }

    /// The key of a player.
    pub fn identity_of(&self, number: i64) -> Option<Identity> {
        let is_it = |guest: &&Guest| guest.seat.is_some_and(|seat| seat.number == number);
        self.guests.iter().find(is_it).map(|guest| guest.identity)
    }

    /// Lets somebody lead the server from now on, or not any more.
    pub fn lead(&mut self, who: Identity, leads: bool, machine: &mut Machine) -> io::Result<()> {
        match leads {
            true => _ = self.leaders.insert(who),
            false => _ = self.leaders.remove(&who),
        }
        for guest in self.guests.iter().filter(|guest| guest.identity == who) {
            let player = guest.seat.and_then(|seat| machine.online.player_mut(seat.number));
            player.into_iter().for_each(|player| player.about.is_admin = leads);
        }
        let Some(book) = &mut self.book else { return Ok(()) };
        book.leaders = self.leaders.clone();
        book.keep_leaders()
    }

    /// Says something to all in the name of the server.
    pub fn announce(&mut self, now: Instant, text: &str) {
        let text = clean(text, MOST_SAID);
        self.send_all(
            now,
            &written(&Tells::Said { from: OF_SERVER, text, is_for_team: false }),
            |_| true,
        );
    }

    /// What it tells those who look for servers.
    pub fn sign(&self, machine: &Machine) -> Sign {
        let cut = |text: &str| clean(text, MOST_ON_SIGN);
        let mission = machine.mission.as_ref();
        let template = mission.and_then(|own| machine.data().missions.get(own.template as usize));
        let scene = mission.and_then(|own| usize::try_from(own.scene).ok());
        let scene = scene.and_then(|scene| machine.data().names.scenes.get(scene));
        let hosting = &machine.online.hosting;
        Sign {
            name: cut(&hosting.name),
            module: cut(&self.edition.module),
            sum: self.edition.sum(),
            mission: template.map(|template| cut(&template.id)).unwrap_or_default(),
            scene: scene.map(|scene| cut(scene)).unwrap_or_default(),
            players: self.guests() as u32,
            most: hosting.most_players.clamp(0, 250) as u32,
            has_password: !hosting.password.is_empty(),
        }
    }

    /// Tells a guest who he is, who else is there, and what is played.
    fn welcome(&mut self, now: Instant, machine: &Machine, at: usize) {
        let Some(seat) = self.guests[at].seat else { return };
        let players = &self.known.players;
        let own =
            machine.online.player(seat.number).map(|own| (seat.number, About::of(&own.about)));
        let others = players.iter().filter(|(number, _)| **number != seat.number);
        let all = others.clone().map(|(number, (about, _))| (*number, about.clone()));
        let welcome = Tells::Welcome {
            me: seat.number,
            house: house(machine),
            tallies: self.known.tallies,
            players: all.chain(own).collect(),
        };
        let mut tells = vec![welcome];
        tells.extend(players.iter().map(|(number, (_, standing))| Tells::Standing {
            number: *number,
            standing: *standing,
        }));
        // If the machine has begun another one meanwhile, everybody is told of that at the end of this step.
        let is_told = self.known.begun == machine.missions_begun();
        tells.extend(self.known.mission(machine).filter(|_| is_told));
        self.guests[at].gold = None;
        for tells in tells {
            self.tell(now, at, &tells);
        }
    }

    fn say(
        &mut self,
        now: Instant,
        machine: &mut Machine,
        from: i64,
        text: &str,
        is_for_team: bool,
    ) {
        let text = clean(text, MOST_SAID);
        let Some(player) = machine.online.player(from).filter(|own| !own.is_muted) else { return };
        let team = player.team;
        let heard =
            if text.is_empty() { None } else { machine.hear_chat(from, &text, is_for_team) };
        let Some(text) = heard.map(|text| clean(&text, MOST_SAID)) else { return };
        let hears = |guest: &Guest| {
            let own = guest.seat.and_then(|seat| machine.online.player(seat.number));
            own.is_some_and(|own| !is_for_team || own.team == team)
        };
        self.notes.push(Note::Said { number: from, text: text.clone(), is_for_team });
        let tells = written(&Tells::Said { from, text, is_for_team });
        self.send_all(now, &tells, hears);
    }

    pub(crate) fn hear_steps(&mut self, now: Instant, peer: PeerId, bytes: &[u8]) {
        let Some(at) = self.find(peer) else { return };
        let count = self.known.count;
        let guest = &mut self.guests[at];
        // Packets that are too many are lost, as they may be.
        let fits = guest.bytes.spend(now, bytes.len() as f64);
        let steers = read::<Steers>(bytes).filter(|steers| steers.count == count && fits);
        if let Some(steers) = steers.filter(|_| guest.stage == Stage::Plays) {
            debug_assert!(steers.steps.len() <= MOST_STEPS);
            guest.view.confirm(steers.newest, steers.before);
            guest.steps.add(steers.first, &steers.steps);
        }
    }

    fn tell(&mut self, now: Instant, at: usize, tells: &Tells) {
        if let Some(peer) = self.guests[at].peer {
            self.link.send(now, peer, Channel::Game, &written(tells));
        }
    }

    /// Sends the same to all of these who have said who they are.
    fn send_all(&mut self, now: Instant, bytes: &[u8], to: impl Fn(&Guest) -> bool) {
        for guest in self.guests.iter().filter(|guest| guest.seat.is_some() && to(guest)) {
            if let Some(peer) = guest.peer {
                self.link.send(now, peer, Channel::Game, bytes);
            }
        }
    }

    /// The second half of a step, when everything in it has happened: tells the guests.
    pub fn after(&mut self, now: Instant, machine: &mut Machine) {
        self.tick += 1;
        self.begin(now, machine);
        self.tell_players(now, machine);
        let struck = machine.take_struck();
        if let Some(mission) = &machine.mission {
            let mut tells = self.news(machine, mission);
            tells.extend(struck.into_iter().map(|struck| Tells::Struck { struck }));
            tells.extend(self.changes(mission));
            tells.extend(self.changed_things(mission));
            let clock = (!tells.is_empty()).then_some(Tells::Now { tick: self.tick });
            for tells in clock.into_iter().chain(tells) {
                self.send_all(now, &written(&tells), |guest| guest.stage == Stage::Plays);
            }
        }
        self.let_in(now, machine);
        for mail in machine.online.take_mail() {
            let To::Player(number) = mail.to else { continue };
            let tells = written(&Tells::Letter { letter: mail.into() });
            self.send_all(now, &tells, |guest| guest.seat.is_some_and(|s| s.number == number));
        }
        while let Some(Chat { to, from, text, is_for_team }) = machine.online.chat.pop_front() {
            let from = match machine.online.is_server_itself(from) {
                true => OF_SERVER,
                // Whoever has gone says nothing any more.
                false if machine.online.player(from).is_none() => continue,
                false => from,
            };
            let tells = written(&Tells::Said { from, text, is_for_team });
            self.send_all(now, &tells, |guest| guest.seat.is_some_and(|s| s.number == to));
        }
        self.show(machine);
        if let Some(kept) = self.book.as_mut().map(|book| book.keep_bans(&machine.online.banned)) {
            self.keep(kept);
        }
        self.link.step(now);
    }

    /// Tells everybody if another mission has begun.
    fn begin(&mut self, now: Instant, machine: &Machine) {
        let begun = machine.missions_begun();
        if self.known.begun == begun || machine.mission.is_none() {
            return;
        }
        let known = &mut self.known;
        known.begun = begun;
        known.count += 1;
        (known.there, known.status, known.gear, known.ways) = Default::default();
        known.things = objects(machine);
        known.shots = 0.0;
        for guest in self.guests.iter_mut().filter(|guest| guest.seat.is_some()) {
            (guest.stage, guest.since) = (Stage::Loads, now);
            guest.early.clear();
        }
        if let Some(mission) = self.known.mission(machine) {
            self.send_all(now, &written(&mission), |_| true);
        }
    }

    /// Tells what has changed about players, teams and the server.
    fn tell_players(&mut self, now: Instant, machine: &mut Machine) {
        if self.tick.is_multiple_of(60) {
            for guest in &self.guests {
                let delay = guest.peer.and_then(|peer| self.link.delay(peer));
                let player = guest.seat.and_then(|seat| machine.online.player_mut(seat.number));
                if let (Some(delay), Some(player)) = (delay, player) {
                    player.ping = delay.as_millis() as i64;
                }
            }
        }
        let mut tells = vec![];
        let mut here = BTreeMap::new();
        let mut next = machine.online.player_from(0);
        while let Some(number) = next {
            if let Some(player) = machine.online.player(number) {
                let standing = Standing {
                    team: player.team,
                    troop: player.troop,
                    agent: player.agent,
                    score: player.score,
                    kills: player.kills,
                    deaths: player.deaths,
                    ping: player.ping,
                    is_muted: player.is_muted,
                    is_busy: player.is_busy,
                };
                let about = About::of(&player.about);
                let before = self.known.players.remove(&number);
                if before.as_ref().is_none_or(|(old, _)| *old != about) {
                    tells.push(Tells::Player { number, about: about.clone() });
                }
                if before.is_none_or(|(_, old)| old != standing) {
                    tells.push(Tells::Standing { number, standing });
                }
                here.insert(number, (about, standing));
            }
            next = machine.online.player_from(number + 1);
        }
        let gone = std::mem::replace(&mut self.known.players, here);
        tells.extend(gone.into_keys().map(|number| Tells::Left { number }));
        if self.known.tallies != machine.online.tallies {
            self.known.tallies = machine.online.tallies;
            tells.push(Tells::Tallies { tallies: self.known.tallies });
        }
        let house = house(machine);
        if self.known.house != house {
            self.known.house = house.clone();
            tells.push(Tells::House { house });
        }
        for tells in tells {
            self.send_all(now, &written(&tells), |_| true);
        }
        for at in 0..self.guests.len() {
            let player = self.guests[at].seat.and_then(|seat| machine.online.player(seat.number));
            let gold = player.map(|player| player.gold);
            if let Some(gold) = gold.filter(|gold| self.guests[at].gold != Some(*gold)) {
                self.guests[at].gold = Some(gold);
                self.tell(now, at, &Tells::Gold { gold });
            }
        }
    }

    /// What has become of the things in the scene.
    fn changed_things(&mut self, mission: &Mission) -> Vec<Tells> {
        let (known, mut tells) = (&mut self.known.things, vec![]);
        for (id, thing) in mission.things.iter() {
            let news = Object::news(thing);
            // One that flies is put right again and again, in case it has bounced off somebody.
            let is_due = flies(thing) && self.tick.is_multiple_of(10);
            if known.get(id) == Some(&news) && !is_due {
                continue;
            }
            tells.push(Tells::Thing { id, thing: Object::of(thing, mission.time) });
            match known.get_mut(id) {
                Some(known) => *known = news,
                None => known.push(news),
            }
        }
        tells
    }

    /// Those who have come since the last step.
    fn news(&mut self, machine: &Machine, mission: &Mission) -> Vec<Tells> {
        let agents = &mission.agents;
        let first = self.known.there.len();
        let new: Vec<_> = (first..agents.len()).filter(|id| agents.there[*id]).collect();
        let come = new.chunks(TOGETHER).map(|ids| {
            let all = ids.iter().map(|id| whole(machine, mission, *id)).collect();
            Tells::Come { all }
        });
        let come: Vec<_> = come.collect();
        for guest in self.guests.iter_mut().filter(|guest| guest.stage == Stage::Plays) {
            guest.view.seen.resize(agents.len(), Seen::default());
            for id in &new {
                let row = Row::of(agents, *id);
                guest.view.seen[*id] = Seen { has: row, ..Seen::default() };
            }
        }
        for id in first..agents.len() {
            self.known.there.push(agents.there[id]);
            self.known.status.push(agents.lives[id].status);
            self.known.gear.push(agents.gear[id]);
            self.known.ways.push(Ways::of(mission, id));
        }
        come
    }

    /// What has changed about those who are there, and what flies since the last step.
    fn changes(&mut self, mission: &Mission) -> Vec<Tells> {
        let (agents, known, mut tells) = (&mission.agents, &mut self.known, vec![]);
        let mut gone = vec![];
        for id in 0..agents.len() {
            if known.there[id] && !agents.there[id] {
                known.there[id] = false;
                gone.push(id);
            }
            if !known.there[id] {
                continue;
            }
            // Whoever has fallen from a blow has fallen already when this comes.
            let status = agents.lives[id].status;
            if std::mem::replace(&mut known.status[id], status) != status {
                tells.push(Tells::End { id, status });
            }
            if known.gear[id] != agents.gear[id] {
                known.gear[id] = agents.gear[id];
                tells.push(Tells::Gear { id, gear: agents.gear[id] });
            }
            let ways = Ways::of(mission, id);
            if known.ways[id] != ways {
                known.ways[id] = ways.clone();
                tells.push(Tells::Ways { id, ways });
            }
        }
        if !gone.is_empty() {
            tells.push(Tells::Go { all: gone });
        }
        let new = mission.missiles.iter().filter(|missile| missile.born > known.shots);
        tells.extend(new.map(|missile| {
            let (by, weapon, item) = (missile.by, missile.weapon, missile.item);
            let shot = Shot { by, weapon, item, at: missile.at, flies: missile.flies };
            Tells::Shot { shot }
        }));
        known.shots = mission.time;
        tells
    }

    /// Tells those who have loaded the mission who is there, and tells the module of new players.
    fn let_in(&mut self, now: Instant, machine: &mut Machine) {
        for at in 0..self.guests.len() {
            if self.guests[at].stage != Stage::Ready {
                continue;
            }
            let Some(mission) = &machine.mission else { return };
            let agents = &mission.agents;
            let rows = (0..agents.len()).map(|id| Row::of(agents, id));
            let seen = rows.map(|row| Seen { has: row, ..Seen::default() }).collect();
            let there: Vec<_> = agents.iter().collect();
            let come = there.chunks(TOGETHER).map(|ids| Tells::Come {
                all: ids.iter().map(|id| whole(machine, mission, *id)).collect(),
            });
            let come: Vec<_> = come.collect();
            let apart = mission.things.iter().filter(|(_, thing)| thing.is_apart());
            let things: Vec<_> = apart
                .map(|(id, thing)| Tells::Thing { id, thing: Object::of(thing, mission.time) })
                .collect();
            for tells in [Tells::Now { tick: self.tick }].into_iter().chain(come).chain(things) {
                self.tell(now, at, &tells);
            }
            let guest = &mut self.guests[at];
            guest.stage = Stage::Plays;
            guest.view = View { seen, ..View::default() };
            guest.steps = Steps::default();
            if let Some(seat) = guest.seat.filter(|_| !guest.is_known) {
                guest.is_known = true;
                machine.tell_joined(seat);
            }
            let (seat, early) = (self.guests[at].seat, std::mem::take(&mut self.guests[at].early));
            for letter in early {
                seat.map(|seat| machine.online.arrive(seat, letter.mail()));
            }
        }
    }

    /// Shows each guest those who move, the most important ones first.
    fn show(&mut self, machine: &Machine) {
        let Some(mission) = &machine.mission else { return };
        let agents = &mission.agents;
        let rows: Vec<_> = (0..agents.len()).map(|id| Row::of(agents, id)).collect();
        for (at, guest) in self.guests.iter_mut().enumerate() {
            // In each step it is the turn of every other one.
            let is_next = (self.tick as usize + at).is_multiple_of(2);
            let Some(peer) = guest.peer.filter(|_| is_next && guest.stage == Stage::Plays) else {
                continue;
            };
            // What has not left yet would only come later if there were more of it.
            if !self.link.is_clear(peer) {
                continue;
            }
            let own = guest.seat.and_then(|seat| machine.online.player(seat.number));
            let own = own.and_then(|own| agents.find(own.agent?));
            let here = own.map(|own| agents.frame(own).at);
            let mine = [own, own.map(|own| agents.carrier(own))];
            let mut order = vec![];
            for (id, seen) in guest.view.seen.iter_mut().enumerate() {
                if !agents.there[id] {
                    continue;
                }
                let groups = rows[id].differs(&seen.has) | seen.open;
                if groups == 0 {
                    seen.waits = 0.0;
                    continue;
                }
                let far = here.map_or(0.0, |here| agents.frame(id).at.distance(here));
                seen.waits += match far {
                    _ if mine.contains(&Some(id)) => 1000.0,
                    ..20.0 => 4.0,
                    20.0..60.0 => 2.0,
                    _ => 1.0,
                };
                order.push((id, groups));
            }
            order.sort_by(|a, b| guest.view.seen[b.0].waits.total_cmp(&guest.view.seen[a.0].waits));
            let mut order = order.into_iter().peekable();
            for packet in 0..self.rules.packets {
                if packet > 0 && order.peek().is_none() {
                    break;
                }
                let room = self.link.room(peer);
                guest.view.number += 1;
                let number = guest.view.number;
                let head = Head {
                    count: self.known.count,
                    tick: self.tick,
                    number,
                    done: guest.steps.done,
                };
                let (mut bytes, mut told) = (written(&head), vec![]);
                while let Some((id, groups)) = order.peek().copied() {
                    let length = bytes.len();
                    id.put(&mut bytes);
                    rows[id].put_groups(groups, &mut bytes);
                    if bytes.len() > room {
                        bytes.truncate(length);
                        break;
                    }
                    order.next();
                    let seen = &mut guest.view.seen[id];
                    (seen.waits, seen.open) = (0.0, seen.open | groups);
                    told.push(Told { id, row: rows[id], groups });
                }
                self.link.toss(peer, bytes);
                guest.view.flying.push_back((number, told));
                while guest.view.flying.len() > MOST_IN_FLIGHT {
                    guest.view.flying.pop_front();
                }
            }
        }
    }

    /// How many are here, with those who are away for a moment.
    pub fn guests(&self) -> usize {
        self.guests.iter().filter(|guest| guest.seat.is_some()).count()
    }
}
