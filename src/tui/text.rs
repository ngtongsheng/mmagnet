//! Fits text from strangers onto the screen.

use ratatui::text::{Line, Span};
use rsmagnet::text::printable;

/// Text on one line, without hidden characters. Runs of spaces become one, so none can push the end
/// of a name out of sight.
pub fn shown(text: &str) -> String {
    printable(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Cuts from the middle, so the end of a name, where the extension is, stays visible.
pub fn fit(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_owned();
    }
    let room = width.saturating_sub(1);
    let reversed = leading(text.chars().rev(), room.div_ceil(2));
    let tail: String = reversed.chars().rev().collect();
    let head = leading(text.chars(), room.saturating_sub(Span::raw(&tail).width()));
    format!("{head}…{tail}")
}

/// Breaks text into at most `rows` lines at any character, so that nothing is lost at the edges: the
/// middle is cut out if it does not fit.
pub fn folded(text: &str, width: usize, rows: usize) -> Vec<Line<'static>> {
    // A wide character can leave the last column of a row unused.
    let cut = fit(text, (width * rows).saturating_sub(rows));
    let mut rest = cut.as_str();
    let mut lines = Vec::new();
    while !rest.is_empty() && lines.len() < rows {
        let line = leading(rest.chars(), width);
        if line.is_empty() {
            break;
        }
        rest = &rest[line.len()..];
        lines.push(Line::from(line));
    }
    lines
}

/// As many of the characters as fit into `room` columns.
pub fn leading(chars: impl Iterator<Item = char>, mut room: usize) -> String {
    let fits = |c: &char| {
        let left = room.checked_sub(Span::raw(c.to_string()).width());
        room = left.unwrap_or(0);
        left.is_some()
    };
    chars.take_while(fits).collect()
}

#[cfg(test)]
mod tests;
