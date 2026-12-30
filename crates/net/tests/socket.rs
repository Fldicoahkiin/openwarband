//! A server and those who look for it, over the sockets of this machine.

use openwarband_net::{Key, Limits, Link, Search, Sign, Socket};
use std::{
    net::Ipv4Addr,
    thread::sleep,
    time::{Duration, Instant},
};

/// Waits until something has come about.
fn until(what: &str, mut done: impl FnMut(Instant) -> bool) {
    let begun = Instant::now();
    while !done(Instant::now()) {
        assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
        sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_server_is_found_and_reached() {
    let key = Key::new().unwrap();
    let mut server = Link::server(&key, Limits::default()).unwrap();
    let mut door = Socket::open((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let address = door.address().unwrap();
    let sign = Sign { name: "王 The Yard".into(), players: 3, most: 64, ..Sign::default() };

    let mut search = Search::new(vec![address]).unwrap();
    until("nobody answers", |now| {
        search.step(now);
        door.read(now, &mut server, Some(&sign));
        search.found().iter().any(|found| found.address == address)
    });
    // Others in this network may have answered, too.
    let found = search.found().iter().find(|found| found.address == address).unwrap();
    assert_eq!(found.sign, sign);

    let mut client = Link::client(&Key::new().unwrap(), Limits::default());
    let mut socket = Socket::towards(address).unwrap();
    client.connect(Instant::now(), address).unwrap();
    let mut arrived = 0;
    until("nobody arrives", |now| {
        for (socket, link) in [(&mut door, &mut server), (&mut socket, &mut client)] {
            socket.read(now, link, Some(&sign));
            link.step(now);
            socket.write(link);
            arrived += link.take().count();
        }
        arrived == 2
    });
}

/// Somebody who puts the address of another one on his question must not be able to flood him.
#[test]
fn a_short_question_has_no_answer() {
    let mut door = Socket::open((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let mut server = Link::server(&Key::new().unwrap(), Limits::default()).unwrap();
    let asks = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    asks.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let mut answer = [0; 2048];
    let mut ask = |length: usize| {
        let mut question = b"\x01OpenWarband?1".to_vec();
        question.resize(length, 0);
        asks.send_to(&question, door.address().unwrap()).unwrap();
        sleep(Duration::from_millis(50));
        door.read(Instant::now(), &mut server, Some(&Sign::default()));
        asks.recv(&mut answer).ok()
    };
    assert_eq!(ask(100), None);
    assert!(ask(512).is_some_and(|length| length <= 512));
}
