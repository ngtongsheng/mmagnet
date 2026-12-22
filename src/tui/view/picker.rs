//! Choosing the files of a torrent before it is downloaded.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Row, Table, TableState, Wrap};
use rsmagnet::text::size;

use super::super::app::Picker;
use super::super::clicks::Regions;
use super::super::input::Action;
use super::super::modal::Button;
use super::super::text::{fit, folded, shown};
use super::super::theme;
use super::super::widgets::panel;
use super::View;

/// The selection mark in front of a row, and its columns.
const MARK: &str = "▌ ";
const MARK_WIDTH: u16 = 2;
/// The borders and the space around a title.
const TITLE_EDGES: u16 = 4;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, area: Rect, picker: &Picker) -> View {
    let [_, list, detail] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(5),
    ])
    .areas(area);
    let files = &picker.preview.files;
    let picked = files.iter().zip(&picker.picked).filter(|(_, p)| **p);
    let (count, bytes) = picked.fold((0, 0_u64), |(count, bytes), (file, _)| {
        (count + 1, bytes.saturating_add(file.size))
    });
    let summary = format!(" - {count} of {} picked, {}", files.len(), size(bytes));
    let title_room =
        usize::from(area.width.saturating_sub(TITLE_EDGES)).saturating_sub(summary.len());
    let title = format!("{}{summary}", fit(&shown(&picker.preview.name), title_room));

    // One space between columns.
    let name = list.width.saturating_sub(MARK_WIDTH + 3 + 10 + 12 + 4);
    let rows = files.iter().zip(&picker.picked).map(|(file, &picked)| {
        Row::new([
            if picked { "[x]" } else { "[ ]" }.to_owned(),
            size(file.size),
            fit(&shown(&file.path.join("/")), usize::from(name)),
            if file.allowlisted { "" } else { "will be held" }.to_owned(),
        ])
    });
    let widths = [3, 10, name, 12].map(Constraint::Length);
    let table = Table::new(rows, widths)
        .row_highlight_style(Style::new().bg(theme::SELECTED).bold())
        .highlight_symbol(MARK);
    let mut state = TableState::default().with_selected(picker.row);
    frame.render_stateful_widget(table, list, &mut state);
    regions.on_wheel(list);

    let mut lines = Vec::new();
    let detail = detail.inner(Margin::new(2, 0));
    if let Some(file) = files.get(picker.row) {
        lines.push("".into());
        lines.extend(folded(
            &shown(&file.path.join("/")),
            usize::from(detail.width),
            2,
        ));
        if !file.allowlisted {
            lines.push("Not on the allowlist: it stays in quarantine until you release it.".into());
        }
    }
    let selected = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(selected, detail);

    let buttons = vec![
        Button {
            label: "Back",
            key: KeyCode::Esc,
            danger: false,
            action: Action::Back,
        },
        Button {
            label: "Download",
            key: KeyCode::Enter,
            danger: false,
            action: Action::Download,
        },
    ];
    View {
        block: panel(&title),
        buttons,
    }
}
