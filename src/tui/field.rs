//! The text of a one-line text field and the caret in it.

use ratatui::text::Span;
use rsmagnet::text::printable;

use super::text::leading;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caret {
    Left,
    Right,
    Home,
    End,
}

#[derive(Debug)]
pub struct Field {
    text: String,
    /// A byte position in `text`, always between two characters.
    caret: usize,
}

impl Field {
    /// The caret starts at the end.
    pub fn new(text: String) -> Self {
        let caret = text.len();
        Self { text, caret }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn insert(&mut self, c: char) {
        self.text.insert(self.caret, c);
        self.caret += c.len_utf8();
        self.unquote();
    }

    /// Removes the character before the caret.
    pub fn erase(&mut self) {
        if self.caret > 0 {
            self.move_caret(Caret::Left);
            self.erase_ahead();
        }
    }

    /// Removes the character after the caret.
    pub fn erase_ahead(&mut self) {
        if self.caret < self.text.len() {
            self.text.remove(self.caret);
            self.unquote();
        }
    }

    pub fn move_caret(&mut self, to: Caret) {
        let (before, after) = self.text.split_at(self.caret);
        self.caret = match to {
            Caret::Left => self.caret - before.chars().next_back().map_or(0, char::len_utf8),
            Caret::Right => self.caret + after.chars().next().map_or(0, char::len_utf8),
            Caret::Home => 0,
            Caret::End => self.text.len(),
        };
    }

    /// The text before and after the caret that a field this many columns wide shows: all of it if
    /// it fits, else the part around the caret.
    pub fn window(&self, width: usize) -> (String, String) {
        let (before, after) = self.text.split_at(self.caret);
        let (before, after) = (printable(before), printable(after));
        let columns = |text: &str| Span::raw(text).width();
        // What follows the caret gets half of the field, and more if what leads up to it is short.
        let half = leading(after.chars(), width / 2);
        let reversed = leading(before.chars().rev(), width.saturating_sub(columns(&half)));
        let before: String = reversed.chars().rev().collect();
        let after = leading(after.chars(), width.saturating_sub(columns(&before)));
        (before, after)
    }

    /// Windows sends a paste as single keys, so the quotes that "Copy as path" puts around a path
    /// go as soon as both are there.
    fn unquote(&mut self) {
        let trimmed = self.text.trim();
        if trimmed.len() < 2 || !trimmed.starts_with('"') || !trimmed.ends_with('"') {
            return;
        }
        let open = self.text.len() - self.text.trim_start().len();
        let close = self.text.trim_end().len() - 1;
        self.text.remove(close);
        self.text.remove(open);
        self.caret -= usize::from(self.caret > close) + usize::from(self.caret > open);
    }
}

#[cfg(test)]
mod tests;
