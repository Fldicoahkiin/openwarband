//! A game that several people play: who they are, what the server has set, and the messages that scripts send.
//!
//! Nothing here knows of a network. Whoever connects people says who comes and goes, takes the messages for
//! others and hands in theirs. Somebody who plays alone has no server and no players, and every operation
//! answers accordingly.

use crate::{
    battle::Comes,
    faces::{self, Face},
    idle,
    letters::{MOST_PARTS, MailPart},
    machine::{Does, Given, MOST_NAME, Machine},
    shown::or,
    state::Kind,
    teams::look_at_all,
    text::{MOST_TEXT, within},
    triggers::Place,
};
use openwarband_mission::{Draw, Gear, Item, ItemKind, Kind as Being, TEAMS, Thing};
use openwarband_words::say;
use std::collections::{BTreeMap, VecDeque};

/// Events of a mission, by `header_triggers.py`.
const PLAYER_JOINED: i64 = -15;
pub(crate) const MISSION_ENDS: i64 = -16;
const PLAYER_LEAVES: i64 = -29;

/// So many players there can be, as in WSE2. `get_max_players` always gives this number.
pub const MOST_PLAYERS: i64 = 250;

/// Messages that wait, and the bytes of their texts.
const MOST_MAIL: usize = 1 << 14;
const MOST_MAIL_BYTES: usize = 1 << 24;

const MOST_BANS: usize = 1 << 14;

/// The number of whoever plays at the server.
const OWN_PLAYER: i64 = 0;

const MOST_CHAT: usize = 256;

/// Scenes that are played one after the other.
const MOST_ROTATION: usize = 1024;

/// Numbers in one message from somewhere else, and bytes of a name or an identity.
const MOST_VALUES: usize = 64;
const LONGEST_NAME: usize = 256;

/// Entry points of each of the two teams.
const ENTRIES: i64 = 32;

/// `multi_team_unassigned` in `header_common.py`.
const NO_TEAM: i64 = 3;

/// The options of `aco_` in the additions of WSE2 to `header_common.py`.
const CHEAT_OPTIONS: [std::ops::RangeInclusive<i64>; 9] =
    [0..=4, 10..=12, 20..=24, 30..=33, 40..=42, 50..=53, 60..=67, 70..=77, 80..=86];

/// The least and the most of one of them.
fn limits_of(option: i64) -> [i64; 2] {
    match option {
        0 => [0, 2],
        3 | 4 => [0, i64::MAX],
        12 | 23 | 32 | 65 | 67 | 75 | 77 => [1, i64::MAX],
        33 | 41 | 61 | 71 | 83 => [1, 64],
        _ => [i64::MIN, i64::MAX],
    }
}

/// Places for things: four at hand, four for clothes, the horse, and food.
const PLACES: usize = 10;
/// Props that count for where players come in, and the metres around them in which they keep others away.
const EFFECTORS: usize = 20;
const KEEPS_AWAY: f32 = 130.0;

/// What this copy of the game is in a game that several people play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// Nobody else plays.
    #[default]
    Alone,
    /// It is the server, and somebody plays at it.
    Host,
    /// It is the server and nothing else.
    Dedicated,
    /// It plays on a server that is somewhere else.
    Guest,
}

/// Somebody who comes into the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Newcomer {
    pub name: String,
    /// What stays the same whatever he calls himself, such as the number of his account or his address. Bans go
    /// by it, and without one he cannot be banned.
    pub identity: String,
    /// The number that stands for his identity in scripts, if whoever connects people keeps a list of them. Otherwise
    /// it is worked out from the identity, and somebody else may happen to have the same one.
    pub unique: Option<i64>,
    /// Where he plays, such as an IP address.
    pub address: String,
    /// The number of his skin: 0 for a man and 1 for a woman in Native.
    pub gender: i64,
    pub banner: i64,
    pub face: Face,
    pub is_admin: bool,
}

/// A player and the time that he has come in. Somebody else may have his number later, but never this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seat {
    pub number: i64,
    ticket: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub about: Newcomer,
    ticket: u64,
    pub team: i64,
    pub troop: i64,
    pub agent: Option<i64>,
    pub gold: i64,
    pub score: i64,
    pub kills: i64,
    pub deaths: i64,
    pub ping: i64,
    /// The party that he leads on a map that several people share, or -1.
    pub party: i64,
    pub is_muted: bool,
    /// A menu or something like it is open in front of him.
    pub is_busy: bool,
    /// What he will have the next time he spawns, by its place.
    pub spawn_items: [Option<i64>; PLACES],
    /// Which of his things he has found on the ground.
    pub picked_up: [bool; PLACES],
}

impl Player {
    pub(crate) fn new(mut about: Newcomer, ticket: u64) -> Self {
        for text in [&mut about.name, &mut about.identity, &mut about.address] {
            text.truncate(within(text, LONGEST_NAME).len());
        }
        Self {
            about,
            ticket,
            team: NO_TEAM,
            troop: -1,
            agent: None,
            gold: 0,
            score: 0,
            kills: 0,
            deaths: 0,
            ping: 0,
            party: -1,
            is_muted: false,
            is_busy: false,
            spawn_items: [None; PLACES],
            picked_up: [false; PLACES],
        }
    }
}

/// What the operations `server_get_…` and `server_set_…` are about, if it is a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Setting {
    AntiCheat,
    CombatSpeed,
    FriendlyFire,
    MeleeFriendlyFire,
    /// Hundredths of the damage that whoever hits a friend takes himself, and that the friend takes.
    DamageToSelf,
    DamageToFriend,
    /// What the dead see: anything, any player, their team, or what their team sees.
    Ghosts,
    /// 1 if the mouse says in which direction somebody blocks.
    BlockDirection,
    Listed,
    MayRename,
    MayChangeGame,
    HorseFriendlyFire,
    Crosshair,
}

/// What each setting is at first, and its limits. The first values are guesses.
const SETTINGS: [(i64, [i64; 2]); 13] = [
    (0, [0, 1]),
    (2, [0, 4]),
    (0, [0, 1]),
    (0, [0, 1]),
    (0, [0, 100]),
    (50, [0, 100]),
    (0, [0, 3]),
    (1, [0, 1]),
    (0, [0, 1]),
    (1, [0, 1]),
    (1, [0, 1]),
    (0, [0, 1]),
    (1, [0, 1]),
];

/// What the server says about itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Hosting {
    pub name: String,
    pub password: String,
    /// The passwords of those who may lead the server, who have places of their own, and of programs that lead it
    /// from elsewhere.
    pub admin_password: String,
    pub private_password: String,
    pub remote_password: String,
    pub welcome: String,
    /// The scenes that are played one after the other, and which of them is played now.
    pub rotation: Vec<i64>,
    pub rotation_at: usize,
    /// Whether the dead may not move the camera, see only their team, see with the eyes of others, and see only
    /// players. Nothing if [`Setting::Ghosts`] counts.
    pub ghosts: Option<[bool; 4]>,
    /// By `aco_` in `header_common_addon.py`.
    pub anti_cheat: BTreeMap<i64, i64>,
    /// What a guest was told when he came in.
    pub at_connect: Vec<i64>,
    pub most_players: i64,
    /// The same with the places that are only for those with a password of their own.
    pub most_private: i64,
    settings: [i64; SETTINGS.len()],
}

impl Default for Hosting {
    fn default() -> Self {
        Self {
            name: String::new(),
            password: String::new(),
            admin_password: String::new(),
            private_password: String::new(),
            remote_password: String::new(),
            welcome: String::new(),
            rotation: vec![],
            rotation_at: 0,
            ghosts: None,
            anti_cheat: BTreeMap::new(),
            at_connect: vec![],
            most_players: MOST_PLAYERS,
            most_private: MOST_PLAYERS,
            settings: SETTINGS.map(|(first, _)| first),
        }
    }
}

