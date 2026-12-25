//! Choosing files as a folder tree, before a download and to change a job later.

use mmagnet::text::size;
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::super::app::{Picker, Target};
use super::super::clicks::Regions;
use super::super::file_tree::{Kind, Row, Tick};
use super::super::input::Action;
use super::super::modal::Button;
use super::super::text::{fit, folded, shown};
use super::super::theme;
use super::super::widgets::{highlight, panel};
use super::{View, cell};

/// The columns of a size and of the note on a file.
const SIZE: u16 = 10;
const HELD: u16 = 12;
/// A box and the space after it. One level of folders is as deep.
const BOX: u16 = 4;
/// The borders and the space around a title.
const TITLE_EDGES: usize = 4;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, area: Rect, picker: &Picker) -> View {
    let [_, list, _, total, detail] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(4),
    ])
    .areas(area);
    let (what, apply) = match picker.target {
        Target::New { .. } => ("Choose files", "Download"),
        Target::Job(_) => ("Change files", "Apply"),
    };
    let name_room = usize::from(area.width).saturating_sub(TITLE_EDGES + what.len() + 2);
    let title = format!("{what}: {}", fit(&shown(&picker.name), name_room));

    tree(frame, regions, list, picker);

    let summary = picker.tree.summary();
    let mut line = vec![Span::from(format!(
        "{} of {} files, {}",
        summary.picked,
        summary.files,
        size(summary.bytes)
    ))];
    if summary.held > 0 {
        let held = format!(", {} will be held", summary.held);
        line.push(Span::styled(held, theme::HELD));
    }
    let place = cell(total, 2, 0, total.width.saturating_sub(4));
    frame.render_widget(Line::from(line).bold(), place);

    let detail = detail.inner(Margin::new(2, 0));
    if let Some(row) = picker.tree.row(picker.row) {
        let path = shown(&picker.tree.path(picker.row));
        let mut lines = folded(&path, usize::from(detail.width), 2);
        if let Kind::File { held, junk } = row.kind {
            if held {
                let why = "Not on the allowlist: it stays in quarantine until you release it.";
                lines.push(why.into());
            }
            if let Some(reason) = junk {
                lines.push(format!("Likely junk, {}.", reason.words()).into());
            }
        }
        let selected = Paragraph::new(lines).wrap(Wrap { trim: false });
        frame.render_widget(selected.fg(theme::DIM), detail);
    }

    let button = |label, key, action| Button {
        label,
        key,
        danger: false,
        action,
    };
    let last = if summary.picked == 0 {
        button("Pick a file", KeyCode::Enter, Action::Nothing)
    } else {
        button(apply, KeyCode::Enter, Action::Apply)
    };
    let buttons = vec![
        button("Back", KeyCode::Esc, Action::Back),
        button("All", KeyCode::Char('a'), Action::PickAll(true)),
        button("None", KeyCode::Char('n'), Action::PickAll(false)),
        last,
    ];
    View {
        block: panel(&title),
        buttons,
    }
}

/// Only the rows on screen are built, so a torrent of thousands of files draws as fast as a small one.
fn tree(frame: &mut Frame, regions: &mut Regions, area: Rect, picker: &Picker) {
    let rows = picker.tree.len();
    let visible = usize::from(area.height);
    let top = picker.scroll.follow(picker.row, rows, visible);
    regions.on_wheel(area);
    for (at, y) in (top..rows).zip(area.y..area.bottom()) {
        let Some(row) = picker.tree.row(at) else {
            break;
        };
        let place = Rect::new(area.x, y, area.width, 1);
        let selected = at == picker.row;
        highlight(frame, regions, place, selected);
        regions.on_click(place, Action::ClickRow(at));
        // The selection mark, a space, and a space at the right end.
        let inner = Rect {
            x: place.x + 2,
            width: place.width.saturating_sub(3),
            ..place
        };
        draw_row(frame, regions, inner, at, &row, selected);
    }
}

fn draw_row(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    at: usize,
    row: &Row<'_>,
    selected: bool,
) {
    let width = area.width;
    // Deep folders stop moving right, so their names stay readable.
    let indent = u16::try_from(row.depth).unwrap_or(u16::MAX);
    let indent = indent.saturating_mul(BOX).min(width / 3);
    let (mark, color, text) = match row.tick {
        Tick::On => ("[x]", theme::ACCENT, theme::TEXT),
        Tick::Partly => ("[-]", theme::ACCENT, theme::TEXT),
        Tick::Off => ("[ ]", theme::DIM, theme::DIM),
    };
    let mark = Line::from(mark).fg(color).bold();
    frame.render_widget(mark, cell(area, indent, 0, 3));

    let label = indent + BOX;
    let name_width = width.saturating_sub(label + SIZE + HELD + 2);
    let mut style = Style::new().fg(text);
    if selected || matches!(row.kind, Kind::Folder { .. }) {
        style = style.bold();
    }
    let name = shown(row.name);
    let name = match row.kind {
        Kind::Folder { folded } => {
            regions.on_click(cell(area, label, 0, 2), Action::FlipFold(at));
            format!("{} {name}", if folded { "▸" } else { "▾" })
        }
        Kind::File { .. } => name,
    };
    let name = Span::styled(fit(&name, usize::from(name_width)), style);
    frame.render_widget(name, cell(area, label, 0, name_width));

    let bytes = Line::from(size(row.size)).fg(theme::DIM).right_aligned();
    let place = cell(area, width.saturating_sub(HELD + 1 + SIZE), 0, SIZE);
    frame.render_widget(bytes, place);
    let note = match row.kind {
        Kind::File { held: true, .. } => Some(("will be held", theme::HELD)),
        Kind::File { junk: Some(_), .. } => Some(("likely junk", theme::DIM)),
        _ => None,
    };
    if let Some((note, color)) = note {
        let note = Line::from(note).fg(color);
        frame.render_widget(note, cell(area, width.saturating_sub(HELD), 0, HELD));
    }
}
