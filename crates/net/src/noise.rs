//! Tens of thousands of messages that are almost right, for both sides. Neither may break, or take more memory than it
//! may, whatever the other one sends.

use crate::{
    About, Edition, Going, Key,
    message::{Asks, Head, House, Letter, Object, Shot, Standing, Steers, Tells, Ways, Whole},
    row::{Keys, Row, WHOLE},
    server::Guest,
    wire::{Wire, written},
    yard::Game,
};
use glam::{Mat3, Vec3};
use openwarband_mission::{
    Able, Blow, Defence, Deform, Factors, Fade, Frame, Gear, Hurts, Item, Kind, MOST_AGENTS,
    MOST_THINGS, Moving, Origin, STEP, Side, Sort, Status, Tumbles, Way,
};
use openwarband_script::{MOST_NAME, MailPart, Position, Struck, Tally};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

/// Counts what is in use, and the most that has been since somebody asked.
struct Counts {
    now: AtomicUsize,
    most: AtomicUsize,
}

#[global_allocator]
static MEMORY: Counts = Counts { now: AtomicUsize::new(0), most: AtomicUsize::new(0) };

// SAFETY: the allocator of the system does the work, with the same arguments. Only numbers are added up beside it.
unsafe impl GlobalAlloc for Counts {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = self.now.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        self.most.fetch_max(now, Ordering::Relaxed);
        // SAFETY: the caller keeps to what `alloc` asks of him.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        self.now.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller keeps to what `dealloc` asks of him, and all of it came from the system.
        unsafe { System.dealloc(at, layout) }
    }
}

const MB: usize = 1 << 20;

/// The most that either side may take while it is sent nonsense, in megabytes, and what a guest may take if somebody
/// fills him up on purpose.
const MOST: usize = 64;
const MOST_ON_PURPOSE: usize = 512;

const MESSAGES: usize = 30_000;

/// Always the same numbers from the same seed.
struct Noise(u64);

impl Noise {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((self.0 >> 33) as usize) % count.max(1)
    }

    /// Spoils a message in one or a few places.
    fn spoil(&mut self, bytes: &mut Vec<u8>, others: &[Vec<u8>]) {
        // Some stay good, so that the bad ones meet a game that goes on.
        if self.below(3) == 0 {
            return;
        }
        const NUMBERS: [f32; 7] =
            [f32::NAN, f32::INFINITY, f32::MAX, -f32::MAX, 1e30, f32::MIN_POSITIVE, -0.0];
        const LARGE: [u64; 6] = [0, 249, 59_999, 65_535, u32::MAX as u64, u64::MAX];
        for _ in 0..[1, 1, 1, 2, 5][self.below(5)] {
            // The number of the message stays, so that there are enough of each.
            let at = 1 + self.below(bytes.len().saturating_sub(1));
            match self.below(8) {
                0 | 1 => {
                    bytes[at..].iter_mut().take(1).for_each(|byte| *byte = self.below(256) as u8)
                }
                2 => {
                    let edge = [0, 1, 0x7f, 0x80, 0xff][self.below(5)];
                    let far = 1 + self.below(9);
                    bytes[at..].iter_mut().take(far).for_each(|byte| *byte = edge);
                }
                3 | 4 => {
                    let number = NUMBERS[self.below(NUMBERS.len())].to_le_bytes();
                    bytes[at..].iter_mut().zip(number).for_each(|(byte, own)| *byte = own);
                }
                5 => {
                    let far = (at + 1).min(bytes.len());
                    let large = written(&LARGE[self.below(LARGE.len())]);
                    bytes.splice(at.min(far)..far, large);
                }
                6 => {
                    let other = &others[self.below(others.len())];
                    let from = self.below(other.len());
                    let far = (from + self.below(40)).min(other.len());
                    bytes.splice(
                        at.min(bytes.len())..at.min(bytes.len()),
                        other[from..far].iter().copied(),
                    );
                }
                _ => bytes.truncate(at),
            }
        }
    }
}

