//! A web server on this machine, for tests: the files of one folder, with byte ranges.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::thread;

const BLOCK: usize = 256 << 10;

/// How the server answers a request for some bytes of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// With exactly these bytes.
    Exact,
    /// With the whole file: the server knows no ranges.
    WholeFile,
    /// With one byte less.
    TooShort,
    /// The file does not exist.
    NotFound,
    /// With as many bytes, but all of them wrong.
    WrongData,
}

impl FromStr for Answers {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "exact" => Ok(Self::Exact),
            "whole-file" => Ok(Self::WholeFile),
            "too-short" => Ok(Self::TooShort),
            "not-found" => Ok(Self::NotFound),
            "wrong-data" => Ok(Self::WrongData),
            _ => Err(format!("no such way to answer: {name}")),
        }
    }
}

/// One request. The path is decoded and has no leading slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub path: String,
    pub first: u64,
    /// The last byte asked for, not one past it.
    pub last: u64,
}

/// Runs until the test program ends.
pub struct WebServer {
    address: SocketAddr,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl WebServer {
    pub fn start(folder: PathBuf, answers: Answers) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let address = listener.local_addr().expect("address");
        let asked = Arc::<Mutex<Vec<Asked>>>::default();
        let log = asked.clone();
        thread::spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                let (folder, log) = (folder.clone(), log.clone());
                // Ends with an error when the client hangs up in the middle of an answer.
                thread::spawn(move || serve(&stream, &folder, answers, &log));
            }
        });
        Self { address, asked }
    }

    /// Ends with a slash.
    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().expect("log").clone()
    }
}

/// Answers the requests of one connection.
fn serve(
    mut stream: &TcpStream,
    folder: &Path,
    answers: Answers,
    log: &Mutex<Vec<Asked>>,
) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let mut lines = BufReader::new(stream).lines();
    while let Some(request) = lines.next() {
        let request = request?;
        let mut range = None;
        for header in lines.by_ref() {
            let header = header?.to_ascii_lowercase();
            if header.is_empty() {
                break;
            }
            range = range.or_else(|| header.strip_prefix("range: bytes=").and_then(parse_range));
        }
        let path = request.split(' ').nth(1).unwrap_or_default();
        let path = decode(path.trim_start_matches('/'));
        let mut file = File::open(folder.join(&path)).ok();
        let size = match &file {
            Some(file) => file.metadata()?.len(),
            None => 0,
        };
        let (first, last) = range.unwrap_or((0, size.saturating_sub(1)));
        log.lock().expect("log").push(Asked { path, first, last });
        let Some(file) = file.as_mut().filter(|_| answers != Answers::NotFound) else {
            stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")?;
            continue;
        };
        if last >= size || first > last {
            stream.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n")?;
            continue;
        }
        let (start, length) = match answers {
            Answers::WholeFile => (0, size),
            Answers::TooShort => (first, last - first),
            _ => (first, last - first + 1),
        };
        let head = match answers {
            Answers::WholeFile => "200 OK".to_owned(),
            _ => format!("206 Partial Content\r\nContent-Range: bytes {first}-{last}/{size}"),
        };
        write!(
            stream,
            "HTTP/1.1 {head}\r\nContent-Length: {length}\r\n\r\n"
        )?;
        file.seek(SeekFrom::Start(start))?;
        send(stream, file.take(length), answers == Answers::WrongData)?;
    }
    Ok(())
}

fn send(mut stream: &TcpStream, mut content: impl Read, spoiled: bool) -> io::Result<()> {
    let mut block = vec![0; BLOCK];
    loop {
        let length = content.read(&mut block)?;
        if length == 0 {
            return Ok(());
        }
        if spoiled {
            block[..length].iter_mut().for_each(|byte| *byte ^= 0xff);
        }
        stream.write_all(&block[..length])?;
    }
}

fn parse_range(range: &str) -> Option<(u64, u64)> {
    let (first, last) = range.split_once('-')?;
    Some((first.parse().ok()?, last.parse().ok()?))
}

fn decode(path: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| byte == b'%');
        let code = code.and_then(|code| std::str::from_utf8(code).ok());
        if let Some(decoded) = code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            bytes.push(decoded);
            rest = &after[2..];
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).expect("a path in UTF-8")
}
