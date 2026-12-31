//! Connections: whoever runs this brings the clock and the packets, and carries away what is to be sent.
//!
//! It is QUIC, by `quinn-proto`. Everything is encrypted. A server does not begin anything for an address before
//! it has answered from there, sends less when the way is full, and keeps going when an address changes. There are
//! two kinds of messages. Those on a [`Channel`] arrive, all of them and in their order. Packets may be lost or
//! come late, and are for what is out of date a moment later.

use crate::key::{self, Identity, Key};
use bytes::{Bytes, BytesMut};
use openwarband_words::{Words, say};
use quinn_proto::{
    ClientConfig, Connection, ConnectionError, ConnectionHandle, DatagramEvent, Dir, Endpoint,
    EndpointConfig, Event, IdleTimeout, ServerConfig, StreamEvent, StreamId, Transmit,
    TransportConfig, VarInt, WriteError,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
};
use rustls::pki_types::CertificateDer;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};

/// Messages that arrive in their order. Those of one channel do not wait for those of the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    /// What the game needs soon.
    Game,
    /// Large things.
    Bulk,
}

const CHANNELS: [Channel; 2] = [Channel::Game, Channel::Bulk];

/// Somebody at the other end. The number is never given to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PeerId(u64);

#[derive(Clone, Debug)]
pub enum Happening {
    /// A connection is there, and the other side has proved its key.
    Arrived {
        peer: PeerId,
        identity: Identity,
        address: SocketAddr,
    },
    Message {
        peer: PeerId,
        channel: Channel,
        bytes: Vec<u8>,
    },
    Packet {
        peer: PeerId,
        bytes: Bytes,
    },
    /// It is over. Messages that had not arrived will not. If the connection was lost and nobody has ended it,
    /// the other one may come back.
    Gone {
        peer: PeerId,
        why: Words,
        is_lost: bool,
    },
}

/// How much others may ask for.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub connections: usize,
    pub connections_by_address: usize,
    /// Bytes of one message that somebody sends here.
    pub message: usize,
    /// Bytes on one channel that wait until they are sent. Whoever does not take them is let go.
    pub waiting: usize,
    /// Without a sign of life for so long, a connection is over. It is longer than anybody needs to load a scene,
    /// because his game says nothing meanwhile. Whoever has loaded his is missed sooner, see [`Silence`].
    pub silence: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 256,
            connections_by_address: 16,
            message: 1 << 20,
            waiting: 1 << 24,
            silence: Duration::from_secs(60),
        }
    }
}

/// Notices when nothing comes from somebody any more who should be playing. It counts steps and not time, so that a
/// game that has stood still itself does not take others for gone.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Silence {
    heard: u64,
    steps: u32,
}

/// Ten seconds.
const MOST_SILENT: u32 = 600;

impl Silence {
    /// A step has passed. True once it has been silent for too long.
    pub fn step(&mut self, heard: u64) -> bool {
        self.steps = if heard == self.heard { self.steps + 1 } else { 0 };
        self.heard = heard;
        self.steps > MOST_SILENT
    }
}

/// Bytes on their way that nobody has confirmed, each way.
const WINDOW: u32 = 1 << 20;

/// Bytes of packets that wait until they are sent.
const PACKETS_WAITING: usize = 1 << 16;

/// Why a connection was closed from this side, by numbers of our own.
const LEAVES: u32 = 0;
const MISBEHAVES: u32 = 1;
const MISSED: u32 = 2;

struct Outgoing {
    stream: Option<StreamId>,
    queue: VecDeque<u8>,
}

struct Peer {
    id: PeerId,
    connection: Connection,
    is_there: bool,
    outgoing: [Outgoing; 2],
    /// What has come of messages that are not whole yet.
    incoming: BTreeMap<StreamId, Vec<u8>>,
    /// Packets that have come from him.
    heard: u64,
    /// Said once it is over, with whether it was lost.
    why: Option<(Words, bool)>,
}

