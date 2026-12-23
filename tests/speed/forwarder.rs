//! A TCP forwarder that makes a connection on this machine a distant one: all bytes arrive later, at
//! the rate at which they were sent.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const BLOCK: usize = 64 << 10;
/// Blocks on their way in one direction. Far more than a delay holds at any speed seen here.
const IN_FLIGHT: usize = 4096;

/// Listens on `ip` and passes every connection on to `target`, until the test program ends.
pub fn start(ip: Ipv4Addr, target: SocketAddr, delay: Duration) -> io::Result<SocketAddr> {
    let listener = TcpListener::bind((ip, 0))?;
    let address = listener.local_addr()?;
    thread::spawn(move || {
        while let Ok((client, _)) = listener.accept() {
            // The client sees the connection close, and the benchmark fails with it.
            if let Err(e) = connect(client, target, delay) {
                eprintln!("cannot forward to {target}: {e}");
            }
        }
    });
    Ok(address)
}

fn connect(client: TcpStream, target: SocketAddr, delay: Duration) -> io::Result<()> {
    let server = TcpStream::connect(target)?;
    client.set_nodelay(true)?;
    server.set_nodelay(true)?;
    pass(client.try_clone()?, server.try_clone()?, delay);
    pass(server, client, delay);
    Ok(())
}

/// One direction. Reading goes on while earlier blocks wait, so only the delay is added. Threads
/// and `thread::sleep`, because the timer of tokio is much coarser on Windows.
fn pass(mut from: TcpStream, mut to: TcpStream, delay: Duration) {
    let (sender, receiver) = mpsc::sync_channel::<(Instant, Vec<u8>)>(IN_FLIGHT);
    thread::spawn(move || {
        let mut block = vec![0; BLOCK];
        // Ends when this side closes or fails.
        while let Ok(length @ 1..) = from.read(&mut block) {
            let due = Instant::now() + delay;
            if sender.send((due, block[..length].to_vec())).is_err() {
                return;
            }
        }
    });
    thread::spawn(move || {
        for (due, block) in receiver {
            thread::sleep(due.saturating_duration_since(Instant::now()));
            if to.write_all(&block).is_err() {
                break;
            }
        }
        // Passes the close on. Fails only if the connection is gone already.
        let _ = to.shutdown(Shutdown::Write);
    });
}
