use super::*;

fn modal(tick_box: Option<&str>) -> Modal {
    let delete = Button {
        label: "Delete",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    let tick_box = tick_box.map(str::to_owned);
    Modal::new("Delete?", Vec::new(), tick_box, "Keep", vec![delete])
}

fn focus_after(modal: &mut Modal, forward: bool, steps: usize) -> Vec<Option<usize>> {
    let step = |_| {
        modal.move_focus(forward);
        modal.focused_button()
    };
    (0..steps).map(step).collect()
}

#[test]
fn focus_starts_on_the_safe_button_and_wraps_both_ways() {
    assert_eq!(modal(None).focused_button(), Some(0));
    assert_eq!(focus_after(&mut modal(None), true, 2), [Some(1), Some(0)]);
    assert_eq!(focus_after(&mut modal(None), false, 2), [Some(1), Some(0)]);

    let mut ticking = modal(Some("Also the files"));
    assert_eq!(ticking.focused_button(), Some(0));
    assert_eq!(focus_after(&mut ticking, true, 3), [Some(1), None, Some(0)]);
    assert_eq!(
        focus_after(&mut ticking, false, 3),
        [None, Some(1), Some(0)]
    );
}

#[test]
fn enter_presses_the_focus_and_esc_is_always_safe() {
    let mut modal = modal(Some("Also the files"));
    assert_eq!(modal.action(KeyCode::Enter), Some(Action::Back));
    modal.move_focus(true);
    assert_eq!(modal.action(KeyCode::Enter), Some(Action::Confirm));
    assert_eq!(modal.action(KeyCode::Esc), Some(Action::Back));
    modal.move_focus(true);
    assert_eq!(modal.action(KeyCode::Enter), Some(Action::ToggleTick));
    assert_eq!(modal.action(KeyCode::Char('y')), Some(Action::Confirm));
}

#[test]
fn caret_keys_belong_to_the_field_only_while_it_has_the_focus() {
    let mut modal = modal(None).with_field("ab".to_owned());
    let caret = |to| Some(Action::MoveCaret(to));
    assert_eq!(modal.action(KeyCode::Left), caret(Caret::Left));
    assert_eq!(modal.action(KeyCode::Right), caret(Caret::Right));
    assert_eq!(modal.action(KeyCode::Home), caret(Caret::Home));
    assert_eq!(modal.action(KeyCode::End), caret(Caret::End));
    assert_eq!(modal.action(KeyCode::Delete), Some(Action::EraseAhead));
    assert_eq!(modal.action(KeyCode::Tab), Some(Action::FocusNext));
    assert_eq!(modal.action(KeyCode::BackTab), Some(Action::FocusPrevious));

    modal.move_focus(true);
    assert_eq!(modal.focused_button(), Some(0));
    assert_eq!(modal.action(KeyCode::Left), Some(Action::FocusPrevious));
    assert_eq!(modal.action(KeyCode::Right), Some(Action::FocusNext));
    for key in [KeyCode::Home, KeyCode::End, KeyCode::Delete] {
        assert_eq!(modal.action(key), None, "{key:?}");
    }
    assert_eq!(modal.action(KeyCode::Tab), Some(Action::FocusNext));
    assert_eq!(modal.action(KeyCode::BackTab), Some(Action::FocusPrevious));
}

#[test]
fn space_only_toggles_the_tick_box() {
    let space = KeyCode::Char(' ');
    assert_eq!(modal(None).action(space), None);
    let mut modal = modal(Some("Also the files"));
    assert_eq!(modal.action(space), Some(Action::ToggleTick));
    let ticked = |modal: &Modal| modal.tick_box.as_ref().is_some_and(|tick| tick.ticked);
    assert!(!ticked(&modal));
    modal.toggle_tick();
    assert!(ticked(&modal));
}
