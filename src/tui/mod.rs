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
mod view;
mod widgets;

use std::io::{self, stdout};
use std::mem;
use std::panic;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use mmagnet::config::{Config, ConfigError, downloads_dir};
use mmagnet::settings::{
    AdapterChoice, Saved, SavedLock, SettingsChange, adapter_choices, save_vpn_lock,
};
use mmagnet::worker::ipc::{FailureKind, OLDER_WORKER, Request, Response};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use ratatui::crossterm::execute;

use app::App;
use clicks::Regions;

/// How long to wait for input before looking for replies again.
const TICK: Duration = Duration::from_millis(100);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

/// What a request's thread hands back.
enum Answer {
    Worker(Request, Result<Response, String>),
    Settings(Result<Saved, ConfigError>),
    /// The adapters of this PC and the one that `config.toml` names.
    Adapters(Result<Vec<AdapterChoice>, String>, Option<String>),
    Lock(Result<SavedLock, ConfigError>),
}

/// Runs until the user quits. The terminal is restored on an error, and on a panic by the hooks that
/// `open_terminal` installs. `opened` is what a click asked for, or why that was refused.
pub fn run(config: Config, opened: Option<Result<PathBuf, &str>>) -> io::Result<()> {
    let result =
        open_terminal().and_then(|mut terminal| event_loop(&mut terminal, &config, opened));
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

fn event_loop(
    terminal: &mut DefaultTerminal,
    config: &Config,
    opened: Option<Result<PathBuf, &str>>,
) -> io::Result<()> {
    let mut app = App::default();
    app.downloads = downloads_dir();
    let mut regions = Regions::default();
    let (answers, received) = mpsc::channel();
    if let Some(request) = opened.and_then(|target| app.open(target)) {
        send(config, request, &answers);
    }
    let mut listing = false;
    let mut listed_at: Option<Instant> = None;
    while !app.quit {
        for answer in received.try_iter() {
            // Show the effect of an action at once.
            match answer {
                Answer::Worker(Request::List, reply) => {
                    listing = false;
                    // Only a worker that just answered is asked, so none is started twice.
                    if reply.is_ok() {
                        send(config, Request::Network, &answers);
                    }
                    app.receive(&Request::List, reply);
                }
                // Asked with every list, so it is no reason to list again.
                Answer::Worker(Request::Network, reply) => {
                    app.receive(&Request::Network, reply);
                }
                Answer::Worker(request, reply) => {
                    listed_at = None;
                    app.receive(&request, reply);
                    if let Some(request) = app.follow_up.take() {
                        send(config, request, &answers);
                    }
                }
                Answer::Settings(saved) => {
                    listed_at = None;
                    app.settings_saved(saved);
                }
                Answer::Adapters(adapters, saved) => app.show_adapters(adapters, saved),
                Answer::Lock(saved) => {
                    listed_at = None;
                    app.lock_saved(saved);
                }
            }
        }
        if !listing && listed_at.is_none_or(|at| at.elapsed() >= REFRESH_INTERVAL) {
            send(config, Request::List, &answers);
            listing = true;
            listed_at = Some(Instant::now());
        }
        terminal.draw(|frame| view::draw(frame, &app, &mut regions))?;
        let now = Instant::now();
        input::read(&mut app, &mut regions, now, TICK, next_event, |request| {
            send(config, request, &answers)
        })?;
        if mem::take(&mut app.settings_wanted) {
            // Anew each time: the file can be edited by hand or by `config set`.
            app.show_settings(Config::load());
        }
        if let Some(change) = app.settings_to_save.take() {
            save_settings(change, &answers);
        }
        if mem::take(&mut app.vpn_wanted) {
            read_adapters(&answers);
        }
    }
    Ok(())
}

/// Writes the file first, and never starts a worker.
fn save_settings(change: SettingsChange, answers: &Sender<Answer>) {
    let answers = answers.clone();
    thread::spawn(move || {
        // Fails only if the interface has closed, and then nobody wants the answer.
        let _ = answers.send(Answer::Settings(change.save()));
    });
}

/// Windows may take a while to list them, so this has a thread of its own.
fn read_adapters(answers: &Sender<Answer>) {
    let answers = answers.clone();
    thread::spawn(move || {
        let adapters = adapter_choices().map_err(|e| format!("{e:#}"));
        // A file that cannot be read names none; a Save then says what is wrong with it.
        let saved = Config::load().ok().and_then(|config| config.vpn_adapter);
        // Fails only if the interface has closed, and then nobody wants the answer.
        let _ = answers.send(Answer::Adapters(adapters, saved));
    });
}

/// Each request has its own thread and connection, because one can take a minute (the file list of a
/// magnet link) and the screen must go on working.
fn send(config: &Config, request: Request, answers: &Sender<Answer>) {
    let config = config.clone();
    let answers = answers.clone();
    thread::spawn(move || {
        let answer = match request {
            // `config.toml` first, then a worker that runs.
            Request::SetVpnLock { adapter } => Answer::Lock(save_vpn_lock(adapter.as_deref())),
            request => {
                let reply = mmagnet::worker::connect(&config)
                    .and_then(|mut client| client.request(&request))
                    .map_err(|e| format!("no background worker: {e}"))
                    .and_then(|reply| {
                        reply.map_err(|failure| match (&request, failure.kind) {
                            (
                                Request::FetchTorrent { .. } | Request::HashHeld { .. },
                                FailureKind::Invalid,
                            ) => OLDER_WORKER.to_owned(),
                            _ => failure.message,
                        })
                    });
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
