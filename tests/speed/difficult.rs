//! A peer that behaves like those of a real swarm: it chokes, says nothing for a while, resets the
//! connection or is slow. Each of these can be had on its own. All times come from a seed, so that a
//! run can be repeated. Of the protocol only what a download needs is spoken, without extensions.

use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use librqbit::ByteBuf;
use librqbit_core::hash_id::Id20;
use librqbit_peer_protocol::{Handshake, Message, Piece, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, sleep_until};

/// Holds every message this peer sends, the largest being a block of 16 KiB.
const MESSAGE: usize = (16 << 10) + 64;
/// How much of a late block is made up for. A timer on Windows is coarser than a block takes.
const CATCH_UP: Duration = Duration::from_millis(50);

#[derive(Clone, Copy)]
pub struct Behaviour {
    pub bytes_per_second: u32,
    /// Only a peer with this has the last piece.
    pub last_piece: bool,
    /// Chokes again and again, and forgets every open request when it does.
    pub chokes: Option<Chokes>,
    /// How many of the open requests it still answers right after a choke.
    pub late_blocks: usize,
    /// How long it says nothing after its bitfield, before it unchokes.
    pub silence: Duration,
    /// Resets the connection, once, after this many blocks. It accepts again afterwards.
    pub reset_after: Option<u32>,
    /// Sends nothing more, once, after this many blocks, and leaves the connection open. It answers
    /// on the next one.
    pub mute_after: Option<u32>,
    /// How long it may send nothing before it sends a keepalive.
    pub keep_alive: Duration,
}

impl Behaviour {
    /// Has all pieces and does none of the above. Keepalives come about as often as BEP 3 says.
    pub fn plain(bytes_per_second: u32) -> Self {
        Self {
            bytes_per_second,
            last_piece: true,
            chokes: None,
            late_blocks: 0,
            silence: Duration::ZERO,
            reset_after: None,
            mute_after: None,
            keep_alive: Duration::from_secs(120),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Chokes {
    /// The shortest and the longest time from an unchoke to the next choke.
    pub after: (Duration, Duration),
    pub lasts: Duration,
}

/// A block: its piece and where it begins in it.
pub type Block = (u32, u32);

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Requested(Block),
    Served(Block),
    Choked,
    Unchoked,
    /// The client closed the connection, or it broke.
    Closed,
}

struct Peer {
    data: Arc<[u8]>,
    piece_length: u32,
    behaviour: Behaviour,
    seed: u64,
    has_reset: AtomicBool,
    was_mute: AtomicBool,
    events: UnboundedSender<Event>,
}

impl Peer {
    fn tell(&self, event: Event) {
        // Nobody listens in the benchmark.
        let _ = self.events.send(event);
    }
}

/// What the client wants.
enum Ask {
    Block(Request),
    Cancel(Request),
}

/// Starts a peer on `ip` that has `data`, cut into pieces of `piece_length`, and returns its address
/// and what happens on its connections. It runs as long as the runtime.
pub async fn start(
    ip: Ipv4Addr,
    data: Arc<[u8]>,
    piece_length: u32,
    behaviour: Behaviour,
    seed: u64,
) -> (SocketAddr, UnboundedReceiver<Event>) {
    let listener = TcpListener::bind((ip, 0)).await.expect("listen");
    let address = listener.local_addr().expect("listening");
    let (events, receiver) = mpsc::unbounded_channel();
    let peer = Arc::new(Peer {
        data,
        piece_length,
        behaviour,
        seed,
        has_reset: AtomicBool::new(false),
        was_mute: AtomicBool::new(false),
        events,
    });
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let peer = Arc::clone(&peer);
            tokio::spawn(async move {
                if serve(&peer, &mut stream).await.is_err() {
                    peer.tell(Event::Closed);
                }
            });
        }
    });
    (address, receiver)
}

/// Returns without an error when the peer itself resets the connection.
async fn serve(peer: &Peer, stream: &mut TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    if peer.behaviour.reset_after.is_some() && !peer.has_reset.load(Ordering::Relaxed) {
        // Makes the close at this end a reset.
        stream.set_zero_linger()?;
    }
    let (mut read, mut write) = stream.split();
    greet(peer, &mut read, &mut write).await?;
    let (asked, asks) = mpsc::unbounded_channel();
    tokio::select! {
        ended = listen(&mut read, asked) => ended,
        ended = upload(peer, &mut write, asks) => ended,
    }
}

/// The handshake and the bitfield.
async fn greet(peer: &Peer, read: &mut ReadHalf<'_>, write: &mut WriteHalf<'_>) -> io::Result<()> {
    let mut theirs = [0; 68];
    read.read_exact(&mut theirs).await?;
    let (theirs, _) = Handshake::deserialize(&theirs).map_err(io::Error::other)?;
    let mut id = *b"-difficult----------";
    id[12..].copy_from_slice(&peer.seed.to_be_bytes());
    let mut ours = Handshake::new(theirs.info_hash, Id20::new(id));
    // No extension protocol.
    ours.reserved = 0;
    let mut bytes = [0; 68];
    let length = ours.serialize_unchecked_len(&mut bytes);
    write.write_all(&bytes[..length]).await?;

    let pieces = peer.data.len().div_ceil(peer.piece_length as usize);
    let mut bits = vec![0; pieces.div_ceil(8)];
    let had = pieces - usize::from(!peer.behaviour.last_piece);
    for piece in 0..had {
        bits[piece / 8] |= 0x80 >> (piece % 8);
    }
    send(write, &Message::Bitfield(ByteBuf(&bits))).await
}