/// All connections over one socket.
pub struct Link {
    endpoint: Endpoint,
    limits: Limits,
    transport: Arc<TransportConfig>,
    key: Key,
    peers: HashMap<ConnectionHandle, Peer>,
    handles: HashMap<PeerId, ConnectionHandle>,
    count: u64,
    happened: VecDeque<Happening>,
    packets: Vec<(SocketAddr, Vec<u8>)>,
}

fn transport(limits: &Limits) -> TransportConfig {
    let mut config = TransportConfig::default();
    let silence = IdleTimeout::try_from(limits.silence).unwrap_or(VarInt::from_u32(10_000).into());
    config
        .max_idle_timeout(Some(silence))
        .keep_alive_interval(Some(limits.silence / 4))
        // Each side opens one for each channel, and that is all.
        .max_concurrent_bidi_streams(VarInt::from_u32(0))
        .max_concurrent_uni_streams(VarInt::from_u32(CHANNELS.len() as u32))
        .stream_receive_window(VarInt::from_u32(WINDOW))
        .receive_window(VarInt::from_u32(WINDOW * 2))
        .send_window(u64::from(WINDOW) * 2)
        .datagram_receive_buffer_size(Some(1 << 18))
        .datagram_send_buffer_size(PACKETS_WAITING)
        // Each packet is sent by itself.
        .enable_segmentation_offload(false);
    config
}

/// Something about the configuration that cannot be. It only happens if the key is broken.
fn broken(error: impl std::fmt::Display) -> Words {
    say!("the key cannot be used: {error}", "密钥不能用：{error}")
}

impl Link {
    /// Waits for others.
    pub fn server(key: &Key, limits: Limits) -> Result<Self, Words> {
        let config = key::server(key).map_err(broken)?;
        let config = QuicServerConfig::try_from(config).map_err(broken)?;
        let mut server = ServerConfig::with_crypto(Arc::new(config));
        let transport = Arc::new(transport(&limits));
        server
            .transport_config(transport.clone())
            .max_incoming(limits.connections)
            .incoming_buffer_size(1 << 14)
            .incoming_buffer_size_total(1 << 20);
        Ok(Self::new(key, limits, transport, Some(Arc::new(server))))
    }

    /// Only goes to others.
    pub fn client(key: &Key, limits: Limits) -> Self {
        let transport = Arc::new(transport(&limits));
        Self::new(key, limits, transport, None)
    }

    fn new(
        key: &Key,
        limits: Limits,
        transport: Arc<TransportConfig>,
        server: Option<Arc<ServerConfig>>,
    ) -> Self {
        let mut config = EndpointConfig::default();
        // Every packet of a connection can be told from a question for servers by its first byte.
        config.grease_quic_bit(false);
        Self {
            endpoint: Endpoint::new(Arc::new(config), server, false, None),
            limits,
            transport,
            key: key.clone(),
            peers: HashMap::new(),
            handles: HashMap::new(),
            count: 0,
            happened: VecDeque::new(),
            packets: vec![],
        }
    }

    /// Goes to a server. [`Happening::Arrived`] or [`Happening::Gone`] says what came of it.
    pub fn connect(&mut self, now: Instant, address: SocketAddr) -> Result<PeerId, Words> {
        let config = key::client(&self.key).map_err(broken)?;
        self.connect_with(now, address, config)
    }

    fn connect_with(
        &mut self,
        now: Instant,
        address: SocketAddr,
        config: rustls::ClientConfig,
    ) -> Result<PeerId, Words> {
        let config = QuicClientConfig::try_from(config).map_err(broken)?;
        let mut client = ClientConfig::new(Arc::new(config));
        client.transport_config(self.transport.clone());
        let begun = self.endpoint.connect(now, client, address, "openwarband");
        let (handle, connection) = begun.map_err(|error| {
            say!("{address} cannot be reached: {error}", "连不到 {address}：{error}")
        })?;
        Ok(self.add(handle, connection))
    }

