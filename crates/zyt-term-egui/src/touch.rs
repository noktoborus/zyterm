//! Single-finger input for the terminal.

use egui::{Event, Pos2, Response, TouchDeviceId, TouchId, TouchPhase, Ui};

/// What a finger did in this frame.
#[derive(Clone, Copy)]
pub(crate) enum Action {
    Idle,
    Hold(Pos2),
    Tap(Pos2),
    Scroll(i32, Pos2),
}

#[derive(Clone, Copy)]
pub(crate) struct Contact {
    finger: (TouchDeviceId, TouchId),
    start: Pos2,
    last: Pos2,
    remainder: f32,
    dragging: bool,
    held: bool,
}

/// Reads touches over the view and keeps the finger that started there.
pub(crate) fn read(
    ui: &Ui,
    response: &Response,
    on_scrollbar: bool,
    pinching: bool,
    row_height: f32,
) -> Option<Action> {
    let key = response.id.with("finger");
    let mut contact = ui.data_mut(|data| data.remove_temp::<Option<Contact>>(key).flatten());
    if pinching {
        return Some(Action::Idle);
    }

    let drag_distance = ui
        .ctx()
        .options(|options| options.input_options.max_click_dist);
    let start = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            Event::Touch {
                phase: TouchPhase::Start,
                pos,
                ..
            } => Some(*pos),
            _ => None,
        })
    });
    let starts_here = !on_scrollbar
        && start.is_some_and(|pos| {
            response.interact_rect.contains(pos)
                && ui
                    .ctx()
                    .layer_id_at(pos)
                    .is_none_or(|layer| layer == response.layer_id)
        });
    let action = ui.input(|input| {
        let mut action = (contact.is_some() || input.any_touches()).then_some(Action::Idle);
        for event in &input.events {
            let Event::Touch {
                device_id,
                id,
                phase,
                pos,
                ..
            } = *event
            else {
                continue;
            };
            let finger = (device_id, id);
            action.get_or_insert(Action::Idle);
            if phase == TouchPhase::Start {
                if contact.is_some() {
                    contact = None;
                    return Some(Action::Idle);
                }
                if starts_here && start == Some(pos) {
                    contact = Some(Contact {
                        finger,
                        start: pos,
                        last: pos,
                        remainder: 0.0,
                        dragging: false,
                        held: false,
                    });
                }
                continue;
            }
            let Some(active) = contact.as_mut().filter(|active| active.finger == finger) else {
                continue;
            };
            if phase == TouchPhase::Cancel {
                contact = None;
                continue;
            }
            active.dragging |= active.start.distance(pos) > drag_distance;
            if active.dragging {
                let (lines, remainder) =
                    crate::view::dragged_lines(active.remainder, pos.y - active.last.y, row_height);
                let previous = match action {
                    Some(Action::Scroll(previous, _)) => previous,
                    _ => 0,
                };
                action = Some(Action::Scroll(previous + lines, pos));
                active.remainder = remainder;
                active.last = pos;
            } else if phase == TouchPhase::End {
                action = Some(if active.held {
                    Action::Idle
                } else {
                    Action::Tap(pos)
                });
            }
            if phase == TouchPhase::End {
                contact = None;
            }
        }
        action
    });

    if let Some(mut contact) = contact {
        let held = !contact.dragging && !contact.held && response.long_touched();
        contact.held |= held;
        ui.data_mut(|data| data.insert_temp(key, Some(contact)));
        if held {
            return Some(Action::Hold(contact.start));
        }
    }
    action
}
