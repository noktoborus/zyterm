//! Touch gestures over the terminal grid.

use super::{Window, window};
use egui::{Event, TouchPhase};
use egui_kittest::kittest::Queryable;
use rust_i18n::t;
use zyt_term::SelectionKind;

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
fn the_action_panel_toggles_the_block_and_pastes_the_selection() {
    let mut w = window();
    let mut terminal = w.harness.state_mut().session.test_terminal();
    terminal.feed(b"alpha\r\nbravo");
    terminal
        .selection_start(SelectionKind::Paragraph, 1, 0)
        .unwrap();
    let toggle = t!("selection.block");
    w.step_until(&toggle, |w| w.shows(&toggle));
    w.harness.run_steps(3);
    w.harness.get_by_label(&toggle).click();
    w.step_until("a rectangular selection", |w| {
        w.harness.state().session.content().selection_block
    });
    let copy = t!("command.terminal.copy");
    w.harness.get_by_label(&copy).click();
    w.harness.run_steps(3);
    assert!(w.harness.state().session.content().selecting);
    let paste = t!("selection.paste");
    w.harness.get_by_label(&paste).click();
    assert_eq!(w.wait_written("bravo"), "alpha\rbravo");
    w.step_until("selection cleared", |w| {
        !w.harness.state().session.content().selecting
    });
}

#[test]
fn the_action_panel_centers_the_buttons_under_a_wide_count() {
    let mut w = window();
    let mut terminal = w.harness.state_mut().session.test_terminal();
    let line = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    for _ in 0..30 {
        terminal.feed(line);
        terminal.feed(b"\r\n");
    }
    terminal
        .selection_start(SelectionKind::Paragraph, 0, 0)
        .unwrap();
    let paste = t!("selection.paste");
    w.step_until(&paste, |w| w.shows(&paste));
    w.harness.run_steps(3);

    let size = w.harness.state().session.content().selection_size.unwrap();
    let count = t!("selection.count", count = size.characters);
    let count_rect = w
        .harness
        .get_by(|node| {
            node.role() == egui::accesskit::Role::Label
                && node.value().as_deref() == Some(count.as_ref())
        })
        .rect();
    assert!(
        count_rect.width() > 36.0,
        "the count is wider than a button"
    );
    for label in [
        paste,
        t!("command.terminal.copy"),
        t!("selection.terminal"),
        t!("selection.block"),
        t!("selection.cancel"),
    ] {
        let button = w.harness.get_by_label(&label).rect();
        assert!(
            (button.center().x - count_rect.center().x).abs() < 0.5,
            "{label} is centered under the count"
        );
    }
}

#[test]
fn dragging_the_end_pin_keeps_the_start_fixed() {
    let mut w = window();
    let mut terminal = w.harness.state_mut().session.test_terminal();
    terminal.feed(b"alpha beta gamma");
    terminal
        .selection_start(SelectionKind::Semantic, 1, 0)
        .unwrap();
    let label = t!("selection.end");
    w.step_until(&label, |w| w.shows(&label));
    w.harness.run_steps(3);
    let at = w.harness.get_by_label(&label).rect().center();
    let cell = w.harness.state().font.cell_size(&w.harness.ctx);
    let moved = at + egui::vec2(cell.x * 5.0, 0.0);
    touch(&mut w, TouchPhase::Start, at);
    touch(&mut w, TouchPhase::Move, moved);
    touch(&mut w, TouchPhase::End, moved);
    w.harness.run_steps(3);
    let mut terminal = w.harness.state_mut().session.test_terminal();
    assert_eq!(terminal.selected_text().as_deref(), Some("alpha beta"));
}

#[test]
fn one_row_offers_only_the_zone_at_the_press() {
    let mut w = window();
    let mut terminal = w.harness.state_mut().session.test_terminal();
    terminal.feed(b"$ \x1b]133;B\x07echo test\r\n\x1b]133;C\x07one two\r\n\x1b]133;D\x07");
    terminal
        .selection_start(SelectionKind::Semantic, 3, 0)
        .unwrap();
    let label = t!("selection.command");
    w.step_until(&label, |w| w.shows(&label));
    w.harness.run_steps(3);
    for other in [
        t!("selection.block"),
        t!("selection.output"),
        t!("selection.terminal"),
    ] {
        assert!(!w.shows(&other));
    }
    w.harness.get_by_label(&label).click();
    w.step_until("whole command", |w| {
        w.harness
            .state()
            .session
            .content()
            .selection_size
            .is_some_and(|s| s.characters == 9)
    });
}