    fn add(&mut self, handle: ConnectionHandle, connection: Connection) -> PeerId {
        self.count += 1;
        let id = PeerId(self.count);
        let outgoing = CHANNELS.map(|_| Outgoing { stream: None, queue: VecDeque::new() });
        let incoming = BTreeMap::new();
        let peer =
            Peer { id, connection, is_there: false, outgoing, incoming, heard: 0, why: None };
        self.peers.insert(handle, peer);
        self.handles.insert(id, handle);
        id
    }

    /// Takes in a packet from the socket.
    pub fn receive(&mut self, now: Instant, from: SocketAddr, bytes: &[u8]) {
        let mut answer = vec![];
        let event = self.endpoint.handle(now, from, None, None, BytesMut::from(bytes), &mut answer);
        match event {
            Some(DatagramEvent::ConnectionEvent(handle, event)) => {
                if let Some(peer) = self.peers.get_mut(&handle) {
                    peer.heard += 1;
                    peer.connection.handle_event(event);
                }
            }
            Some(DatagramEvent::Response(transmit)) => self.carry(&transmit, answer),
            Some(DatagramEvent::NewConnection(incoming)) => {
                let same = |peer: &&Peer| ip(peer.connection.remote_address()) == ip(from);
                let by_address = self.peers.values().filter(same).count();
                let is_full = self.peers.len() >= self.limits.connections
                    || by_address >= self.limits.connections_by_address;
                if is_full {
                    let transmit = self.endpoint.refuse(incoming, &mut answer);
                    return self.carry(&transmit, answer);
                }
                // Whoever only says that he is at this address does not get any further.
                if !incoming.remote_address_validated() && incoming.may_retry() {
                    if let Ok(transmit) = self.endpoint.retry(incoming, &mut answer) {
                        self.carry(&transmit, answer);
                    }
                    return;
                }
                match self.endpoint.accept(incoming, now, &mut answer, None) {
                    Ok((handle, connection)) => _ = self.add(handle, connection),
                    Err(error) => {
                        if let Some(transmit) = error.response {
                            self.carry(&transmit, answer);
                        }
                    }
                }
            }
            None => {}
        }
    }

    fn carry(&mut self, transmit: &Transmit, bytes: Vec<u8>) {
        self.packets.push((transmit.destination, bytes[..transmit.size].to_vec()));
    }

    /// Lets everything go on that is due, and puts together what is to be sent.
    pub fn step(&mut self, now: Instant) {
        let handles: Vec<_> = self.peers.keys().copied().collect();
        for handle in handles {
            self.step_peer(now, handle);
        }
    }

    fn step_peer(&mut self, now: Instant, handle: ConnectionHandle) {
        let Some(peer) = self.peers.get_mut(&handle) else { return };
        if peer.connection.poll_timeout().is_some_and(|due| due <= now) {
            peer.connection.handle_timeout(now);
        }
        while let Some(event) = peer.connection.poll() {
            peer.hear(event, &self.limits, &mut self.happened, now);
        }
        peer.write();
        while let Some(event) = peer.connection.poll_endpoint_events() {
            if let Some(event) = self.endpoint.handle_event(handle, event) {
                peer.connection.handle_event(event);
            }
        }
        loop {
            let mut bytes = vec![];
            let Some(transmit) = peer.connection.poll_transmit(now, 1, &mut bytes) else { break };
            self.packets.push((transmit.destination, bytes[..transmit.size].to_vec()));
        }
        // Closing may have asked for more.
        while let Some(event) = peer.connection.poll_endpoint_events() {
            _ = self.endpoint.handle_event(handle, event);
        }
        if let Some((why, is_lost)) = peer.why.take() {
            self.happened.push_back(Happening::Gone { peer: peer.id, why, is_lost });
        }
        if peer.connection.is_drained() {
            self.handles.remove(&peer.id);
            self.peers.remove(&handle);
        }
    }