fn item() -> Item {
    Item { kind: 0, ammo: 5, hit_points: 100, ..Item::default() }
}

fn frame(x: f32) -> Frame {
    Frame { at: Vec3::new(x, 1.0, 0.0), axes: Mat3::IDENTITY }
}

fn letter() -> Letter {
    let position = Position::default();
    Letter {
        kind: 1,
        values: vec![1, -2, 70_000],
        text: Some("hello".into()),
        parts: Some(vec![
            MailPart::Number(7, 9),
            MailPart::Text("there".into()),
            MailPart::Position(position, false),
            MailPart::Place([1.0, 2.0, 3.0], true),
        ]),
    }
}

/// What seldom changes about somebody who has a movement of his own.
fn ways() -> Ways {
    Ways {
        side: Side { team: 1, ..Side::default() },
        factors: Factors::default(),
        able: Able::default(),
        most: 60.0,
        fixed: false,
        paces: [1.0, 2.0],
        is_seen: true,
        personal: vec![(1, 0)],
    }
}

/// One of each that a server sends, about people and things that there are.
fn tells() -> Vec<Tells> {
    let about = About { name: "Ada".into(), ..About::default() };
    let house = House {
        name: "Yard".into(),
        welcome: "Come in".into(),
        most_players: 20,
        settings: vec![1; 40],
    };
    let standing = Standing { team: 1, troop: 1, agent: Some(0), ..Standing::default() };
    let (tallies, gear) =
        ([Tally::default(); 8], Gear { items: [Some(item()); 10], ..Gear::default() });
    let ways = ways();
    let one = |id: usize, kind: Kind| Whole {
        id,
        kind,
        origin: Origin { troop: 1, party: -1, entry: 0, dna: 9 },
        ways: ways.clone(),
        gear,
        scale: 1.0,
        begun: 60.0,
        player: (id == 2).then_some(1),
        row: Row::default(),
    };
    let blow = Blow {
        by: 0,
        to: 1,
        weapon: Some(item()),
        missile: None,
        horse: None,
        way: Way::Right,
        hurts: Hurts::Cut,
        raw: 5.0,
        damage: 5.0,
        at: Vec3::Z,
        from: Vec3::Y,
        along: Vec3::NEG_Y,
        bone: 9,
        blocked: false,
        beyond: 0.0,
        met: Defence::None,
        pierces: false,
        how: Default::default(),
    };
    let thing = Object {
        sort: Sort::SpawnedProp,
        kind: 1,
        modifier: 0,
        item: Some(item()),
        start: frame(0.0),
        at: frame(1.0),
        rolled: 0.5,
        scale: Vec3::ONE,
        variations: [0; 2],
        is: [true; 3],
        opacity: 1.0,
        team: 0,
        hit_points: [50.0, 100.0],
        usable_in: 1.0,
        moves: Some(Moving {
            from: frame(1.0),
            to: frame(2.0),
            begins: 0.0,
            lasts: 3.0,
            rolls: 1.0,
            rolled: 0.0,
        }),
        fade: Some(Fade { begins: 0.0, lasts: 2.0, from: 1.0, to: 0.0 }),
        deform: Some(Deform {
            from: 0.0,
            to: 9.0,
            begins: 0.0,
            lasts: 1.0,
            cycles: true,
            is_over: false,
        }),
        paints: vec![(0, "wood".into()), (1, "stone".into())],
        tumbles: Some(Tumbles { mass: 1.0, friction: 0.5, flies: Vec3::X, spins: Vec3::Z }),
    };
    let still = Object { moves: None, sort: Sort::SpawnedItem, kind: 0, ..thing.clone() };
    vec![
        Tells::Welcome {
            me: 1,
            house: house.clone(),
            tallies,
            players: vec![(1, about.clone()), (2, about.clone())],
        },
        Tells::House { house },
        Tells::Tallies { tallies },
        Tells::Player { number: 2, about },
        Tells::Left { number: 2 },
        Tells::Standing { number: 1, standing },
        Tells::Gold { gold: 1000 },
        Tells::Mission { count: 1, template: 0, scene: 1 },
        Tells::Now { tick: 100 },
        Tells::Come { all: vec![one(0, Kind::Human), one(1, Kind::Horse), one(2, Kind::Human)] },
        Tells::Go { all: vec![1] },
        Tells::End { id: 1, status: Status::Dead },
        Tells::Struck { struck: Struck { blow, damage: 5.0, health: 40.0, falls: false } },
        Tells::Gear { id: 0, gear },
        Tells::Ways { id: 0, ways },
        Tells::Shot {
            shot: Shot { by: 0, weapon: item(), item: item(), at: Vec3::Z, flies: Vec3::X * 50.0 },
        },
        Tells::Letter { letter: letter() },
        Tells::Said { from: 1, text: "hello".into(), is_for_team: false },
        Tells::Thing { id: 3, thing },
        Tells::Thing { id: 4, thing: still },
    ]
}