impl Hosting {
    pub fn setting(&self, setting: Setting) -> i64 {
        self.settings[setting as usize]
    }

    /// All of them, in the order of [`Setting`].
    pub fn settings(&self) -> &[i64] {
        &self.settings
    }

    /// Takes on all of them. What is too much or missing counts for nothing.
    pub fn take_settings(&mut self, values: &[i64]) {
        for ((own, value), (_, [least, most])) in self.settings.iter_mut().zip(values).zip(SETTINGS)
        {
            *own = (*value).clamp(least, most);
        }
    }

    pub fn set(&mut self, setting: Setting, value: i64) {
        let [least, most] = SETTINGS[setting as usize].1;
        // One of several ways stays what it is if a number stands for none of them.
        let is_way =
            matches!(setting, Setting::CombatSpeed | Setting::Ghosts | Setting::BlockDirection);
        if !is_way || (least..=most).contains(&value) {
            self.settings[setting as usize] = value.clamp(least, most);
        }
    }
}

/// What a team has come to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub score: i64,
    pub faction: i64,
    /// Of those whom no player leads.
    pub bot_kills: i64,
    pub bot_deaths: i64,
}

/// Something that a player has written to others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    pub to: i64,
    pub from: i64,
    pub text: String,
    /// Only his team reads it.
    pub is_for_team: bool,
}

/// Whom a message is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Server,
    Player(i64),
}

/// A message between scripts on different machines. The module decides what the kinds mean.
#[derive(Clone, Debug, PartialEq)]
pub struct Mail {
    pub to: To,
    pub kind: i64,
    pub values: Vec<i64>,
    /// It is in `s0` when the message arrives.
    pub text: Option<String>,
    /// What `multiplayer_cur_message_…` reads. `wse_multiplayer_message_received` gets a message that has been put
    /// together so, and `game_receive_network_message` every other one.
    pub parts: Option<Vec<MailPart>>,
}

impl Mail {
    /// What somebody else has sent can be of any size.
    pub fn cut(mut self) -> Self {
        self.values.truncate(MOST_VALUES);
        if let Some(text) = &mut self.text {
            text.truncate(within(text, MOST_TEXT).len());
            text.shrink_to_fit();
        }
        self.parts = self.parts.map(|mut parts| {
            parts.truncate(MOST_PARTS);
            parts.into_iter().map(MailPart::cut).collect()
        });
        self
    }

    /// What it takes in memory.
    pub fn bytes(&self) -> usize {
        let text = self.text.as_ref().map_or(0, String::len);
        let parts: usize = self.parts.iter().flatten().map(MailPart::bytes).sum();
        size_of::<Self>() + self.values.len() * size_of::<i64>() + text + parts
    }
}

/// Somebody who may not come back.
#[derive(Clone, Debug, PartialEq)]
pub struct Ban {
    pub identity: String,
    pub name: String,
    /// Only until the server ends.
    pub is_short: bool,
    /// When it ends before that, in milliseconds of the clock of the game.
    pub ends: Option<f64>,
    /// The player who has banned him.
    pub by: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Online {
    pub role: Role,
    /// The number of whoever plays here.
    pub me: Option<i64>,
    pub hosting: Hosting,
    pub tallies: [Tally; TEAMS],
    pub banned: Vec<Ban>,
    /// What scripts let players write. Whoever connects people takes it, and shows what is for himself.
    pub chat: VecDeque<Chat>,
    /// A script wants to go to a server: its address and password.
    pub wants: Option<[String; 2]>,
    /// Names that others see instead of the real ones, by the numbers of `player_get_unique_id`.
    pseudonyms: BTreeMap<i64, String>,
    /// Somebody about whom a script has kept what a ban needs: identity and name.
    remembered: Option<[String; 2]>,
    players: Vec<Option<Player>>,
    /// Props that count for where players come in. They stay from one mission to the next.
    effectors: [Option<i64>; EFFECTORS],
    /// The module knows that the player at the server itself is there.
    has_joined: bool,
    /// The ticket of whoever came last.
    last_ticket: u64,
    /// Who has sent what to this machine, and what goes to others.
    arrived: VecDeque<(i64, Mail)>,
    leaving: VecDeque<Mail>,
    /// Bytes of both.
    bytes: usize,
}

impl Online {
    pub fn is_server(&self) -> bool {
        matches!(self.role, Role::Host | Role::Dedicated)
    }

    pub fn player(&self, number: i64) -> Option<&Player> {
        self.players.get(usize::try_from(number).ok()?)?.as_ref()
    }

    pub fn player_mut(&mut self, number: i64) -> Option<&mut Player> {
        self.players.get_mut(usize::try_from(number).ok()?)?.as_mut()
    }

    /// All who are there.
    pub(crate) fn players(&mut self) -> impl Iterator<Item = &mut Player> {
        self.players.iter_mut().flatten()
    }

    /// The number of the player who leads a party on a map that several people share.
    pub(crate) fn leader_of(&self, party: i64) -> Option<i64> {
        let leads = |player: &Option<Player>| player.as_ref().is_some_and(|own| own.party == party);
        self.players.iter().position(leads).map(|number| number as i64)
    }

    /// The scenes that a server plays in turn. Only one that nobody plays at has them.
    fn rotation(&mut self) -> Option<&mut Hosting> {
        (self.role == Role::Dedicated).then_some(&mut self.hosting)
    }

    /// Whether this number stands for the server itself, and not for a player: that of its own player, if nobody plays
    /// at it.
    pub fn is_server_itself(&self, number: i64) -> bool {
        number == OWN_PLAYER && self.player(number).is_none()
    }

    /// Whether whoever has got this seat still sits there.
    pub fn has(&self, seat: Seat) -> bool {
        self.player(seat.number).is_some_and(|player| player.ticket == seat.ticket)
    }

    /// Puts a player at this number, or nobody. The answer is how many numbers there are now, or nothing if that
    /// one cannot be.
    pub(crate) fn put(&mut self, number: i64, player: Option<Player>) -> Option<usize> {
        let at = usize::try_from(number).ok().filter(|at| *at < MOST_PLAYERS as usize)?;
        if at >= self.players.len() {
            self.players.resize(at + 1, None);
        }
        self.players[at] = player;
        Some(self.players.len())
    }

    /// Gives somebody a seat, unless he is banned or all are taken. With it comes how many numbers there are.
    pub(crate) fn seat(&mut self, who: Newcomer, now: f64) -> Option<(Seat, usize)> {
        let free = (1..self.players.len()).find(|at| self.players[*at].is_none());
        let at = free.unwrap_or(self.players.len().max(1));
        let identity = within(&who.identity, LONGEST_NAME);
        let is_full = at as i64 >= self.hosting.most_players;
        if !self.is_server() || is_full || self.is_banned(identity, now) {
            return None;
        }
        self.last_ticket += 1;
        let seat = Seat { number: at as i64, ticket: self.last_ticket };
        let count = self.put(seat.number, Some(Player::new(who, seat.ticket)))?;
        Some((seat, count))
    }

    /// The first player from this number on.
    pub fn player_from(&self, number: i64) -> Option<i64> {
        (number.max(0)..self.players.len() as i64).find(|number| self.player(*number).is_some())
    }

    /// The player who leads an agent.
    pub fn leads(&self, agent: i64) -> Option<i64> {
        let leads = |player: &Option<Player>| {
            player.as_ref().is_some_and(|player| player.agent == Some(agent))
        };
        self.players.iter().position(leads).map(|at| at as i64)
    }

