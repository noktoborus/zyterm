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
fn zoom_keys_resize_the_window_content_without_typing() {
    use egui::{Key, Modifiers};
    let mut window = window();
    let initial = window.harness.ctx.zoom_factor();
    let held = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT;
    for key in [Key::Plus, Key::Minus, Key::Equals, Key::Num0] {
        window.harness.key_press_modifiers(held, key);
        window.harness.run_steps(3);
        let zoom = window.harness.ctx.zoom_factor();
        if matches!(key, Key::Plus | Key::Equals) {
            assert!(zoom > initial);
        } else {
            assert_eq!(zoom, initial);
        }
    }
    window.harness.event(egui::Event::Text("+-=0x".into()));
    assert_eq!(window.wait_written("+-=0x"), "+-=0x");
}