/// Passes on what the client asks for, until it closes the connection.
async fn listen(read: &mut ReadHalf<'_>, asked: UnboundedSender<Ask>) -> io::Result<()> {
    loop {
        let length = read.read_u32().await?;
        let mut message = vec![0; 4 + length as usize];
        message[..4].copy_from_slice(&length.to_be_bytes());
        read.read_exact(&mut message[4..]).await?;
        let ask = match Message::deserialize(&message, &[]) {
            Ok((Message::Request(request), _)) => Ask::Block(request),
            Ok((Message::Cancel(request), _)) => Ask::Cancel(request),
            // Nothing else matters to a peer that only uploads.
            _ => continue,
        };
        // Fails only when `upload` has ended, which ends this too.
        let _ = asked.send(ask);
    }
}

async fn upload(
    peer: &Peer,
    write: &mut WriteHalf<'_>,
    mut asks: UnboundedReceiver<Ask>,
) -> io::Result<()> {
    let behaviour = peer.behaviour;
    sleep(behaviour.silence).await;
    send(write, &Message::Unchoke).await?;
    peer.tell(Event::Unchoked);

    let mut random = Random::new(peer.seed);
    let mut queue = VecDeque::new();
    let mut choked = false;
    // When the peer chokes or unchokes next.
    let mut switch = behaviour
        .chokes
        .map(|chokes| Instant::now() + random.between(chokes.after));
    // When the next block may go.
    let mut due = Instant::now();
    let mut keep_alive = Instant::now() + behaviour.keep_alive;
    let mut served = 0;
    loop {
        tokio::select! {
            ask = asks.recv() => match ask {
                Some(Ask::Block(request)) => {
                    peer.tell(Event::Requested((request.index, request.begin)));
                    // BEP 3: what is asked for while choked is not answered.
                    if !choked {
                        queue.push_back(request);
                    }
                }
                Some(Ask::Cancel(cancel)) => queue.retain(|request: &Request| {
                    (request.index, request.begin) != (cancel.index, cancel.begin)
                }),
                None => return Err(io::ErrorKind::BrokenPipe.into()),
            },
            () = sleep_until(switch.unwrap_or_else(Instant::now)), if switch.is_some() => {
                choked = !choked;
                if choked {
                    send(write, &Message::Choke).await?;
                    peer.tell(Event::Choked);
                    for request in queue.drain(..).take(behaviour.late_blocks) {
                        send_block(peer, write, &request).await?;
                    }
                } else {
                    send(write, &Message::Unchoke).await?;
                    peer.tell(Event::Unchoked);
                }
                switch = behaviour.chokes.map(|chokes| {
                    let wait = if choked { chokes.lasts } else { random.between(chokes.after) };
                    Instant::now() + wait
                });
                keep_alive = Instant::now() + behaviour.keep_alive;
            }
            () = sleep_until(due), if !queue.is_empty() => {
                let Some(request) = queue.pop_front() else {
                    continue;
                };
                send_block(peer, write, &request).await?;
                let takes = f64::from(request.length) / f64::from(behaviour.bytes_per_second);
                due = due.max(Instant::now() - CATCH_UP) + Duration::from_secs_f64(takes);
                keep_alive = Instant::now() + behaviour.keep_alive;
                served += 1;
                if behaviour.reset_after == Some(served)
                    && !peer.has_reset.swap(true, Ordering::Relaxed)
                {
                    return Ok(());
                }
                if behaviour.mute_after == Some(served)
                    && !peer.was_mute.swap(true, Ordering::Relaxed)
                {
                    // `listen` notices when the client closes the connection.
                    std::future::pending::<()>().await;
                }
            }
            () = sleep_until(keep_alive) => {
                send(write, &Message::KeepAlive).await?;
                keep_alive = Instant::now() + behaviour.keep_alive;
            }
        }
    }
}

async fn send_block(peer: &Peer, write: &mut WriteHalf<'_>, request: &Request) -> io::Result<()> {
    let from = request.index as usize * peer.piece_length as usize + request.begin as usize;
    let block = &peer.data[from..from + request.length as usize];
    let piece = Piece::from_data(request.index, request.begin, block);
    send(write, &Message::Piece(piece)).await?;
    peer.tell(Event::Served((request.index, request.begin)));
    Ok(())
}

async fn send(write: &mut WriteHalf<'_>, message: &Message<'_>) -> io::Result<()> {
    let mut bytes = vec![0; MESSAGE];
    let length = message
        .serialize(&mut bytes, &Default::default)
        .map_err(io::Error::other)?;
    write.write_all(&bytes[..length]).await
}

/// An xorshift generator.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        // Spreads small seeds over all bits. Never zero, which the generator would not leave.
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn between(&mut self, (shortest, longest): (Duration, Duration)) -> Duration {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        shortest + (longest - shortest).mul_f64((self.0 % 1000) as f64 / 1000.0)
    }
}
