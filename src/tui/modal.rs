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

#[derive(Debug)]
pub struct TickBox {
    pub label: String,
    pub ticked: bool,
}

#[derive(Debug)]
pub struct Modal {
    pub title: &'static str,
    pub passages: Vec<Passage>,
    pub tick_box: Option<TickBox>,
    /// A modal has a tick box or a text field, not both.
    pub field: Option<Field>,
    /// The first is the safe one: it changes nothing.
    pub buttons: Vec<Button>,
    /// A position in `buttons`, or one past them for the tick box or the field.
    focus: usize,
}

impl Modal {
    /// Opens with the focus on the safe button, so a stray Enter changes nothing.
    pub fn new(
        title: &'static str,
        passages: Vec<Passage>,
        tick_box: Option<String>,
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
            tick_box: tick_box.map(|label| TickBox {
                label,
                ticked: false,
            }),
            field: None,
            buttons,
            focus: 0,
        }
    }

    /// Adds a text field and moves the focus into it: typing changes nothing by itself.
    pub fn with_field(mut self, text: String) -> Self {
        self.field = Some(Field::new(text));
        self.focus = self.buttons.len();
        self
    }

    pub fn focused_button(&self) -> Option<usize> {
        (self.focus < self.buttons.len()).then_some(self.focus)
    }

    /// Goes round: the buttons, then the tick box or the field.
    pub fn move_focus(&mut self, forward: bool) {
        let extra = self.tick_box.is_some() || self.field.is_some();
        let stops = self.buttons.len() + usize::from(extra);
        let step = if forward { 1 } else { stops - 1 };
        self.focus = (self.focus + step) % stops;
    }

    pub fn toggle_tick(&mut self) {
        if let Some(tick_box) = &mut self.tick_box {
            tick_box.ticked = !tick_box.ticked;
        }
    }

    /// Typing goes into the field, wherever the focus was.
    pub fn type_char(&mut self, c: char) {
        if let Some(field) = &mut self.field {
            field.insert(c);
            self.focus = self.buttons.len();
        }
    }

    pub fn erase(&mut self) {
        if let Some(field) = &mut self.field {
            field.erase();
            self.focus = self.buttons.len();
        }
    }

    pub fn erase_ahead(&mut self) {
        if let Some(field) = &mut self.field {
            field.erase_ahead();
        }
    }

    pub fn move_caret(&mut self, to: Caret) {
        if let Some(field) = &mut self.field {
            field.move_caret(to);
        }
    }

    /// What a key means while the modal is open.
    pub fn action(&self, key: KeyCode) -> Option<Action> {
        if self.field.is_some() {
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
                // In the field, Enter does what the button after the safe one does.
                None if self.field.is_some() => self.buttons.get(1).map(|button| button.action),
                None => Some(Action::ToggleTick),
            },
            KeyCode::Char(' ') => self.tick_box.is_some().then_some(Action::ToggleTick),
            _ => {
                let button = self.buttons.iter().find(|button| button.key == key);
                button.map(|button| button.action)
            }
        }
    }
}

#[cfg(test)]
mod tests;