    /// What has happened since the last time.
    pub fn take(&mut self) -> impl Iterator<Item = Happening> + '_ {
        self.happened.drain(..)
    }

    /// Packets for the socket, with their addresses.
    pub fn packets(&mut self) -> impl Iterator<Item = (SocketAddr, Vec<u8>)> + '_ {
        self.packets.drain(..)
    }

    /// Sends a message that arrives. False if the other one is not there, or has not taken so much that he is let
    /// go now.
    pub fn send(&mut self, now: Instant, to: PeerId, channel: Channel, bytes: &[u8]) -> bool {
        let waiting = self.limits.waiting;
        let Some(peer) = self.peer(to).filter(|peer| peer.is_there) else { return false };
        let queue = &mut peer.outgoing[channel as usize].queue;
        if queue.len() + bytes.len() + 4 > waiting {
            peer.end(now, MISBEHAVES, say!("the connection is too slow", "连接太慢"));
            return false;
        }
        queue.extend((bytes.len() as u32).to_le_bytes());
        queue.extend(bytes);
        true
    }

    /// Sends something that may get lost. False if it is too long for one packet, see [`Self::room`].
    pub fn toss(&mut self, to: PeerId, bytes: Vec<u8>) -> bool {
        let Some(peer) = self.peer(to).filter(|peer| peer.is_there) else { return false };
        peer.connection.datagrams().send(bytes.into(), true).is_ok()
    }

    /// How many packets have come from him. Whoever is there sends some all the time.
    pub fn heard(&self, from: PeerId) -> u64 {
        self.handles.get(&from).and_then(|handle| self.peers.get(handle)).map_or(0, |own| own.heard)
    }

    /// Whether all packets for him have left.
    pub fn is_clear(&mut self, to: PeerId) -> bool {
        let room = self.peer(to).map(|peer| peer.connection.datagrams().send_buffer_space());
        // The library keeps a little of it for its own list.
        room.is_some_and(|room| room + 256 >= PACKETS_WAITING)
    }

    /// The bytes that fit into one packet.
    pub fn room(&mut self, to: PeerId) -> usize {
        self.peer(to).and_then(|peer| peer.connection.datagrams().max_size()).unwrap_or(0)
    }

    /// How long a message takes there and back.
    pub fn delay(&self, to: PeerId) -> Option<Duration> {
        let peer = self.peers.get(self.handles.get(&to)?)?;
        Some(peer.connection.rtt())
    }

    /// Takes a connection for lost. If the other side is still there, it is told, and may come back.
    pub(crate) fn miss(&mut self, now: Instant, peer: PeerId) {
        if let Some(peer) = self.peer(peer) {
            let why = say!("the other side does not answer", "对方没有回应");
            peer.end(now, MISSED, why.clone());
            peer.why = Some((why, true));
        }
    }

    /// Ends a connection. The other side is told why.
    pub fn close(&mut self, now: Instant, peer: PeerId, why: Words) {
        if let Some(peer) = self.peer(peer) {
            peer.end(now, LEAVES, why);
        }
    }

    /// When [`Self::step`] has to run at the latest.
    pub fn due(&mut self) -> Option<Instant> {
        self.peers.values_mut().filter_map(|peer| peer.connection.poll_timeout()).min()
    }

    fn peer(&mut self, id: PeerId) -> Option<&mut Peer> {
        self.peers.get_mut(self.handles.get(&id)?)
    }
}

/// An address without its port. All addresses of one network of IPv6 are one, since anybody has many.
fn ip(address: SocketAddr) -> IpAddr {
    match address.ip().to_canonical() {
        IpAddr::V6(own) => IpAddr::V6((u128::from(own) >> 64 << 64).into()),
        own => own,
    }
}

