//! The terminal interface: a client of the background worker, so closing it stops no download. It is
//! the only place that releases held files or picks files outside the allowlist.

mod app;
mod clicks;
mod field;
mod file_tree;
#[cfg(test)]
mod fixtures;
mod input;
mod modal;
mod text;
mod theme;
mod torrents;
mod view;
mod widgets;

use std::io::{self, stdout};
use std::mem;
use std::panic;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;
use rsmagnet::config::{Config, ConfigError, downloads_dir};
use rsmagnet::settings::{Saved, SettingsChange};
use rsmagnet::worker::ipc::{Request, Response};

use app::App;
use clicks::Regions;

/// How long to wait for input before looking for replies again.
const TICK: Duration = Duration::from_millis(100);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

/// What a request's thread hands back.
enum Answer {
    Worker(Request, Result<Response, String>),
    Settings(Result<Saved, ConfigError>),
}

/// Runs until the user quits. The terminal is restored on an error, and on a panic by the hooks that
/// `open_terminal` installs.
pub fn run(config: Config) -> io::Result<()> {
    let result = open_terminal().and_then(|mut terminal| event_loop(&mut terminal, &config));
    // Before `restore`: on Windows this brings back the raw input mode that the capture replaced.
    let released = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result.and(released)
}

/// Ratatui does not know about the mouse capture, so it needs a panic hook of its own. A shell that
/// still gets mouse events prints garbage.
fn open_terminal() -> io::Result<DefaultTerminal> {
    let terminal = ratatui::try_init()?;
    let restore = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        // Nothing more can be done here, and the message of the panic matters more.
        let _ = execute!(stdout(), DisableMouseCapture);
        restore(panic);
    }));
    execute!(stdout(), EnableMouseCapture)?;
    Ok(terminal)
}

fn event_loop(terminal: &mut DefaultTerminal, config: &Config) -> io::Result<()> {
    let mut app = App::default();
    app.downloads = downloads_dir();
    let mut regions = Regions::default();
    let (answers, received) = mpsc::channel();
    let mut listing = false;
    let mut listed_at: Option<Instant> = None;
    while !app.quit {
        for answer in received.try_iter() {
            // Show the effect of an action at once.
            match answer {
                Answer::Worker(Request::List, reply) => {
                    listing = false;
                    app.receive(&Request::List, reply);
                }
                Answer::Worker(request, reply) => {
                    listed_at = None;
                    app.receive(&request, reply);
                }
                Answer::Settings(saved) => {
                    listed_at = None;
                    app.settings_saved(saved);
                }
            }
        }
        if !listing && listed_at.is_none_or(|at| at.elapsed() >= REFRESH_INTERVAL) {
            send(config, Request::List, &answers);
            listing = true;
            listed_at = Some(Instant::now());
        }
        terminal.draw(|frame| view::draw(frame, &app, &mut regions))?;
        input::read(&mut app, &mut regions, TICK, next_event, |request| {
            send(config, request, &answers)
        })?;
        if mem::take(&mut app.settings_wanted) {
            // Anew each time: the file can be edited by hand or by `config set`.
            app.show_settings(Config::load());
        }
    }
    Ok(())
}

/// Each request has its own thread and connection, because one can take a minute (the file list of a
/// magnet link) and the screen must go on working.
fn send(config: &Config, request: Request, answers: &Sender<Answer>) {
    let config = config.clone();
    let answers = answers.clone();
    thread::spawn(move || {
        let answer = match request {
            // Writes the file first, and never starts a worker.
            Request::SetLimits {
                upload_limit_kbps,
                max_active,
            } => {
                let change = SettingsChange {
                    upload_limit_kbps: Some(upload_limit_kbps.get()),
                    max_active: u32::try_from(max_active.get()).ok(),
                };
                Answer::Settings(change.save())
            }
            request => {
                let reply = rsmagnet::worker::connect(&config)
                    .and_then(|mut client| client.request(&request))
                    .map_err(|e| format!("no background worker: {e}"))
                    .and_then(|reply| reply.map_err(|failure| failure.message));
                Answer::Worker(request, reply)
            }
        };
        // Fails only if the interface has closed, and then nobody wants the answer.
        let _ = answers.send(answer);
    });
}

/// The next event of the terminal, if one arrives within `wait`.
fn next_event(wait: Duration) -> io::Result<Option<Event>> {
    event::poll(wait)?.then(event::read).transpose()
}
