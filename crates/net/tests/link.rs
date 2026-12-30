//! Connections over a network that loses, delays and repeats packets.

mod web;

use openwarband_net::{Channel, Happening, Key, Limits, Link, PeerId};
use std::time::Duration;
use web::{Way, Web};

fn quiet() -> Way {
    Way { delay: Duration::from_millis(20), ..Way::default() }
}

/// A server at the first place, and a client that has reached it.
fn pair(way: Way) -> (Web, PeerId, PeerId) {
    let mut web = Web::new(way);
    web.add(Link::server(&Key::new().unwrap(), Limits::default()).unwrap());
    let client = web.add(Link::client(&Key::new().unwrap(), Limits::default()));
    let there = web.connect(client, 0);
    web.run(Duration::from_secs(5));
    let mut arrived = web.arrived(0);
    let both = (arrived.len(), web.arrived(client).len());
    assert_eq!(both, (1, 1), "{:?} {:?}", web.gone(0), web.gone(client));
    (web, arrived.remove(0), there)
}

fn messages(web: &mut Web, at: usize, channel: Channel) -> Vec<Vec<u8>> {
    let own = web.happened[at].iter().filter_map(|own| match own {
        Happening::Message { channel: of, bytes, .. } if *of == channel => Some(bytes.clone()),
        _ => None,
    });
    own.collect()
}

#[test]
fn messages_arrive_in_their_order_over_a_bad_network() {
    let way = Way {
        delay: Duration::from_millis(60),
        spread: Duration::from_millis(40),
        lost: 0.1,
        doubled: 0.05,
    };
    let (mut web, client, server) = pair(way);
    let long: Vec<u8> = (0..200_000u32).map(|n| (n * 7) as u8).collect();
    for number in 0..100u8 {
        assert!(web.send(1, server, Channel::Game, &[number, 1, 2]));
        assert!(web.send(0, client, Channel::Game, &[number]));
    }
    assert!(web.send(0, client, Channel::Bulk, &long));
    web.run(Duration::from_secs(20));
    let wanted: Vec<_> = (0..100u8).map(|number| vec![number, 1, 2]).collect();
    assert_eq!(messages(&mut web, 0, Channel::Game), wanted);
    assert_eq!(messages(&mut web, 1, Channel::Game).len(), 100);
    assert!(messages(&mut web, 1, Channel::Bulk) == [long]);
}

#[test]
fn packets_get_lost_but_do_not_wait_for_each_other() {
    let way = Way { lost: 0.2, ..quiet() };
    let (mut web, client, _) = pair(way);
    for number in 0..200u8 {
        web.toss(0, client, vec![number]);
        web.run(Duration::from_millis(16));
    }
    web.run(Duration::from_secs(1));
    let came = web.happened[1].iter().filter(|own| matches!(own, Happening::Packet { .. })).count();
    assert!((130..190).contains(&came), "{came}");
    let room = web.links[0].room(client);
    assert!(room > 1000 && !web.toss(0, client, vec![0; room + 1]));
}

#[test]
fn somebody_who_leaves_says_why_and_one_who_falls_silent_is_missed() {
    let (mut web, client, _) = pair(quiet());
    let why = openwarband_words::say!("the round is over", "这一局结束了");
    web.close(0, client, why);
    web.run(Duration::from_secs(1));
    assert_eq!(web.gone(1), ["the round is over"]);
    assert_eq!(web.gone(0), ["the round is over"]);

    let (mut web, ..) = pair(quiet());
    web.net.cut = true;
    web.run(Duration::from_secs(30));
    assert_eq!(
        (web.gone(0), web.gone(1)),
        (
            vec!["the other side does not answer".into()],
            vec!["the other side does not answer".into()]
        )
    );
}

#[test]
fn a_server_lets_only_so_many_in_and_knows_them_by_their_keys() {
    let mut web = Web::new(quiet());
    let limits = Limits { connections: 3, connections_by_address: 2, ..Limits::default() };
    web.add(Link::server(&Key::new().unwrap(), limits).unwrap());
    let own = Key::new().unwrap();
    // Two from one address, a third one that is too many there, and two from others.
    for (key, host) in [
        (own.clone(), 1),
        (own.clone(), 1),
        (own.clone(), 1),
        (Key::new().unwrap(), 2),
        (own.clone(), 3),
    ] {
        let at = web.add_at(Link::client(&key, Limits::default()), host);
        web.connect(at, 0);
        web.run(Duration::from_secs(2));
    }
    assert_eq!(web.arrived(0).len(), 3);
    let identities = web.identities(0);
    assert_eq!((identities[0], identities[1]), (own.identity(), own.identity()));
    assert_ne!(identities[2], own.identity());
    assert_eq!(
        (web.gone(3), web.gone(5)),
        (vec!["the server is full".into()], vec!["the server is full".into()])
    );
}

#[test]
fn what_is_too_large_or_makes_no_sense_ends_only_the_one_connection() {
    let mut web = Web::new(quiet());
    let limits = Limits { message: 1000, ..Limits::default() };
    web.add(Link::server(&Key::new().unwrap(), limits).unwrap());
    let [good, bad] = [1, 2].map(|_| {
        let at = web.add(Link::client(&Key::new().unwrap(), Limits::default()));
        (at, web.connect(at, 0))
    });
    web.run(Duration::from_secs(2));
    // Noise from addresses that nobody knows.
    for number in 0..2000u32 {
        let noise: Vec<u8> = (0..number % 1300).map(|n| (n * 31 + number * 17) as u8).collect();
        let now = web.net.now;
        web.links[0].receive(now, ([9, 9, 9, (number % 250) as u8], 999).into(), &noise);
    }
    assert!(web.send(bad.0, bad.1, Channel::Game, &[7; 1001]));
    web.run(Duration::from_secs(2));
    assert_eq!(web.gone(bad.0), ["it has sent too large a message"]);
    assert!(web.send(good.0, good.1, Channel::Game, &[7; 1000]));
    web.run(Duration::from_secs(1));
    assert_eq!(messages(&mut web, 0, Channel::Game), [vec![7; 1000]]);
    assert!(web.gone(good.0).is_empty());
}

#[test]
fn whoever_does_not_take_his_messages_is_let_go() {
    let mut web = Web::new(quiet());
    let limits = Limits { waiting: 100_000, ..Limits::default() };
    web.add(Link::server(&Key::new().unwrap(), limits).unwrap());
    let at = web.add(Link::client(&Key::new().unwrap(), Limits::default()));
    web.connect(at, 0);
    web.run(Duration::from_secs(2));
    let client = web.arrived(0)[0];
    web.net.cut = true;
    let sent = (0..1000).take_while(|_| web.send(0, client, Channel::Bulk, &[1; 10_000])).count();
    assert!(sent < 1000, "{sent}");
    web.run(Duration::from_secs(1));
    assert_eq!(web.gone(0), ["the connection is too slow"]);
}