    /// Takes the messages for others, in their order.
    pub fn take_mail(&mut self) -> Vec<Mail> {
        let mail: Vec<_> = self.leaving.drain(..).collect();
        self.bytes -= mail.iter().map(Mail::bytes).sum::<usize>();
        mail
    }

    fn has_room(&mut self, mail: &Mail) -> bool {
        let bytes = self.bytes + mail.bytes();
        let fits = bytes <= MOST_MAIL_BYTES && self.arrived.len() + self.leaving.len() < MOST_MAIL;
        self.bytes = if fits { bytes } else { self.bytes };
        fits
    }

    /// A message that a player has sent from another machine. It is refused if he is not there any more, or if too
    /// many wait already.
    pub fn arrive(&mut self, from: Seat, mail: Mail) -> bool {
        self.has(from) && self.is_server() && self.keep(from.number, mail.cut())
    }

    /// A message from the server, for a guest.
    pub fn arrive_from_server(&mut self, mail: Mail) -> bool {
        self.role == Role::Guest && self.keep(0, mail.cut())
    }

    fn keep(&mut self, from: i64, mail: Mail) -> bool {
        let fits = self.has_room(&mail);
        if fits {
            self.arrived.push_back((from, mail));
        }
        fits
    }

    /// Forgets what somebody has sent and what was meant for him, so that the next one with his number does not
    /// get it.
    fn forget(&mut self, player: i64) {
        self.arrived.retain(|(from, _)| *from != player);
        self.leaving.retain(|mail| mail.to != To::Player(player));
        self.chat.retain(|chat| chat.from != player && chat.to != player);
        let arrived = self.arrived.iter().map(|(_, mail)| mail);
        self.bytes = arrived.chain(&self.leaving).map(Mail::bytes).sum();
    }

    fn is_banned(&self, identity: &str, now: f64) -> bool {
        let counts = |ban: &&Ban| ban.ends.is_none_or(|ends| ends > now);
        let mut bans = self.banned.iter().filter(counts);
        !identity.is_empty() && bans.any(|ban| ban.identity == identity)
    }

    /// What stays when a game ends: what the server is set to, and the bans that are for ever.
    pub(crate) fn lasting(&mut self) -> Self {
        let mut banned = std::mem::take(&mut self.banned);
        banned.retain(|ban| !ban.is_short);
        let (hosting, last_ticket) = (std::mem::take(&mut self.hosting), self.last_ticket);
        let pseudonyms = std::mem::take(&mut self.pseudonyms);
        Self { hosting, banned, last_ticket, pseudonyms, ..Self::default() }
    }

    fn ban(&mut self, ban: Ban) {
        if self.banned.len() < MOST_BANS && !self.banned.contains(&ban) {
            self.banned.push(ban);
        }
    }
}

impl Machine {
    /// The player that a value names. If there is none, that is written down.
    fn known_player(&mut self, given: Given, at: usize) -> Option<i64> {
        let player = self.get(given, at);
        let is_there = self.online.player(player).is_some();
        if !is_there {
            self.wrong(say!("there is no player {player}", "没有编号是 {player} 的玩家"));
        }
        is_there.then_some(player)
    }

    /// Whether this is the server and the first value names a player.
    fn leads(&mut self, given: Given) -> bool {
        self.online.is_server() && self.known_player(given, 0).is_some()
    }

    /// Opens a game for several people on this machine. Whoever plays at it is player 0. Without anybody, that
    /// number stays free, because modules mean the server by it.
    pub fn host(&mut self, player: Option<Newcomer>) {
        let role = if player.is_some() { Role::Host } else { Role::Dedicated };
        let me = player.as_ref().map(|_| 0);
        self.idle(if player.is_some() { &idle::FOR_PLAYERS } else { &idle::ON_SERVERS });
        self.online = Online { role, me, ..self.online.lasting() };
        self.online.players.push(player.map(|player| Player::new(player, 0)));
        self.state.slots_mut(Kind::Player).begin(0, 1);
    }

    /// Somebody comes in. The answer is his seat, or nothing if there is no place for him or he is banned.
    pub fn join(&mut self, who: Newcomer) -> Option<Seat> {
        let seat = self.seat(who)?;
        self.tell_joined(seat);
        Some(seat)
    }

    /// Tells the module once that whoever plays at the server has joined as well.
    pub(crate) fn join_host(&mut self, place: Place) {
        if self.online.role == Role::Host
            && let Some(me) = self.online.me
            && !std::mem::replace(&mut self.online.has_joined, true)
        {
            self.event(place, PLAYER_JOINED, &[me]);
        }
    }

    /// Tells the module that somebody with a seat is there now.
    pub fn tell_joined(&mut self, seat: Seat) {
        if self.online.has(seat) {
            self.tell_of_player(PLAYER_JOINED, seat.number);
        }
    }

    /// Somebody leaves. The module hears of it while he is still there.
    pub fn drop_player(&mut self, player: i64) {
        if self.online.player(player).is_none() || self.online.me == Some(player) {
            return;
        }
        self.tell_of_player(PLAYER_LEAVES, player);
        // Nobody else gets his agent.
        let agent = self.online.player(player).and_then(|player| player.agent);
        if let Some(agent) = agent.and_then(|agent| usize::try_from(agent).ok()) {
            self.take_away(agent);
        }
        let at = usize::try_from(player).ok();
        if let Some(place) = at.and_then(|at| self.online.players.get_mut(at)) {
            *place = None;
        }
        self.online.forget(player);
    }

    /// Ends the game among several people. What the server has set stays, and so do the bans that are for ever.
    pub fn close(&mut self) {
        self.idle(&idle::FOR_PLAYERS);
        self.online = self.online.lasting();
    }

    fn tell_of_player(&mut self, event: i64, player: i64) {
        if let Some(mission) = &self.mission {
            let place = Place::Mission(mission.template);
            self.event(place, event, &[player]);
        }
    }

    /// Hands the messages that have arrived to `game_receive_network_message`. What scripts send to themselves
    /// meanwhile has time until the next step.
    pub(crate) fn read_mail(&mut self) {
        for _ in 0..self.online.arrived.len() {
            let Some((from, mail)) = self.online.arrived.pop_front() else { return };
            self.online.bytes -= mail.bytes();
            if let Some(text) = mail.text {
                self.state.strings[0] = text;
            }
            if let Some(parts) = mail.parts {
                self.read_letter(from, mail.kind, parts);
                continue;
            }
            let Some(script) = self.program().named("game_receive_network_message") else {
                continue;
            };
            let values: Vec<_> = [from, mail.kind].into_iter().chain(mail.values).collect();
            self.run(script, &values);
        }
    }

    /// Whether something is open in front of a player that he has to look at.
    fn is_busy(&self, player: i64) -> bool {
        if self.online.me == Some(player) {
            return self.screens.screens().iter().any(|screen| !screen.read_only);
        }
        self.online.player(player).is_some_and(|player| player.is_busy)
    }

    /// Gives an agent to the player who leads it from now on.
    pub(crate) fn lead(&mut self, player: i64, agent: i64) {
        self.look(self.online.players.len());
        if self.online.player(player).is_none() {
            return;
        }
        let last = self.online.leads(agent).and_then(|last| self.online.player_mut(last));
        last.into_iter().for_each(|last| last.agent = None);
        if let Some(player) = self.online.player_mut(player) {
            player.agent = Some(agent).filter(|agent| *agent >= 0);
        }
        if self.online.me == Some(player)
            && let Some(mission) = &mut self.mission
        {
            mission.player = mission.agents.find(agent);
        }
    }