#[test]
fn a_version_has_messages_of_its_own() {
    let told: Vec<u8> =
        tells().iter().flat_map(written).chain(asks().iter().flat_map(written)).collect();
    let sum = ring::digest::digest(&ring::digest::SHA256, &[told, packet(1)].concat());
    let sum = sum.as_ref()[..4].iter().fold(0, |all, byte| all << 8 | u32::from(*byte));
    assert_eq!(
        sum, 0x797c_5f4f,
        "messages are written in another way: count up `PROTOCOL` in key.rs, and put {sum:#x} here"
    );
}

/// A packet about three people.
fn packet(tick: u32) -> Vec<u8> {
    let mut bytes = written(&Head { count: 1, tick, number: tick, done: tick });
    for id in 0..3usize {
        id.put(&mut bytes);
        Row::default().put_groups(WHOLE, &mut bytes);
    }
    bytes
}

/// One of each that a guest sends.
fn asks() -> [Asks; 6] {
    let about = About { name: "Ada".into(), ..About::default() };
    [
        Asks::Hello { edition: Edition::default().into(), about, password: String::new() },
        Asks::Ready { count: 1 },
        Asks::Letter { letter: letter() },
        Asks::Letter { letter: Letter { values: vec![1], text: None, parts: None, kind: 1 } },
        Asks::Say { text: "hello".into(), is_for_team: true },
        Asks::Busy { is_busy: false },
    ]
}

/// Runs something, and says how much more memory was in use meanwhile than before, in megabytes.
fn measured(what: impl FnOnce()) -> usize {
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = MEMORY.now.load(Ordering::Relaxed);
    MEMORY.most.store(before, Ordering::Relaxed);
    what();
    MEMORY.most.load(Ordering::Relaxed).saturating_sub(before) / MB
}

#[test]
fn nothing_that_a_server_sends_breaks_a_guest() {
    const ROUND: usize = 500;
    let mut noise = Noise(0x5eed);
    let samples: Vec<Vec<u8>> = tells().iter().map(written).collect();
    let (mut sent, mut taken, mut played) = (0, 0, 0);
    let most = measured(|| {
        // Whoever has been sent something that cannot be has gone, so another one comes.
        while sent < MESSAGES {
            let mut game = guest("noise");
            for n in 0..ROUND {
                sent += 1;
                let guest = &mut game.guests[0];
                if noise.below(5) == 0 {
                    let mut bytes = packet(n as u32 + 100);
                    noise.spoil(&mut bytes, &samples);
                    guest.client.look(&bytes);
                } else {
                    let mut bytes = samples[noise.below(samples.len())].clone();
                    noise.spoil(&mut bytes, &samples);
                    taken += usize::from(guest.client.receive(&mut guest.machine, &bytes).is_ok());
                }
                if n % 10 == 0 {
                    game.net.now += Duration::from_secs_f32(STEP);
                    game.step_guest(0);
                    played += usize::from(game.guests[0].client.going == Going::Plays);
                }
                if matches!(game.guests[0].client.going, Going::Over(_)) {
                    break;
                }
            }
        }
    });
    println!("{taken} messages taken, {played} steps played, {most} MB");
    // Enough of them went all the way.
    assert!(taken > 10_000 && played > 1000, "{taken} and {played}");
    assert!(most < MOST, "{most} MB");
}

