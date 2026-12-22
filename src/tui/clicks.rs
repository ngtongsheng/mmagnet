//! Which part of the last drawn frame reacts to the mouse. Drawing records the regions; an event is
//! matched against them, topmost first.

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::input::Action;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gesture {
    Click,
    WheelUp,
    WheelDown,
}

#[derive(Debug)]
struct Region {
    area: Rect,
    gesture: Gesture,
    action: Action,
}

#[derive(Debug, Default)]
pub struct Regions {
    /// In drawing order, so the last one is on top.
    regions: Vec<Region>,
    /// Where the mouse was last seen.
    pointer: Option<Position>,
    /// The last frame showed only that the window is too small.
    blind: bool,
}

impl Regions {
    /// Forgets all regions: for a new frame, and for a modal, behind which nothing reacts.
    pub fn clear(&mut self) {
        self.regions.clear();
        self.blind = false;
    }

    /// Nothing of the screen is shown, so no key may act on what the user cannot see.
    pub fn blind(&mut self) {
        self.blind = true;
    }

    pub fn is_blind(&self) -> bool {
        self.blind
    }

    pub fn on_click(&mut self, area: Rect, action: Action) {
        self.record(area, Gesture::Click, action);
    }

    /// The wheel moves the selection of the list in this area.
    pub fn on_wheel(&mut self, area: Rect) {
        self.record(area, Gesture::WheelUp, Action::Move(-1));
        self.record(area, Gesture::WheelDown, Action::Move(1));
    }

    pub fn hovers(&self, area: Rect) -> bool {
        self.pointer.is_some_and(|pointer| area.contains(pointer))
    }

    /// Follows the pointer, and returns what a click or wheel turn asks for.
    pub fn receive(&mut self, mouse: MouseEvent) -> Option<Action> {
        let position = Position::new(mouse.column, mouse.row);
        self.pointer = Some(position);
        let gesture = match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => Gesture::Click,
            MouseEventKind::ScrollUp => Gesture::WheelUp,
            MouseEventKind::ScrollDown => Gesture::WheelDown,
            _ => return None,
        };
        self.regions
            .iter()
            .rev()
            .find(|region| region.gesture == gesture && region.area.contains(position))
            .map(|region| region.action)
    }

    fn record(&mut self, area: Rect, gesture: Gesture, action: Action) {
        self.regions.push(Region {
            area,
            gesture,
            action,
        });
    }
}

#[cfg(test)]
mod tests;