impl Peer {
    fn end(&mut self, now: Instant, code: u32, why: Words) {
        if self.why.is_none() && !self.connection.is_closed() {
            // Both languages, since nobody knows which one the other side reads.
            let told = Bytes::from(format!("{}\n{}", why.en, why.zh));
            self.connection.close(now, VarInt::from_u32(code), told);
            self.why = Some((why, false));
        }
        self.is_there = false;
    }

    fn hear(
        &mut self,
        event: Event,
        limits: &Limits,
        happened: &mut VecDeque<Happening>,
        now: Instant,
    ) {
        match event {
            Event::Connected => {
                let shown = self.connection.crypto_session().peer_identity();
                let shown = shown.and_then(|own| own.downcast::<Vec<CertificateDer>>().ok());
                let Some(identity) = shown.and_then(|own| Identity::shown(&own)) else {
                    return self.end(
                        now,
                        MISBEHAVES,
                        say!("it has shown no key", "对方没有出示密钥"),
                    );
                };
                for (own, channel) in self.outgoing.iter_mut().zip(CHANNELS) {
                    own.stream = self.connection.streams().open(Dir::Uni);
                    if let Some(stream) = own.stream {
                        // What the game needs goes first.
                        let priority = -(channel as i32);
                        _ = self.connection.send_stream(stream).set_priority(priority);
                    }
                }
                self.is_there = true;
                let address = self.connection.remote_address();
                happened.push_back(Happening::Arrived { peer: self.id, identity, address });
            }
            Event::ConnectionLost { reason } => {
                if self.is_there
                    || self.why.is_none() && !matches!(reason, ConnectionError::LocallyClosed)
                {
                    let is_lost = match &reason {
                        ConnectionError::ApplicationClosed(closed) => {
                            closed.error_code == VarInt::from_u32(MISSED)
                        }
                        _ => true,
                    };
                    self.why = Some((reason_of(&reason), is_lost));
                }
                self.is_there = false;
            }
            Event::Stream(StreamEvent::Opened { dir: Dir::Uni }) => {
                while let Some(stream) = self.connection.streams().accept(Dir::Uni) {
                    self.incoming.insert(stream, vec![]);
                    self.read(stream, limits, happened, now);
                }
            }
            Event::Stream(StreamEvent::Readable { id }) => self.read(id, limits, happened, now),
            Event::DatagramReceived => {
                while let Some(bytes) = self.connection.datagrams().recv() {
                    if self.is_there {
                        happened.push_back(Happening::Packet { peer: self.id, bytes });
                    }
                }
            }
            _ => {}
        }
    }

    fn read(
        &mut self,
        stream: StreamId,
        limits: &Limits,
        happened: &mut VecDeque<Happening>,
        now: Instant,
    ) {
        let Some(channel) = CHANNELS.get(stream.index() as usize).copied() else { return };
        let Some(buffer) = self.incoming.get_mut(&stream) else { return };
        let mut from = self.connection.recv_stream(stream);
        let Ok(mut chunks) = from.read(true) else { return };
        while let Ok(Some(chunk)) = chunks.next(usize::MAX) {
            buffer.extend_from_slice(&chunk.bytes);
        }
        _ = chunks.finalize();
        let (mut at, mut fits) = (0, true);
        while let Some(length) = buffer[at..].first_chunk::<4>() {
            let length = u32::from_le_bytes(*length) as usize;
            if length > limits.message {
                fits = false;
                break;
            }
            let Some(bytes) = buffer.get(at + 4..at + 4 + length) else { break };
            let (peer, bytes) = (self.id, bytes.to_vec());
            happened.push_back(Happening::Message { peer, channel, bytes });
            at += 4 + length;
        }
        buffer.drain(..at);
        if !fits {
            self.end(
                now,
                MISBEHAVES,
                say!("it has sent too large a message", "对方发来的消息太大"),
            );
        }
    }

