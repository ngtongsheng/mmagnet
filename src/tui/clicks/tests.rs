use ratatui::crossterm::event::KeyModifiers;

use super::*;

fn mouse(regions: &mut Regions, kind: MouseEventKind, column: u16, row: u16) -> Option<Action> {
    regions.receive(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

const CLICK: MouseEventKind = MouseEventKind::Down(MouseButton::Left);

#[test]
fn the_topmost_region_takes_the_click() {
    let mut regions = Regions::default();
    regions.on_click(Rect::new(0, 0, 10, 5), Action::Open);
    regions.on_click(Rect::new(4, 2, 3, 1), Action::Back);
    assert_eq!(mouse(&mut regions, CLICK, 4, 2), Some(Action::Back));
    assert_eq!(mouse(&mut regions, CLICK, 6, 2), Some(Action::Back));
    assert_eq!(mouse(&mut regions, CLICK, 7, 2), Some(Action::Open));
    assert_eq!(mouse(&mut regions, CLICK, 4, 3), Some(Action::Open));
}

#[test]
fn outside_any_region_and_other_mouse_events_do_nothing() {
    let mut regions = Regions::default();
    regions.on_click(Rect::new(0, 0, 10, 5), Action::Open);
    assert_eq!(mouse(&mut regions, CLICK, 10, 0), None);
    assert_eq!(mouse(&mut regions, CLICK, 0, 5), None);
    for kind in [
        MouseEventKind::Moved,
        MouseEventKind::ScrollDown,
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Down(MouseButton::Right),
    ] {
        assert_eq!(mouse(&mut regions, kind, 1, 1), None, "{kind:?}");
    }
    regions.clear();
    assert_eq!(mouse(&mut regions, CLICK, 1, 1), None);
}

#[test]
fn the_wheel_reaches_the_list_under_a_button() {
    let mut regions = Regions::default();
    regions.on_wheel(Rect::new(0, 0, 10, 5));
    regions.on_click(Rect::new(0, 0, 10, 5), Action::Open);
    let up = mouse(&mut regions, MouseEventKind::ScrollUp, 1, 1);
    let down = mouse(&mut regions, MouseEventKind::ScrollDown, 1, 1);
    assert_eq!((up, down), (Some(Action::Move(-1)), Some(Action::Move(1))));
}