#[test]
fn a_server_cannot_fill_up_a_guest() {
    let samples = tells();
    let has = |is: fn(&Tells) -> bool| samples.iter().find(|tells| is(tells)).cloned().unwrap();
    // The last numbers that there are, with names as long as they may be.
    let Tells::Thing { thing, .. } = has(|tells| matches!(tells, Tells::Thing { .. })) else {
        return;
    };
    let name = "x".repeat(MOST_NAME);
    let paints = (0..32).map(|part| (part, name.clone())).collect();
    let last = Tells::Thing { id: MOST_THINGS - 1, thing: Object { paints, ..thing.clone() } };
    let Tells::Come { mut all } = has(|tells| matches!(tells, Tells::Come { .. })) else { return };
    all.truncate(1);
    all[0].id = MOST_AGENTS - 1;
    let come = Tells::Come { all: all.clone() };
    let many = |id: usize| Tells::Thing { id, thing: thing.clone() };
    let most = measured(|| {
        let mut game = guest("filled");
        let mut send = |tells: &Tells| {
            let guest = &mut game.guests[0];
            guest.client.receive(&mut guest.machine, &written(tells))
        };
        assert_eq!((send(&last), send(&come)), (Ok(()), Ok(())));
        // As many as fit in, and no more.
        let odd = (0..10_000_000).find(|n| send(&many(n % MOST_THINGS)).is_err());
        println!("{odd:?} things wait");
        assert!(odd.is_some_and(|odd| odd > MOST_THINGS));
        (0..30).for_each(|_| {
            game.net.now += Duration::from_secs_f32(STEP);
            game.step_guest(0);
        });
    });
    println!("{most} MB on purpose");
    assert!(most < MOST_ON_PURPOSE, "{most} MB");
    // The module has one movement, so nobody has more than that of his own.
    let mut game = guest("filled");
    let personal = (0..60_000).map(|n| (n, 0)).collect();
    let one = Whole { id: 0, ways: Ways { personal, ..ways() }, ..all[0].clone() };
    let moves = Tells::Come { all: vec![one] };
    let own = &mut game.guests[0];
    assert!(own.client.receive(&mut own.machine, &written(&moves)).is_ok());
    assert_eq!(own.machine.mission.as_ref().unwrap().agents.changed().0, 1);
    // Numbers that nobody can have do not get so far.
    let guest = &mut game.guests[0];
    for tells in [
        Tells::Thing { id: MOST_THINGS, thing: thing.clone() },
        Tells::Thing {
            id: 1,
            thing: Object { paints: vec![(0, "x".repeat(MOST_NAME + 1))], ..thing.clone() },
        },
        Tells::Left { number: 250 },
        Tells::Mission { count: 2, template: 1, scene: 0 },
        Tells::Mission { count: 2, template: 0, scene: -1 },
    ] {
        assert!(guest.client.receive(&mut guest.machine, &written(&tells)).is_err(), "{tells:?}");
    }
}

/// A game with a guest who plays.
fn guest(name: &str) -> Game {
    let mut game = Game::new(name, Default::default());
    game.enter(&Key::new().unwrap(), Game::visitor("Ada"));
    game.run(0.5);
    assert_eq!(game.guests[0].client.going, Going::Plays);
    game
}