    /// The things that a player has asked for, and nothing else. The next time he has to ask anew.
    pub(crate) fn dress_player(&mut self, player: i64, kinds: &[ItemKind]) -> Option<Gear> {
        let player = self.online.player_mut(player)?;
        let mut gear = Gear::default();
        for (place, item) in gear.items.iter_mut().zip(std::mem::take(&mut player.spawn_items)) {
            let kind = item.and_then(|item| u32::try_from(item).ok());
            *place = kind.map(|kind| Item::new(kinds, kind, 0));
        }
        player.picked_up = [false; PLACES];
        Some(gear)
    }

    /// Sends the values from `first` on: what kind of message it is, and then numbers, a text, or the number of a
    /// message register.
    fn send_mail(&mut self, v: Given, to: To, first: usize, holds: Holds) -> bool {
        // Whoever plays alone has nobody to send it to.
        let is_mine = match (to, self.online.role) {
            (_, Role::Alone) => return true,
            (To::Server, role) => role != Role::Guest,
            // Nobody plays at a dedicated server, which is player 0 all the same.
            (To::Player(player), _) if self.online.is_server_itself(player) => return true,
            (To::Player(_), _) if self.known_player(v, 0).is_none() => return true,
            (To::Player(player), _) => self.online.me == Some(player),
        };
        let mut mail =
            Mail { to, kind: self.get(v, first), values: vec![], text: None, parts: None };
        match holds {
            Holds::Numbers => {
                mail.values = (first + 1..v.count).map(|at| self.get(v, at)).collect()
            }
            Holds::Text => mail.text = Some(self.text(v, first + 1)),
            Holds::Parts => {
                let Some(parts) = self.letter(v, first + 1).map(|own| own.parts.clone()) else {
                    return true;
                };
                if !(0..=255).contains(&mail.kind) {
                    return true;
                }
                // It arrives at once where it is sent to this machine.
                if is_mine {
                    self.spend(parts.iter().map(MailPart::bytes).sum());
                    self.read_letter(0, mail.kind, parts);
                    return true;
                }
                mail.parts = Some(parts);
            }
        }
        self.spend(mail.bytes());
        if !self.online.has_room(&mail) {
            return self.stop_for(say!(
                "{MOST_MAIL} messages wait to be sent, or they take too much memory",
                "等着发出的消息已有 {MOST_MAIL} 条，或者占的内存太多"
            ));
        }
        if is_mine {
            let from = if to == To::Server { self.online.me.unwrap_or(0) } else { 0 };
            self.online.arrived.push_back((from, mail));
        } else {
            self.online.leaving.push_back(mail);
        }
        true
    }

    /// Bans a player and lets him go.
    /// Throws somebody out, and does not let him in again: for ever, until the server ends, or until a moment of the
    /// clock of the game.
    pub fn ban(&mut self, number: i64, is_short: bool, ends: Option<f64>, by: Option<String>) {
        let about = self.online.player(number).map(|player| player.about.clone());
        if let Some(about) = about.filter(|_| self.online.me != Some(number)) {
            let (identity, name) = (about.identity, about.name);
            self.online.ban(Ban { identity, name, is_short, ends, by });
            self.drop_player(number);
        }
    }

    /// Where somebody of a team comes in: at the entry point that is farthest from the next enemy, and at any of
    /// them while there is none. This is a guess: how the original chooses is not known.
    fn spawn_point(&mut self, team: i64, all: bool) -> i64 {
        let side = team.clamp(0, 1);
        let range = if all { 0..ENTRIES * 2 } else { side * ENTRIES..(side + 1) * ENTRIES };
        let first = range.start;
        let Some(mission) = &self.mission else { return first };
        let real = |number: i64| {
            let entry = mission.entry(number).filter(|entry| !entry.generated)?;
            Some((number, entry.frame.at))
        };
        let mut entries: Vec<_> = range.filter_map(real).collect();
        if entries.is_empty() {
            return first;
        }
        // Those of the chosen props that are of the kind of a team draw its players to them, and the others keep them
        // away. Without a kind for either of the first two teams, none of them counts.
        let kind = |team: i64| match mission.draws.get(usize::try_from(team).ok()?)? {
            Some(Draw::Kind(kind)) => Some(*kind),
            _ => None,
        };
        let counts = kind(0).is_some() || kind(1).is_some();
        let chosen = self.online.effectors.iter().flatten().filter(|_| counts);
        let chosen = chosen.filter_map(|prop| mission.things.get(mission.things.find(*prop)?));
        let (draws, others): (Vec<_>, Vec<_>) =
            chosen.partition(|thing| Some(thing.kind) == kind(team));
        let places =
            |things: Vec<&Thing>| things.iter().map(|own| own.frame().at).collect::<Vec<_>>();
        let (draws, others) = (places(draws), places(others));
        let is_far = |at: glam::Vec3| others.iter().all(|other| other.distance(at) > KEEPS_AWAY);
        if entries.iter().any(|(_, at)| is_far(*at)) {
            entries.retain(|(_, at)| is_far(*at));
        }
        if !draws.is_empty() {
            let far = |at: glam::Vec3| {
                draws.iter().map(|draw| draw.distance(at)).min_by(f32::total_cmp).unwrap_or(0.0)
            };
            let nearest = entries.iter().min_by(|(_, a), (_, b)| far(*a).total_cmp(&far(*b)));
            let nearest = nearest.map_or(first, |(number, _)| *number);
            self.look(entries.len() * draws.len());
            return nearest;
        }
        let is_enemy = |id: &usize| {
            let agents = &mission.agents;
            let fights = agents.kinds[*id] == Being::Human && agents.is_alive(*id);
            fights && (all || i64::from(agents.sides[*id].team) != team)
        };
        let enemies = mission.agents.iter().filter(is_enemy);
        let enemies: Vec<_> = enemies.map(|id| mission.agents.frame(id).at).collect();
        self.look(entries.len() * enemies.len());
        if enemies.is_empty() {
            let drawn = self.state.random_between(0, entries.len() as i64);
            return entries.get(drawn as usize).map_or(first, |(number, _)| *number);
        }
        let far = |at: glam::Vec3| {
            enemies.iter().map(|enemy| enemy.distance(at)).min_by(f32::total_cmp).unwrap_or(0.0)
        };
        let best = entries.iter().max_by(|(_, a), (_, b)| far(*a).total_cmp(&far(*b)));
        best.map_or(first, |(number, _)| *number)
    }

    fn spawn_player(&mut self, number: i64, entry: i64) -> bool {
        let Some(player) = self.online.player(number) else { return true };
        let (troop, team) = (player.troop, i32::try_from(player.team).unwrap_or(-1));
        let Some(mission) = &self.mission else { return true };
        let at = mission.entry(entry).map_or(mission.spawns_at, |entry| entry.frame);
        self.bring(&Comes {
            troop,
            at,
            team,
            entry,
            dna: None,
            record: None,
            player: Some(number),
            party: -1,
            group: None,
        })
    }

