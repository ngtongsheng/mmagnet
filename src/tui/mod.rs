//! The terminal interface: a client of the background worker, so closing it stops no download. It is
//! the only place that releases held files or picks files outside the allowlist.

mod app;
mod clicks;
#[cfg(test)]
mod fixtures;
mod input;
mod modal;
mod text;
mod theme;
mod view;
mod widgets;

use std::io::{self, stdout};
use std::panic;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, MouseEventKind,
};
use ratatui::crossterm::execute;
use rsmagnet::config::Config;
use rsmagnet::worker::ipc::{Request, Response};

use app::App;
use clicks::Regions;

/// How long to wait for input before looking for replies again.
const TICK: Duration = Duration::from_millis(100);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

type Answer = (Request, Result<Response, String>);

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
    let mut regions = Regions::default();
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
        terminal.draw(|frame| view::draw(frame, &app, &mut regions))?;
        read_input(&mut app, &mut regions, |request| {
            send(config, request, &answers)
        })?;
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

/// Handles all input that is waiting, so a pasted link is drawn once and not once per character.
fn read_input(
    app: &mut App,
    regions: &mut Regions,
    mut send: impl FnMut(Request),
) -> io::Result<()> {
    let mut wait = TICK;
    while !app.quit && event::poll(wait)? {
        wait = Duration::ZERO;
        let event = event::read()?;
        let asked = app.asking();
        if let Some(request) = input::handle(app, regions, &event) {
            send(request);
        }
        if app.asking() && !asked {
            // Keys and clicks from before a question is on screen must not answer it.
            while event::poll(Duration::ZERO)? {
                event::read()?;
            }
            break;
        }
        if matches!(&event, Event::Mouse(mouse) if matches!(mouse.kind, MouseEventKind::Down(_))) {
            // The next click belongs to what this one puts on screen.
            break;
        }
    }
    Ok(())
}
