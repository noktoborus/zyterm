//! Ctrl keys sent to the line or handled by the window.

use super::window;

#[test]
fn ctrl_with_a_sign_sends_its_control_byte() {
    for (key, byte) in [
        (egui::Key::OpenBracket, "\u{1b}"),
        (egui::Key::Backslash, "\u{1c}"),
        (egui::Key::CloseBracket, "\u{1d}"),
    ] {
        let mut window = window();
        window
            .harness
            .key_press_modifiers(egui::Modifiers::CTRL, key);
        window.harness.run_steps(2);
        let sent = window.wait_written(byte);
        assert_eq!(sent, byte, "{key:?}");
    }
}

#[test]
fn zoom_keys_change_only_the_terminal_font_without_typing() {
    use egui::{Key, Modifiers};

    let mut window = window();
    let status = window.status_geometry();
    let initial = window.harness.state().settings.font_size;
    let held = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT;
    for key in [Key::Plus, Key::Minus, Key::Equals, Key::Num0] {
        window.harness.key_press_modifiers(held, key);
        window.harness.run_steps(3);
        assert_eq!(window.status_geometry(), status);
        let larger = matches!(key, Key::Plus | Key::Equals);
        assert_eq!(
            window.harness.state().settings.font_size,
            if larger { initial + 1.0 } else { initial }
        );
    }
    window.harness.event(egui::Event::Text("+-=0x".into()));
    assert_eq!(window.wait_written("+-=0x"), "+-=0x");
}

#[cfg(target_os = "linux")]
#[test]
fn zoom_notifies_the_console_of_the_new_grid() {
    let mut window = window();
    let log = tempfile::NamedTempFile::new().unwrap();
    let sizes = || std::fs::read_to_string(log.path()).unwrap();
    let grid = |window: &mut super::Window| {
        let page = window.harness.state_mut().session.page();
        format!("{} {}", page.rows, page.columns)
    };
    window
        .harness
        .state_mut()
        .session
        .connect_console(&crate::consoles::Console {
            program: "python3".into(),
            args: vec![
                "-c".into(),
                include_str!("../../../tests/data/resize.py").into(),
                log.path().to_str().unwrap().into(),
            ],
            ..crate::consoles::default_console()
        })
        .unwrap();
    window.step_until("the initial grid", |w| sizes().trim() == grid(w));
    for key in [egui::Key::Plus, egui::Key::Minus] {
        let before = grid(&mut window);
        let count = sizes().lines().count();
        window.harness.key_press_modifiers(
            egui::Modifiers::CTRL | egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            key,
        );
        window.step_until("SIGWINCH with the new grid", |w| {
            let after = grid(w);
            after != before && sizes().lines().last() == Some(after.as_str())
        });
        assert_eq!(sizes().lines().count(), count + 1);
    }
}
