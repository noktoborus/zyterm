//! Expansion controls over the terminal grid.

use super::{Window, window};
use egui::{Event, TouchPhase};
use egui_kittest::kittest::Queryable;
use rust_i18n::t;
use zyt_term::SelectionKind;

#[test]
fn the_only_visible_expansion_selects_the_requested_text() {
    let labels = [
        t!("selection.extend_up"),
        t!("selection.extend_down"),
        t!("selection.command"),
        t!("selection.output"),
    ];
    let shell = b"\x1b]133;A\x07$ \x1b]133;B\x07echo abc\r\n\x1b]133;C\x07first\r\nsecond\r\n\x1b]133;D;0\x07$ ";
    for (index, bytes, column, row, expected) in [
        (0, b"first\r\nsecond".as_slice(), 1, 1, "first\nsecond"),
        (1, b"first\r\nsecond".as_slice(), 1, 0, "first\nsecond"),
        (2, shell, 7, 0, "echo abc"),
        (3, shell, 1, 2, "first\nsecond"),
    ] {
        let mut w = window();
        let mut terminal = w.harness.state_mut().session.test_terminal();
        terminal.feed(bytes);
        terminal
            .selection_start(SelectionKind::Semantic, column, row)
            .unwrap();
        w.step_until(&labels[index], |w| w.shows(&labels[index]));
        w.harness.run_steps(3);
        assert_eq!(labels.iter().filter(|label| w.shows(label)).count(), 1);
        if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
            w.harness
                .render()
                .unwrap()
                .save(std::path::Path::new(&dir).join(format!("expand-{index}.png")))
                .unwrap();
        }
        let button = w.harness.get_by_label(&labels[index]);
        assert!(button.rect().width() >= 80.0 && button.rect().height() >= 40.0);
        let pos = button.rect().center();
        touch(&mut w, TouchPhase::Start, pos);
        touch(&mut w, TouchPhase::End, pos);
        w.harness.run_steps(3);
        let text = w
            .harness
            .state_mut()
            .session
            .test_terminal()
            .selected_text()
            .unwrap();
        assert_eq!(text.trim_end(), expected, "{}", labels[index]);
        assert!(w.written().is_empty());
    }
}

/// Send the finger and the primary pointer events produced by the window.
fn touch(w: &mut Window, phase: TouchPhase, pos: egui::Pos2) {
    let events = &mut w.harness.input_mut().events;
    events.push(Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    });
    if phase != TouchPhase::End {
        events.push(Event::PointerMoved(pos));
    }
    if phase != TouchPhase::Move {
        events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: phase == TouchPhase::Start,
            modifiers: egui::Modifiers::NONE,
        });
    }
    if phase == TouchPhase::End {
        events.push(Event::PointerGone);
    }
    w.harness.step();
}

#[test]
fn a_swipe_scrolls_without_changing_the_selection() {
    let mut w = window();
    let mut terminal = w.harness.state_mut().session.test_terminal();
    terminal.feed(&b"first second\r\n".repeat(100));
    terminal
        .selection_start(SelectionKind::Semantic, 1, 4)
        .unwrap();
    w.harness.run_steps(3);
    let at = egui::pos2(150.0, 100.0);
    let down = at + egui::vec2(0.0, 80.0);
    touch(&mut w, TouchPhase::Start, at);
    touch(&mut w, TouchPhase::Move, down);
    touch(&mut w, TouchPhase::End, down);
    w.step_until("the view scrolled", |w| {
        w.harness.state().session.content().display_offset > 0
    });
    let mut terminal = w.harness.state_mut().session.test_terminal();
    assert_eq!(terminal.selected_text().as_deref(), Some("first"));
    assert!(w.written().is_empty());
}

#[test]
fn the_setting_hides_expansion_buttons_and_keeps_selection() {
    use crate::ui::MainView;
    let mut w = window();
    w.harness.state_mut().show_view(MainView::Settings);
    w.harness.run_steps(3);
    w.harness
        .get_by_role_and_label(
            egui::accesskit::Role::CheckBox,
            &t!("settings.selection_buttons"),
        )
        .click();
    w.harness.run_steps(3);
    let app = w.harness.state_mut();
    assert!(!app.settings.show_selection_buttons);
    app.show_view(MainView::Terminal);
    let mut terminal = app.session.test_terminal();
    terminal.feed(b"first\r\nsecond");
    terminal
        .selection_start(SelectionKind::Semantic, 1, 0)
        .unwrap();
    w.harness.run_steps(4);
    assert!(
        w.harness
            .state()
            .session
            .content()
            .selection_action
            .is_some()
    );
    assert!(!w.shows(&t!("selection.extend_down")));
}