    /// The things that the agent of a player has.
    fn gear_of(&self, player: i64) -> Option<[Option<Item>; PLACES]> {
        let agent = self.online.player(player)?.agent?;
        let mission = self.mission.as_ref()?;
        Some(mission.agents.gear[mission.agents.find(agent)?].items)
    }
}

/// What a message has in it.
enum Holds {
    Numbers,
    Text,
    Parts,
}

/// A number for an identity, the same one whenever somebody asks. An identity that is a number gives itself.
fn number_of(about: &Newcomer) -> i64 {
    let identity = &about.identity;
    let own = identity.parse::<i64>().ok().filter(|number| (1..1 << 31).contains(number));
    let mixed = identity.bytes().fold(0xcbf2_9ce4_8422_2325u64, |all, byte| {
        (all ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    about.unique.or(own).unwrap_or(((mixed >> 33) as i64).max(1))
}

/// The name that others see.
fn username(m: &Machine, player: i64, is_real: bool) -> String {
    let Some(player) = m.online.player(player) else { return String::new() };
    let other = m.online.pseudonyms.get(&number_of(&player.about));
    other.filter(|_| !is_real).unwrap_or(&player.about.name).clone()
}

/// Stores something about the player that the second value names, or this if there is none.
fn get(m: &mut Machine, v: Given, none: i64, of: impl FnOnce(&Player) -> i64) -> bool {
    let value = m.online.player(m.get(v, 1)).map_or(none, of);
    m.put(v, 0, value);
    true
}

/// The same for what WSE has added, which leaves the place alone if there is no such player and writes that down.
fn known(m: &mut Machine, v: Given, of: fn(&Player) -> i64) -> bool {
    let player = m.known_player(v, 1).and_then(|player| m.online.player(player));
    player.map(of).into_iter().for_each(|value| m.put(v, 0, value));
    true
}

/// Sets a password of the server. One that players could not write down is left out.
fn set_password(m: &mut Machine, v: Given, which: fn(&mut Hosting) -> &mut String) -> bool {
    let Some(text) = m.known_text(v, 0) else { return true };
    let fits = text.len() < 50 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if fits && m.online.role != Role::Alone {
        *which(&mut m.online.hosting) = text;
    }
    true
}

/// Changes something about the player that the first value names.
fn set(m: &mut Machine, v: Given, how: impl FnOnce(&mut Player, i64)) -> bool {
    let (player, value) = (m.get(v, 0), m.get(v, 1));
    if let Some(player) = m.online.player_mut(player) {
        how(player, value);
    }
    true
}

/// Lets a prop draw the players of a team, or none.
fn tell(m: &mut Machine, v: Given, setting: Setting) -> bool {
    m.put(v, 0, m.online.hosting.setting(setting));
    true
}

/// Sets it, if this is the server.
fn decide(m: &mut Machine, v: Given, setting: Setting) -> bool {
    !m.online.is_server() || choose(m, v, setting)
}

fn choose(m: &mut Machine, v: Given, setting: Setting) -> bool {
    m.online.hosting.set(setting, m.get(v, 0));
    true
}

fn tally(m: &mut Machine, v: Given, of: fn(&Tally) -> i64) -> bool {
    let team = usize::try_from(m.get(v, 1)).ok();
    let value = team.and_then(|team| m.online.tallies.get(team)).map_or(0, of);
    m.put(v, 0, value);
    true
}

fn set_tally(m: &mut Machine, v: Given, of: fn(&mut Tally) -> &mut i64) -> bool {
    let (team, value) = (usize::try_from(m.get(v, 0)).ok(), m.get(v, 1));
    if let Some(tally) = team.and_then(|team| m.online.tallies.get_mut(team)) {
        *of(tally) = value;
    }
    true
}

fn text(m: &mut Machine, v: Given, of: fn(&Hosting) -> &String) -> bool {
    let text = of(&m.online.hosting).clone();
    m.put_text(v, 0, text);
    true
}

fn place(value: i64) -> Option<usize> {
    usize::try_from(value).ok().filter(|place| *place < PLACES)
}

fn to_server(m: &mut Machine, v: Given) -> bool {
    m.send_mail(v, To::Server, 0, Holds::Numbers)
}

/// The first value names the player.
fn to_player(m: &mut Machine, v: Given) -> bool {
    m.send_mail(v, To::Player(m.get(v, 0)), 1, Holds::Numbers)
}

/// `try_for_players`. The server itself can be left out.
pub(crate) fn next_player(m: &mut Machine, v: Given, last: Option<i64>) -> Option<i64> {
    let first = i64::from(or(m, v, 1, 0) != 0);
    m.online.player_from(last.map_or(first, |last| last.saturating_add(1)))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("multiplayer_is_server", |m, _| m.online.is_server()),
    ("multiplayer_is_dedicated_server", |m, _| m.online.role == Role::Dedicated),
    ("get_max_players", |m, v| {
        m.put(v, 0, MOST_PLAYERS);
        true
    }),
    ("multiplayer_get_my_player", |m, v| {
        m.put(v, 0, m.online.me.unwrap_or(-1));
        true
    }),
    ("multiplayer_get_my_team", |m, v| {
        let me = m.online.me.and_then(|me| m.online.player(me));
        m.put(v, 0, me.map_or(NO_TEAM, |me| me.team));
        true
    }),
    ("multiplayer_get_my_troop", |m, v| {
        let me = m.online.me.and_then(|me| m.online.player(me));
        m.put(v, 0, me.map_or(-1, |me| me.troop));
        true
    }),
    ("multiplayer_send_message_to_server", to_server),
    ("multiplayer_send_int_to_server", to_server),
    ("multiplayer_send_2_int_to_server", to_server),
    ("multiplayer_send_3_int_to_server", to_server),
    ("multiplayer_send_4_int_to_server", to_server),
    ("multiplayer_send_string_to_server", |m, v| m.send_mail(v, To::Server, 0, Holds::Text)),
    ("multiplayer_send_message_to_player", to_player),
    ("multiplayer_send_int_to_player", to_player),
    ("multiplayer_send_2_int_to_player", to_player),
    ("multiplayer_send_3_int_to_player", to_player),
    ("multiplayer_send_4_int_to_player", to_player),
    ("multiplayer_send_string_to_player", |m, v| {
        m.send_mail(v, To::Player(m.get(v, 0)), 1, Holds::Text)
    }),
    ("multiplayer_find_spawn_point", |m, v| {
        look_at_all(m);
        let entry = m.spawn_point(m.get(v, 1), m.get(v, 2) != 0);
        m.put(v, 0, entry);
        true
    }),
    ("multiplayer_make_everyone_enemy", |m, _| {
        if let Some(mission) = &mut m.mission {
            let teams = 0..TEAMS as i64;
            for (one, other) in teams.clone().flat_map(|a| teams.clone().map(move |b| (a, b))) {
                mission.set_relation(one, other, -1);
            }
        }
        true
    }),
    ("set_spawn_effector_scene_prop_kind", |m, v| {
        let (team, kind) = (usize::try_from(m.get(v, 0)), m.get(v, 1));
        if let (Ok(team), Some(mission)) = (team, &mut m.mission)
            && let Some(draw) = mission.draws.get_mut(team)
        {
            *draw = (kind >= 0).then_some(Draw::Kind(kind));
        }
        true
    }),
    ("set_spawn_effector_scene_prop_id", |m, v| {
        let (place, prop) = (usize::try_from(m.get(v, 0)), m.get(v, 1));
        let prop = match prop {
            -1 => None,
            _ if m.prop(v, 1).is_none() => return true,
            prop => Some(prop),
        };
        let place = place.ok().and_then(|place| m.online.effectors.get_mut(place));
        place.into_iter().for_each(|place| *place = prop);
        true
    }),
    ("multiplayer_clear_scene", |m, _| {
        let count = m.mission.as_ref().map_or(0, |mission| mission.agents.len());
        m.look(count);
        if let Some(mission) = &mut m.mission {
            (0..count).for_each(|id| mission.remove(id));
        }
        m.online.players().for_each(|player| player.agent = None);
        true
    }),
    ("start_multiplayer_mission", |m, v| {
        if !m.online.is_server() {
            return true;
        }
        if let Some(mission) = &m.mission {
            let place = Place::Mission(mission.template);
            m.event(place, MISSION_ENDS, &[]);
        }
        if let Some(mission) = &mut m.mission {
            mission.ends = Some(mission.time);
        }
        let (mission, mut scene) = (m.get(v, 0), m.get(v, 1));
        let is_chosen = v.count < 3 || m.get(v, 2) != 0;
        // Unless somebody has chosen the scene, the next one of the list follows. Which value says so is a guess.
        let hosting = &mut m.online.hosting;
        if !is_chosen && !hosting.rotation.is_empty() {
            hosting.rotation_at = (hosting.rotation_at + 1) % hosting.rotation.len();
            scene = hosting.rotation[hosting.rotation_at];
        }
        let campaign = &mut m.state.campaign;
        (campaign.next.mission, campaign.next.scene) = (mission, scene);
        campaign.shown.ask_mission();
        true
    }),
    ("player_is_active", |m, v| m.online.player(m.get(v, 0)).is_some()),
    ("player_is_admin", |m, v| m.online.player(m.get(v, 0)).is_some_and(|p| p.about.is_admin)),
    ("player_is_busy_with_menus", |m, v| m.is_busy(m.get(v, 0))),
    ("player_get_team_no", |m, v| get(m, v, NO_TEAM, |player| player.team)),
    ("player_set_team_no", |m, v| set(m, v, |player, team| player.team = team)),
    ("player_get_troop_id", |m, v| get(m, v, -1, |player| player.troop)),
    ("player_set_troop_id", |m, v| set(m, v, |player, troop| player.troop = troop)),
    ("player_get_agent_id", |m, v| get(m, v, -1, |player| player.agent.unwrap_or(-1))),
    ("agent_get_player_id", |m, v| {
        m.look(m.online.players.len());
        let player = m.online.leads(m.get(v, 1));
        m.put(v, 0, player.unwrap_or(-1));
        true
    }),
    ("player_control_agent", |m, v| {
        m.lead(m.get(v, 0), m.get(v, 1));
        true
    }),
    ("player_spawn_new_agent", |m, v| m.spawn_player(m.get(v, 0), m.get(v, 1))),
    ("player_get_gold", |m, v| get(m, v, 0, |player| player.gold)),
    ("player_set_gold", |m, v| {
        let most = Some(or(m, v, 2, 0)).filter(|most| *most > 0).unwrap_or(i64::MAX);
        set(m, v, |player, gold| player.gold = gold.min(most))
    }),
    ("player_get_score", |m, v| get(m, v, 0, |player| player.score)),
    ("player_set_score", |m, v| set(m, v, |player, score| player.score = score)),
    ("player_get_kill_count", |m, v| get(m, v, 0, |player| player.kills)),
    ("player_set_kill_count", |m, v| set(m, v, |player, kills| player.kills = kills)),
    ("player_get_death_count", |m, v| get(m, v, 0, |player| player.deaths)),
    ("player_set_death_count", |m, v| set(m, v, |player, deaths| player.deaths = deaths)),
    ("player_get_ping", |m, v| get(m, v, 0, |player| player.ping)),
    ("player_get_is_muted", |m, v| get(m, v, 0, |player| player.is_muted.into())),
    ("player_set_is_muted", |m, v| set(m, v, |player, muted| player.is_muted = muted != 0)),
    ("player_get_gender", |m, v| get(m, v, 0, |player| player.about.gender)),
    ("player_get_banner_id", |m, v| get(m, v, 0, |player| player.about.banner)),
    ("player_get_item_id", |m, v| {
        let (Some(number), Some(place)) = (m.known_player(v, 1), place(m.get(v, 2))) else {
            return true;
        };
        // Whoever is not in the scene has what he will come with.
        let item = match (m.gear_of(number), m.online.player(number)) {
            (Some(items), _) => items[place].map(|item| item.kind.into()),
            (None, Some(player)) => player.spawn_items[place],
            (None, None) => None,
        };
        m.put(v, 0, item.unwrap_or(-1));
        true
    }),
    ("player_add_spawn_item", |m, v| {
        let (place, item) = (place(m.get(v, 1)), m.get(v, 2));
        if let Some(number) = m.known_player(v, 0)
            && m.has(Kind::Item, v, 2)
            && let (Some(player), Some(place)) = (m.online.player_mut(number), place)
        {
            player.spawn_items[place] = Some(item);
        }
        true
    }),
    ("player_item_slot_is_picked_up", |m, v| {
        let place = place(m.get(v, 1));
        let player = m.online.player(m.get(v, 0));
        player.zip(place).is_some_and(|(player, place)| player.picked_up[place])
    }),
    ("player_save_picked_up_items_for_next_spawn", |m, v| {
        let number = m.get(v, 0);
        let items = m.gear_of(number).unwrap_or_default();
        if let Some(player) = m.online.player_mut(number) {
            let places = player.spawn_items.iter_mut().zip(items).zip(player.picked_up);
            for ((place, item), _) in places.filter(|(_, picked_up)| *picked_up) {
                *place = item.map(|item| item.kind.into());
            }
        }
        true
    }),
    ("player_get_value_of_original_items", |m, v| {
        let items = m.gear_of(m.get(v, 1)).unwrap_or_default();
        let value = |item: Item| m.data().items.get(item.kind as usize).map_or(0, |i| i.value);
        let all = items.into_iter().flatten().map(value).fold(0, i64::saturating_add);
        m.put(v, 0, all);
        true
    }),
    ("str_store_player_username", |m, v| {
        let name = username(m, m.get(v, 1), or(m, v, 2, 0) != 0);
        m.put_text(v, 0, name);
        true
    }),
    ("str_store_player_face_keys", |m, v| {
        let face = m.online.player(m.get(v, 1)).map(|player| player.about.face);
        m.put_text(v, 0, face.unwrap_or_default().text());
        true
    }),
    ("kick_player", |m, v| {
        m.drop_player(m.get(v, 0));
        true
    }),
    ("ban_player", |m, v| {
        let by = if v.count > 2 { m.online.player(m.get(v, 2)) } else { None };
        let by = by.map(|player| player.about.name.clone());
        m.ban(m.get(v, 0), m.get(v, 1) != 0, None, by);
        true
    }),
    ("player_temp_ban", |m, v| {
        let (number, seconds) = (m.get(v, 0), m.get(v, 1));
        let ends = m.state.milliseconds + seconds as f64 * 1000.0;
        // Those who lead the server and whoever plays at it stay.
        if m.leads(v)
            && seconds > 0
            && number != 0
            && m.online.player(number).is_some_and(|player| !player.about.is_admin)
        {
            m.ban(number, true, Some(ends), None);
        }
        true
    }),
    ("save_ban_info_of_player", |m, v| {
        let about = m.online.player(m.get(v, 0)).map(|player| player.about.clone());
        m.online.remembered = about.map(|about| [about.identity, about.name]);
        true
    }),
    ("ban_player_using_saved_ban_info", |m, _| {
        if let Some([identity, name]) = m.online.remembered.take() {
            m.online.ban(Ban { identity, name, is_short: false, ends: None, by: None });
        }
        true
    }),
    ("profile_get_banner_id", |m, v| {
        m.put(v, 0, m.options.banner);
        true
    }),
    ("profile_set_banner_id", |m, v| {
        m.options.banner = m.get(v, 0);
        true
    }),
    ("team_get_score", |m, v| tally(m, v, |tally| tally.score)),
    ("team_set_score", |m, v| set_tally(m, v, |tally| &mut tally.score)),
    ("team_get_faction", |m, v| tally(m, v, |tally| tally.faction)),
    ("team_set_faction", |m, v| set_tally(m, v, |tally| &mut tally.faction)),
    ("team_get_bot_kill_count", |m, v| tally(m, v, |tally| tally.bot_kills)),
    ("team_set_bot_kill_count", |m, v| set_tally(m, v, |tally| &mut tally.bot_kills)),
    ("team_get_bot_death_count", |m, v| tally(m, v, |tally| tally.bot_deaths)),
    ("team_set_bot_death_count", |m, v| set_tally(m, v, |tally| &mut tally.bot_deaths)),
    // There is none of the kind that the original had.
    ("server_get_anti_cheat", |m, v| {
        m.put(v, 0, 0);
        true
    }),
    ("server_get_combat_speed", |m, v| tell(m, v, Setting::CombatSpeed)),
    ("server_set_combat_speed", |m, v| choose(m, v, Setting::CombatSpeed)),
    ("server_get_friendly_fire", |m, v| tell(m, v, Setting::FriendlyFire)),
    ("server_set_friendly_fire", |m, v| choose(m, v, Setting::FriendlyFire)),
    ("server_get_melee_friendly_fire", |m, v| tell(m, v, Setting::MeleeFriendlyFire)),
    ("server_set_melee_friendly_fire", |m, v| choose(m, v, Setting::MeleeFriendlyFire)),
    ("server_get_friendly_fire_damage_self_ratio", |m, v| tell(m, v, Setting::DamageToSelf)),
    ("server_set_friendly_fire_damage_self_ratio", |m, v| choose(m, v, Setting::DamageToSelf)),
    ("server_get_friendly_fire_damage_friend_ratio", |m, v| tell(m, v, Setting::DamageToFriend)),
    ("server_set_friendly_fire_damage_friend_ratio", |m, v| choose(m, v, Setting::DamageToFriend)),
    ("server_get_ghost_mode", |m, v| tell(m, v, Setting::Ghosts)),
    ("server_set_ghost_mode", |m, v| choose(m, v, Setting::Ghosts)),
    ("server_get_control_block_dir", |m, v| tell(m, v, Setting::BlockDirection)),
    ("server_set_control_block_dir", |m, v| choose(m, v, Setting::BlockDirection)),
    ("server_get_add_to_game_servers_list", |m, v| tell(m, v, Setting::Listed)),
    ("server_set_add_to_game_servers_list", |m, v| choose(m, v, Setting::Listed)),
    ("server_get_renaming_server_allowed", |m, v| tell(m, v, Setting::MayRename)),
    ("server_get_changing_game_type_allowed", |m, v| tell(m, v, Setting::MayChangeGame)),
    ("server_get_max_num_players", |m, v| {
        m.put(v, 0, m.online.hosting.most_players);
        true
    }),
    ("server_set_max_num_players", |m, v| {
        let most = m.get(v, 0);
        let private = or(m, v, 1, most);
        let fits = most >= 2 && (most..=MOST_PLAYERS).contains(&private);
        if fits && m.online.role != Role::Alone {
            (m.online.hosting.most_players, m.online.hosting.most_private) = (most, private);
        }
        true
    }),
    ("server_set_name", |m, v| {
        m.online.hosting.name = m.short_text(v, 0);
        true
    }),
    ("server_set_password", |m, v| {
        m.online.hosting.password = m.short_text(v, 0);
        true
    }),
    ("server_set_welcome_message", |m, v| {
        m.online.hosting.welcome = m.text(v, 0);
        true
    }),
    ("str_store_server_name", |m, v| text(m, v, |hosting| &hosting.name)),
    ("str_store_server_password", |m, v| text(m, v, |hosting| &hosting.password)),
    ("str_store_welcome_message", |m, v| text(m, v, |hosting| &hosting.welcome)),
    ("multiplayer_send_composite_message_to_server", |m, v| {
        m.send_mail(v, To::Server, 0, Holds::Parts)
    }),
    ("multiplayer_send_composite_message_to_player", |m, v| {
        !m.leads(v) || m.send_mail(v, To::Player(m.get(v, 0)), 1, Holds::Parts)
    }),
    ("multiplayer_send_chat_message_to_player", |m, v| {
        let (to, from, is_for_team) = (m.get(v, 0), m.get(v, 1), or(m, v, 3, 0) != 0);
        let is_from_somebody = m.online.is_server_itself(from) || m.known_player(v, 1).is_some();
        if is_from_somebody && m.leads(v) && to != OWN_PLAYER {
            let Some(text) = m.known_text(v, 2) else { return true };
            let text = within(&text, MOST_NAME).to_owned();
            m.online.chat.push_back(Chat { to, from, text, is_for_team });
            // The oldest ones go first if nobody takes them.
            if m.online.chat.len() > MOST_CHAT {
                m.online.chat.pop_front();
            }
        }
        true
    }),
    ("multiplayer_set_my_troop", |m, v| {
        let (me, troop) = (m.online.me, m.get(v, 0));
        let me = me.and_then(|me| m.online.player_mut(me)).filter(|_| troop >= -1);
        me.into_iter().for_each(|me| me.troop = troop);
        true
    }),
    ("multiplayer_get_my_gold", |m, v| {
        let gold = m.online.me.and_then(|me| m.online.player(me)).map_or(0, |me| me.gold);
        m.put(v, 0, gold);
        true
    }),
    // There is one profile, which is that of whoever plays.
    ("multiplayer_get_cur_profile", |m, v| {
        m.put(v, 0, 0);
        true
    }),
    ("multiplayer_get_num_profiles", |m, v| {
        m.put(v, 0, 1);
        true
    }),
    ("multiplayer_cur_profile_get_skin", |m, v| {
        m.put(v, 0, m.options.skin);
        true
    }),
    ("multiplayer_connect_to_server", |m, v| {
        let (address, password) = (m.known_text(v, 0), m.known_text(v, 1));
        if let Some(wanted) = address.zip(password).filter(|(address, _)| !address.is_empty()) {
            let wanted = <[String; 2]>::from(wanted);
            m.online.wants = Some(wanted.map(|text| within(&text, MOST_NAME).to_owned()));
        }
        true
    }),
    // Nobody shares a campaign yet.
    ("multiplayer_is_campaign", |_, _| false),
    ("player_set_is_admin", |m, v| set(m, v, |player, is| player.about.is_admin = is != 0)),
    ("player_get_unique_id", |m, v| get(m, v, 0, |player| number_of(&player.about))),
    ("player_set_skin", |m, v| {
        let skin = m.get(v, 1);
        if !m.leads(v) {
            return true;
        }
        if !usize::try_from(skin).is_ok_and(|skin| skin < m.data().skins.len()) {
            m.wrong(say!("there is no skin {skin}", "没有编号是 {skin} 的 skin"));
            return true;
        }
        set(m, v, |player, skin| player.about.gender = skin)
    }),
    ("player_set_banner_id", |m, v| {
        m.known_player(v, 0);
        set(m, v, |player, banner| player.about.banner = banner)
    }),
    ("player_set_username", |m, v| {
        m.known_player(v, 0);
        let Some(name) = m.known_text(v, 1) else { return true };
        set(m, v, |player, _| {
            player.about.name = within(&name, LONGEST_NAME).to_owned();
        })
    }),
    ("player_set_face_keys", |m, v| {
        if let Some(number) = m.known_player(v, 0)
            && let Some(face) = faces::face(m, v, 1)
        {
            m.online.player_mut(number).into_iter().for_each(|player| player.about.face = face);
        }
        true
    }),
    ("player_stop_controlling_agent", |m, v| {
        let number = m.get(v, 0);
        if !m.leads(v) {
            return true;
        }
        let agent = m.online.player_mut(number).and_then(|player| player.agent.take());
        if m.online.me == Some(number)
            && let Some(mission) = &mut m.mission
        {
            mission.player = None;
            if let Some(id) = agent.and_then(|agent| mission.agents.find(agent)) {
                mission.agents.minds[id].steered = false;
            }
        }
        true
    }),
    // Everybody has what WSE2 1.1.5.9 has.
    ("player_get_wse2_version", |m, v| known(m, v, |_| 1159)),
    ("player_get_party_id", |m, v| known(m, v, |player| player.party)),
    ("player_set_party_id", |m, v| {
        let party = m.get(v, 1);
        let Some(number) = m.known_player(v, 0) else { return true };
        if party != -1 && !m.has(Kind::Party, v, 1) {
            return true;
        }
        if m.online.me == Some(number) {
            m.state.campaign.main_party = party.max(0);
        }
        set(m, v, |player, party| player.party = party)
    }),
    // The server works everything out itself, so nothing is counted here.
    ("player_get_anticheat_stat", |m, v| known(m, v, |_| 0)),
    ("player_anticheat_report", |m, v| {
        _ = m.leads(v);
        true
    }),
    ("server_set_anticheat_option", |m, v| {
        let (option, value) = (m.get(v, 0), m.get(v, 1));
        if m.online.is_server() && CHEAT_OPTIONS.iter().any(|own| own.contains(&option)) {
            let [least, most] = limits_of(option);
            m.online.hosting.anti_cheat.insert(option, value.clamp(least, most));
        }
        true
    }),
    ("server_get_anticheat_option", |m, v| {
        let value = m.online.hosting.anti_cheat.get(&m.get(v, 1)).copied();
        m.put(v, 0, value.unwrap_or(0));
        true
    }),
    ("team_get_kill_count", |m, v| {
        let team = m.get(v, 1);
        m.look(m.online.players.len());
        let own = m.online.players.iter().flatten().filter(|player| player.team == team);
        let kills = own.fold(0, |sum: i64, player| sum.saturating_add(player.kills));
        let bots = usize::try_from(team).ok().and_then(|team| m.online.tallies.get(team));
        m.put(v, 0, kills.saturating_add(bots.map_or(0, |tally| tally.bot_kills)));
        true
    }),
    ("server_get_horse_friendly_fire", |m, v| tell(m, v, Setting::HorseFriendlyFire)),
    ("server_set_horse_friendly_fire", |m, v| decide(m, v, Setting::HorseFriendlyFire)),
    ("server_get_show_crosshair", |m, v| tell(m, v, Setting::Crosshair)),
    ("server_set_show_crosshair", |m, v| decide(m, v, Setting::Crosshair)),
    ("server_set_ghost_mode_advanced", |m, v| {
        let rules = [1, 2, 3, 4].map(|at| m.get(v, at) != 0);
        if m.online.is_server() {
            m.online.hosting.ghosts = (m.get(v, 0) != 0).then_some(rules);
        }
        true
    }),
    ("server_set_password_admin", |m, v| set_password(m, v, |hosting| &mut hosting.admin_password)),
    ("server_set_password_private", |m, v| {
        set_password(m, v, |hosting| &mut hosting.private_password)
    }),
    ("server_set_password_rcon", |m, v| {
        // Only a server that nobody plays at can be led from elsewhere.
        let Some(text) = m.known_text(v, 0) else { return true };
        if m.online.role == Role::Dedicated {
            m.online.hosting.remote_password = within(&text, MOST_NAME).to_owned();
        }
        true
    }),
    ("str_store_server_password_admin", |m, v| text(m, v, |hosting| &hosting.admin_password)),
    ("str_store_server_password_private", |m, v| text(m, v, |hosting| &hosting.private_password)),
    ("str_store_server_password_rcon", |m, v| {
        m.known_register(v, 0).is_none()
            || m.online.role != Role::Dedicated
            || text(m, v, |hosting| &hosting.remote_password)
    }),
    ("str_store_player_ip", |m, v| {
        if !m.online.is_server() {
            return true;
        }
        let player = m.known_player(v, 1).and_then(|player| m.online.player(player));
        let address = player.map(|player| player.about.address.clone());
        address.into_iter().for_each(|address| m.put_text(v, 0, address));
        true
    }),
    // Only a server that nobody plays at has a console.
    ("execute_server_console_command", |m, v| {
        let (register, command) = (m.known_register(v, 0), m.known_text(v, 1));
        if let (Some(_), Some(command), Role::Dedicated, Some(console)) =
            (register, command, m.online.role, m.console)
        {
            let answer = console(m, within(&command, MOST_NAME));
            m.put_text(v, 0, within(&answer, MOST_TEXT).to_owned());
        }
        true
    }),
    ("add_anonymous_player", |m, v| {
        let (number, name) = (m.get(v, 0), m.known_text(v, 1));
        let Some(name) = name.filter(|_| m.online.is_server()) else { return true };
        let name = within(&name, LONGEST_NAME).to_owned();
        if m.online.pseudonyms.len() < MOST_BANS || m.online.pseudonyms.contains_key(&number) {
            m.online.pseudonyms.insert(number, name);
        }
        true
    }),
    ("remove_anonymous_player", |m, v| {
        if m.online.is_server() {
            m.online.pseudonyms.remove(&m.get(v, 0));
        }
        true
    }),
    ("clear_anonymous_players", |m, _| {
        if m.online.is_server() {
            m.online.pseudonyms.clear();
        }
        true
    }),
    ("get_server_option_at_connect", |m, v| {
        let at = usize::try_from(or(m, v, 1, 0)).ok();
        let value = at.and_then(|at| m.online.hosting.at_connect.get(at)).copied();
        if m.online.role == Role::Guest {
            m.put(v, 0, value.unwrap_or(-1));
        }
        true
    }),
    ("server_map_rotation_get_count", |m, v| {
        let count = m.online.rotation().map_or(-1, |own| own.rotation.len() as i64);
        m.put(v, 0, count);
        true
    }),
    ("server_map_rotation_get_index", |m, v| {
        let at = m.online.rotation().map_or(-1, |own| own.rotation_at as i64);
        m.put(v, 0, at);
        true
    }),
    ("server_map_rotation_set_index", |m, v| {
        let at = usize::try_from(m.get(v, 0)).ok();
        if let Some((at, own)) = at.zip(m.online.rotation())
            && at < own.rotation.len()
        {
            own.rotation_at = at;
        }
        true
    }),
    ("server_map_rotation_get_map", |m, v| {
        let at = usize::try_from(m.get(v, 1)).ok();
        let scene = match m.online.rotation() {
            Some(own) => at.and_then(|at| own.rotation.get(at)).copied(),
            None => Some(-1),
        };
        scene.into_iter().for_each(|scene| m.put(v, 0, scene));
        true
    }),
    ("server_map_rotation_add_map", |m, v| {
        let (scene, at) = (m.get(v, 0), or(m, v, 1, -1));
        if !m.has(Kind::Scene, v, 0) {
            return true;
        }
        if let Some(own) = m.online.rotation().filter(|own| own.rotation.len() < MOST_ROTATION) {
            let end = own.rotation.len();
            let at = usize::try_from(at).unwrap_or(end).min(end);
            own.rotation.insert(at, scene);
            // The one that is played now stays the one that is played now.
            own.rotation_at += usize::from(at <= own.rotation_at && end > 0);
        }
        true
    }),
    // One of them always stays.
    ("server_map_rotation_remove_map", |m, v| {
        let at = or(m, v, 0, -1);
        if let Some(own) = m.online.rotation().filter(|own| own.rotation.len() > 1) {
            let last = own.rotation.len() - 1;
            let at = usize::try_from(at).unwrap_or(last).min(last);
            own.rotation.remove(at);
            own.rotation_at = own.rotation_at.min(last - 1);
        }
        true
    }),
];
