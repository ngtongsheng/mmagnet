//! The VPN lock: its part of the queue's title and its modal over the queue.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;
use rsmagnet::worker::ipc::NetworkState;

use super::super::app::{App, Network, Screen, VpnDialog};
use super::super::clicks::Regions;
use super::super::input::Action;
use super::super::text::{fit, shown};
use super::super::theme;
use super::super::widgets::{highlight, list_modal};

/// The adapters and "Off" in sight at once, if the window is high enough.
const LIST_ROWS: usize = 8;
/// The columns that say what a row is: "current, not connected".
const WORDS: u16 = 22;
/// The columns of the panel's own title and of the gap to the totals.
const TITLE: usize = 11;
/// The columns of a name that the totals give way for.
const NAME_WANTED: usize = 20;

/// What the title says about the lock: words, then the adapter. Nothing without a lock.
fn status(network: Option<&Network>) -> Option<(&'static str, Option<String>, Color)> {
    let status = match network? {
        Network::Known(status) => status,
        Network::Unknown => return Some(("VPN lock: state unknown", None, theme::HELD)),
    };
    let name = status.vpn_adapter.as_deref().map(shown);
    match (&status.state, name) {
        (NetworkState::Open, _) => None,
        (NetworkState::Locked { .. }, name) => Some(("VPN: ", name, theme::ACCENT)),
        (NetworkState::Held { .. }, Some(name)) => {
            Some(("VPN lock: waiting for ", Some(name), theme::HELD))
        }
        // The setting cannot be read, so there is no name.
        (NetworkState::Held { .. }, None) => Some(("VPN lock: downloads wait", None, theme::HELD)),
    }
}

/// Puts the state of the lock and the total speeds on the top border. The upload total goes first if
/// there is no room, then both, then the middle of the name.
pub(super) fn titled(
    block: Block<'static>,
    network: Option<&Network>,
    [down, up]: [String; 2],
    width: u16,
) -> Block<'static> {
    let room = usize::from(width).saturating_sub(TITLE);
    let status = status(network);
    let wanted = status.as_ref().map_or(0, |(words, name, _)| {
        let name = name.as_deref().map_or(0, |name| Span::raw(name).width());
        words.len() + name.min(NAME_WANTED) + 3
    });
    let totals = [format!(" {down}  {up} "), format!(" {down} ")]
        .into_iter()
        .find(|totals| wanted + Span::raw(totals.as_str()).width() <= room)
        .unwrap_or_default();
    let name_room = room.saturating_sub(Span::raw(totals.as_str()).width());
    let block = block.title_top(Line::from(totals).fg(theme::ACCENT).right_aligned());
    let Some((words, name, color)) = status else {
        return block;
    };
    let name_room = name_room.saturating_sub(words.len() + 3);
    let name = name.map_or_else(String::new, |name| fit(&name, name_room));
    block.title_top(Line::from(format!(" {words}{name} ")).fg(color).bold())
}

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, app: &App) {
    let Screen::Vpn(dialog) = &app.screen else {
        return;
    };
    let rows = dialog.rows().min(LIST_ROWS);
    let problem = dialog.problem.as_deref();
    let area = list_modal(frame, regions, &dialog.modal, problem, rows);
    choices(frame, regions, area, dialog);
}

fn choices(frame: &mut Frame, regions: &mut Regions, area: Rect, dialog: &VpnDialog) {
    let Some(choices) = &dialog.choices else {
        let reading = Line::from("Reading the network adapters...").fg(theme::DIM);
        frame.render_widget(reading, area);
        return;
    };
    let off = ("Off".to_owned(), words(dialog.current.is_none(), None));
    let adapters = choices.iter().map(|choice| {
        let current = dialog.current.as_ref() == Some(&choice.name);
        let unusable = choice.problem.as_ref().map(|_| {
            if choice.connected {
                "unusable"
            } else {
                "not connected"
            }
        });
        (shown(&choice.name), words(current, unusable))
    });
    let visible = usize::from(area.height);
    let top = dialog.scroll.follow(dialog.row, dialog.rows(), visible);
    regions.on_wheel(area);
    let rows = std::iter::once(off).chain(adapters).enumerate();
    for ((index, (name, words)), y) in rows.skip(top).take(visible).zip(area.y..) {
        let row = Rect::new(area.x, y, area.width, 1);
        choice(frame, regions, row, &name, &words, index == dialog.row);
        regions.on_click(row, Action::ClickRow(index));
    }
}

fn words(current: bool, unusable: Option<&str>) -> String {
    let current = current.then_some("current");
    let words: Vec<_> = current.into_iter().chain(unusable).collect();
    words.join(", ")
}

fn choice(
    frame: &mut Frame,
    regions: &Regions,
    row: Rect,
    name: &str,
    words: &str,
    selected: bool,
) {
    if selected {
        highlight(frame, regions, row, true);
    } else if regions.hovers(row) {
        // `highlight` shows the pointer with the colour of a modal, which would not be seen here.
        let hovered = Style::new().bg(theme::HOVERED);
        frame.buffer_mut().set_style(row, hovered);
    }
    // The selection mark, a space, and a space at the right end.
    let width = row.width.saturating_sub(3);
    let name_width = width.saturating_sub(WORDS + 1);
    let place = Rect {
        x: row.x.saturating_add(2),
        width: name_width,
        ..row
    };
    let mut name = Span::raw(fit(name, usize::from(name_width)));
    if selected {
        name = name.bold();
    }
    frame.render_widget(name, place.intersection(row));
    let place = Rect {
        x: place.right().saturating_add(1),
        width: WORDS,
        ..row
    };
    let words = Line::from(words).fg(theme::DIM).right_aligned();
    frame.render_widget(words, place.intersection(row));
}