    /// Hands as much to the connection as it takes.
    fn write(&mut self) {
        for own in &mut self.outgoing {
            let Some(stream) = own.stream else { continue };
            while !own.queue.is_empty() {
                let (front, _) = own.queue.as_slices();
                match self.connection.send_stream(stream).write(front) {
                    Ok(count) => _ = own.queue.drain(..count),
                    Err(WriteError::Blocked) => break,
                    Err(_) => {
                        own.queue.clear();
                        break;
                    }
                }
            }
        }
    }
}

/// Why a connection is over, for the player.
fn reason_of(reason: &ConnectionError) -> Words {
    match reason {
        ConnectionError::ApplicationClosed(closed) => {
            let told = String::from_utf8_lossy(&closed.reason).into_owned();
            let (en, zh) = told.split_once('\n').unwrap_or((&told, &told));
            let cut = |text: &str| text.chars().filter(|c| !c.is_control()).take(300).collect();
            Words { en: cut(en), zh: cut(zh) }
        }
        ConnectionError::TimedOut => say!("the other side does not answer", "对方没有回应"),
        ConnectionError::Reset => say!("the other side has begun anew", "对方重新启动了"),
        ConnectionError::ConnectionClosed(closed) if closed.error_code == other_version() => say!(
            "the server runs another version of OpenWarband; both need the same one",
            "服务器用的是另一个版本的 OpenWarband，两边要一样"
        ),
        ConnectionError::ConnectionClosed(closed) if closed.error_code == refused() => {
            say!("the server is full", "服务器满了")
        }
        reason => say!("the connection is broken: {reason}", "连接断了：{reason}"),
    }
}

/// `no_application_protocol` of TLS: there is no version that both sides speak.
fn other_version() -> quinn_proto::TransportErrorCode {
    quinn_proto::TransportErrorCode::crypto(120)
}

fn refused() -> quinn_proto::TransportErrorCode {
    quinn_proto::TransportErrorCode::CONNECTION_REFUSED
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{
        SignatureScheme,
        client::ResolvesClientCert,
        sign::{CertifiedKey, SigningKey},
    };

    /// Shows a certificate whatever key belongs to it, as somebody would who has changed his program.
    #[derive(Debug)]
    struct Shows(Arc<CertifiedKey>);

    impl ResolvesClientCert for Shows {
        fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
            Some(self.0.clone())
        }

        fn has_certs(&self) -> bool {
            true
        }
    }

    /// Who comes in at a server with this certificate and this key.
    fn arrives(certificate: &Key, signs: Arc<dyn SigningKey>) -> Vec<Identity> {
        let places: [SocketAddr; 2] = [([10, 0, 0, 1], 1).into(), ([10, 0, 0, 2], 2).into()];
        let limits = Limits::default();
        let mut server = Link::server(&Key::new().unwrap(), limits).unwrap();
        let mut client = Link::client(certificate, limits);
        let mut now = Instant::now();
        let mut config = key::client(certificate).unwrap();
        let shown = CertifiedKey::new(certificate.chain().0, signs);
        config.client_auth_cert_resolver = Arc::new(Shows(Arc::new(shown)));
        client.connect_with(now, places[0], config).unwrap();
        let mut came = vec![];
        for _ in 0..200 {
            now += Duration::from_millis(10);
            client.step(now);
            client.packets().for_each(|(_, bytes)| server.receive(now, places[1], &bytes));
            server.step(now);
            server.packets().for_each(|(_, bytes)| client.receive(now, places[0], &bytes));
            came.extend(server.take().filter_map(|own| match own {
                Happening::Arrived { identity, .. } => Some(identity),
                _ => None,
            }));
        }
        came
    }

    /// A certificate is no secret, since its owner shows it to every server. Without its key it is worth nothing.
    #[test]
    fn nobody_comes_in_as_somebody_else() {
        let (victim, thief) = (Key::new().unwrap(), Key::new().unwrap());
        assert_eq!(arrives(&victim, victim.signs()), [victim.identity()]);
        assert_eq!(arrives(&victim, thief.signs()), []);
    }
}