#[test]
fn nothing_that_a_guest_sends_breaks_a_server() {
    let mut noise = Noise(0xbad5eed);
    let mut game = guest("noise-server");
    let first = &game.server.guests[0];
    let (peer, identity, address) = (first.peer.unwrap(), first.identity, first.address);
    game.guests.clear();
    let samples: Vec<Vec<u8>> = asks().iter().map(written).collect();
    let mut came = 0;
    let most = measured(|| {
        for n in 0..MESSAGES {
            // Whoever sends nonsense is let go. He comes again under the same number.
            if !game.server.guests.iter().any(|guest| guest.peer == Some(peer)) {
                let guest = Guest::new(game.net.now, peer, identity, address, &game.server.rules);
                game.server.guests.push(guest);
                came += 1;
                let hello = match noise.below(3) {
                    0 => samples[0].clone(),
                    _ => {
                        let mut hello = samples[0].clone();
                        noise.spoil(&mut hello, &samples);
                        hello
                    }
                };
                game.server.hear(game.net.now, &mut game.house, peer, &hello);
                let ready = written(&Asks::Ready { count: 1 });
                game.server.hear(game.net.now, &mut game.house, peer, &ready);
                game.run(0.02);
            }
            game.net.now += Duration::from_millis(200);
            if noise.below(4) == 0 {
                let first = n as u32;
                let steers = Steers {
                    count: 1,
                    newest: 1,
                    before: 1,
                    first,
                    steps: vec![Keys::default(); 9],
                };
                let mut bytes = written(&steers);
                noise.spoil(&mut bytes, &samples);
                game.server.hear_steps(game.net.now, peer, &bytes);
            } else {
                let mut bytes = samples[noise.below(samples.len())].clone();
                noise.spoil(&mut bytes, &samples);
                game.server.hear(game.net.now, &mut game.house, peer, &bytes);
            }
            if n % 10 == 0 {
                game.run(0.02);
                game.notes.clear();
            }
        }
    });
    let letters = game.global(&game.house, "$letters");
    println!("{came} times he came, {letters} letters were read, {most} MB");
    assert!(letters > 200, "{letters}");
    assert!(most < MOST, "{most} MB");
    // Others come in and play as before.
    game.enter(&Key::new().unwrap(), Game::visitor("Bo"));
    game.run(1.0);
    assert_eq!(game.guests[0].client.going, Going::Plays);
}

#[test]
fn lines_that_a_script_keeps_to_itself_still_count_and_a_server_cannot_keep_it_busy() {
    let mut game = guest("chat");
    let me = game.guests[0].machine.online.me.unwrap();
    let says = |game: &mut Game, from: i64, text: &str| {
        let own = &mut game.guests[0];
        let tells = Tells::Said { from, text: text.into(), is_for_team: false };
        own.client.receive(&mut own.machine, &written(&tells)).unwrap();
    };
    let asked = |game: &Game| game.global(&game.guests[0].machine, "$chats");
    (0..5000).for_each(|_| says(&mut game, me, "hush"));
    assert_eq!((asked(&game), game.guests[0].client.take_said().len()), (100, 0));
    // The next step is a new one, for so many lines again.
    game.step_guest(0);
    (0..5000).for_each(|_| says(&mut game, me, "hush"));
    assert_eq!(asked(&game), 200);

    // A script gets a line as it is shown: without what nobody sees, and no longer than one may be.
    game.step_guest(0);
    says(&mut game, me, &format!("\u{7}{}", "x".repeat(9000)));
    assert_eq!(game.guests[0].machine.state.strings[9].len(), 1000);
    assert_eq!(game.guests[0].client.take_said().len(), 1);
    // It hears of nobody who is not there, and not of what the server itself says.
    [77, -2, i64::MIN].into_iter().for_each(|from| says(&mut game, from, "hello"));
    assert!(game.guests[0].client.take_said().is_empty());
    says(&mut game, -1, "welcome");
    assert_eq!(game.guests[0].client.take_said()[0].text, "welcome");
    assert_eq!(asked(&game), 201);
}
