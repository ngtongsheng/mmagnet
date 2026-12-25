use super::*;

const fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_panel_stands_beside_the_icon_and_inside_the_screen() {
    let panel = (360, 186);
    // A taskbar at the bottom, with the icon near the right end.
    let screen = area(0, 0, 1200, 752);
    let icon = area(1110, 764, 24, 24);
    assert_eq!(beside(icon, panel, screen, 16), (824, 550));
    // The icon is far enough from the sides: centred on it.
    let icon = area(588, 764, 24, 24);
    assert_eq!(beside(icon, panel, screen, 16), (420, 550));
    // A taskbar at the top of a second screen left of the first.
    let screen = area(-1920, 48, 1920, 1032);
    let icon = area(-1910, 12, 24, 24);
    assert_eq!(beside(icon, panel, screen, 16), (-1904, 64));
}

#[test]
fn the_panel_may_call_only_its_own_commands() {
    for command in PANEL_COMMANDS {
        assert!(allows(PANEL, command), "{command}");
    }
    for command in ["delete_job", "release_file", "add_job", "save_settings"] {
        assert!(!allows(PANEL, command), "{command}");
        assert!(allows(MAIN, command), "{command}");
    }
}
