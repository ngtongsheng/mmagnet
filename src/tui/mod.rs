//! The terminal interface: a client of the background worker, so closing it stops no download. It is
//! the only place that releases held files or picks files outside the allowlist.

mod app;
#[cfg(test)]
mod fixtures;
mod input;
mod view;

use std::io;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};
use rsmagnet::config::Config;
use rsmagnet::worker::ipc::{Request, Response};

use app::App;

/// How long to wait for a key before looking for replies again.
const TICK: Duration = Duration::from_millis(100);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

type Answer = (Request, Result<Response, String>);

/// Runs until the user quits. The terminal is restored on an error, and on a panic by the hook that
/// `try_init` installs.
pub fn run(config: Config) -> io::Result<()> {
    let result = ratatui::try_init().and_then(|mut terminal| event_loop(&mut terminal, &config));
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, config: &Config) -> io::Result<()> {
    let mut app = App::default();
    let (answers, received) = mpsc::channel();
    let mut listing = false;
    let mut listed_at: Option<Instant> = None;
    while !app.quit {
        for (request, reply) in received.try_iter() {
            if request == Request::List {
                listing = false;
            } else {
                // Show the effect of the action at once.
                listed_at = None;
            }
            app.receive(&request, reply);
        }
        if !listing && listed_at.is_none_or(|at| at.elapsed() >= REFRESH_INTERVAL) {
            send(config, Request::List, &answers);
            listing = true;
            listed_at = Some(Instant::now());
        }
        terminal.draw(|frame| view::draw(frame, &app))?;
        read_keys(&mut app, |request| send(config, request, &answers))?;
    }
    Ok(())
}

/// Each request has its own thread and connection, because one can take a minute (the file list of a
/// magnet link) and the screen must go on working.
fn send(config: &Config, request: Request, answers: &Sender<Answer>) {
    let config = config.clone();
    let answers = answers.clone();
    thread::spawn(move || {
        let reply = rsmagnet::worker::connect(&config)
            .and_then(|mut client| client.request(&request))
            .map_err(|e| format!("no background worker: {e}"))
            .and_then(|reply| reply.map_err(|failure| failure.message));
        // Fails only if the interface has closed, and then nobody wants the answer.
        let _ = answers.send((request, reply));
    });
}

/// Handles all keys that are waiting, so a pasted link is drawn once and not once per character.
fn read_keys(app: &mut App, mut send: impl FnMut(Request)) -> io::Result<()> {
    let mut wait = TICK;
    while !app.quit && event::poll(wait)? {
        wait = Duration::ZERO;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        let asked = app.asking();
        if let Some(request) = input::handle(app, key) {
            send(request);
        }
        if app.asking() && !asked {
            // Keys typed or pasted before a question is on screen must not answer it.
            while event::poll(Duration::ZERO)? {
                event::read()?;
            }
            break;
        }
    }
    Ok(())
}
