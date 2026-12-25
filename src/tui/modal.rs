//! The state of a modal: what it says, its buttons and which one has the focus. `widgets` draws it.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;

use super::field::{Caret, Field};
use super::input::Action;

#[derive(Debug, Clone)]
pub struct Button {
    pub label: &'static str,
    /// Presses the button from anywhere on its screen.
    pub key: KeyCode,
    pub danger: bool,
    pub action: Action,
}

/// Text that is folded to the width of the modal, over at most `rows` rows.
#[derive(Debug)]
pub struct Passage {
    pub text: String,
    pub style: Style,
    pub rows: usize,
}

/// What a tick box stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The files that the job delivered go to the Recycle Bin with it.
    Downloads,
    /// The .torrent file that the job was added from goes to the Recycle Bin with it.
    Torrent,
    /// The setting that keeps the PC awake while a download moves.
    KeepAwake,
}

#[derive(Debug)]
pub struct TickBox {
    pub what: Tick,
    pub label: String,
    pub ticked: bool,
}

/// A one-line text field of a modal.
#[derive(Debug)]
pub struct Input {
    /// A row above the field that says what goes into it.
    pub label: Option<&'static str>,
    pub field: Field,
}

#[derive(Debug)]
pub struct Modal {
    pub title: &'static str,
    pub passages: Vec<Passage>,
    pub tick_boxes: Vec<TickBox>,
    /// Drawn above the tick boxes.
    pub fields: Vec<Input>,
    /// The first is the safe one: it changes nothing.
    pub buttons: Vec<Button>,
    /// A position in `buttons`, or one past them in `fields` and then `tick_boxes`.
    focus: usize,
}

impl Modal {
    /// Opens with the focus on the safe button, so a stray Enter changes nothing.
    pub fn new(
        title: &'static str,
        passages: Vec<Passage>,
        tick_boxes: Vec<TickBox>,
        safe_label: &'static str,
        others: Vec<Button>,
    ) -> Self {
        let mut buttons = vec![Button {
            label: safe_label,
            key: KeyCode::Esc,
            danger: false,
            action: Action::Back,
        }];
        buttons.extend(others);
        Self {
            title,
            passages,
            tick_boxes,
            fields: Vec::new(),
            buttons,
            focus: 0,
        }
    }

    /// Adds a text field. The first one gets the focus: typing changes nothing by itself.
    pub fn with_field(self, text: String) -> Self {
        self.with_input(None, text)
    }

    pub fn with_labelled_field(self, label: &'static str, text: String) -> Self {
        self.with_input(Some(label), text)
    }

    fn with_input(mut self, label: Option<&'static str>, text: String) -> Self {
        if self.fields.is_empty() {
            self.focus = self.buttons.len();
        }
        let field = Field::new(text);
        self.fields.push(Input { label, field });
        self
    }

    pub fn focused_button(&self) -> Option<usize> {
        (self.focus < self.buttons.len()).then_some(self.focus)
    }

    pub fn focused_box(&self) -> Option<usize> {
        let index = self
            .focus
            .checked_sub(self.buttons.len() + self.fields.len())?;
        (index < self.tick_boxes.len()).then_some(index)
    }

    pub fn focused_field(&self) -> Option<usize> {
        let index = self.focus.checked_sub(self.buttons.len())?;
        (index < self.fields.len()).then_some(index)
    }

    pub fn focus_field(&mut self, index: usize) {
        if index < self.fields.len() {
            self.focus = self.buttons.len() + index;
        }
    }

    /// What is in this field.
    pub fn text(&self, index: usize) -> Option<&str> {
        self.fields.get(index).map(|input| input.field.text())
    }

    /// Goes round: the buttons, then the fields, then the tick boxes.
    pub fn move_focus(&mut self, forward: bool) {
        let extra = self.tick_boxes.len() + self.fields.len();
        let stops = self.buttons.len() + extra;
        let step = if forward { 1 } else { stops - 1 };
        self.focus = (self.focus + step) % stops;
    }

    pub fn toggle_tick(&mut self, index: usize) {
        if let Some(tick_box) = self.tick_boxes.get_mut(index) {
            tick_box.ticked = !tick_box.ticked;
        }
    }

    pub fn add_tick_box(mut self, what: Tick, label: &str, ticked: bool) -> Self {
        self.tick_boxes.push(TickBox {
            what,
            label: label.to_owned(),
            ticked,
        });
        self
    }

    /// Whether there is a ticked box for this.
    pub fn ticked(&self, what: Tick) -> bool {
        let mut boxes = self.tick_boxes.iter();
        boxes.any(|tick_box| tick_box.what == what && tick_box.ticked)
    }

    /// The field that typing and editing go into: the focused one, or else the only one.
    fn edited(&self) -> Option<usize> {
        let only = (self.fields.len() == 1).then_some(0);
        self.focused_field().or(only)
    }

    /// Typing moves the focus into the field it goes to.
    pub fn type_char(&mut self, c: char) {
        if let Some(index) = self.edited() {
            self.fields[index].field.insert(c);
            self.focus_field(index);
        }
    }

    pub fn erase(&mut self) {
        if let Some(index) = self.edited() {
            self.fields[index].field.erase();
            self.focus_field(index);
        }
    }

    pub fn erase_ahead(&mut self) {
        if let Some(index) = self.edited() {
            self.fields[index].field.erase_ahead();
        }
    }

    pub fn move_caret(&mut self, to: Caret) {
        if let Some(index) = self.edited() {
            self.fields[index].field.move_caret(to);
        }
    }

    /// What a key means while the modal is open.
    pub fn action(&self, key: KeyCode) -> Option<Action> {
        if !self.fields.is_empty() && self.focused_box().is_none() {
            // With a button focused, the other keys of the field are left to the buttons.
            let in_field = self.focused_button().is_none();
            match key {
                KeyCode::Char(c) => return Some(Action::Type(c)),
                KeyCode::Backspace => return Some(Action::Erase),
                KeyCode::Delete if in_field => return Some(Action::EraseAhead),
                KeyCode::Left if in_field => return Some(Action::MoveCaret(Caret::Left)),
                KeyCode::Right if in_field => return Some(Action::MoveCaret(Caret::Right)),
                KeyCode::Home if in_field => return Some(Action::MoveCaret(Caret::Home)),
                KeyCode::End if in_field => return Some(Action::MoveCaret(Caret::End)),
                _ => {}
            }
        }
        match key {
            KeyCode::Tab | KeyCode::Right => Some(Action::FocusNext),
            KeyCode::BackTab | KeyCode::Left => Some(Action::FocusPrevious),
            KeyCode::Enter => match self.focused_button() {
                Some(index) => Some(self.buttons[index].action),
                None => match self.focused_box() {
                    Some(index) => Some(Action::ToggleTick(index)),
                    // In a field, Enter does what the button after the safe one does.
                    None => self.buttons.get(1).map(|button| button.action),
                },
            },
            KeyCode::Char(' ') => {
                // With one box there is nothing to guess, so Space works from any focus.
                let only = (self.tick_boxes.len() == 1).then_some(0);
                self.focused_box().or(only).map(Action::ToggleTick)
            }
            _ => {
                let button = self.buttons.iter().find(|button| button.key == key);
                button.map(|button| button.action)
            }
        }
    }
}

#[cfg(test)]
mod tests;
