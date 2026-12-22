//! Selection handles and actions over the terminal.

use crate::app::App;
use crate::commands::AppCommand;
use crate::ui::access::Named;
use crate::ui::icons;
use egui::{Align2, Pos2, Rect, Ui, Vec2, pos2, vec2};
use rust_i18n::t;
use zyt_term::{Command, SelectionZone};

const PIN_RADIUS: f32 = 7.0;
const PIN_REACH: f32 = 25.0;

/// Draws the handles and the action panel for the current selection.
pub fn plate(app: &mut App, ui: &mut egui::Ui, terminal: &egui::Response, grid: Rect, cell: Vec2) {
    let area = terminal.rect.intersect(grid);
    let page = app.session.page();
    if !page.selecting || !area.is_positive() {
        return;
    }
    let block = page.selection_block;
    let multiline = page.selection_multiline;
    let zone = page.selection_zone;
    let size = page.selection_size;
    let bounds = page.selection_bounds;
    let pin_ids = [true, false].map(|start| ui.scope_id().with(("selection_pin", start)));
    let active = pin_ids
        .iter()
        .position(|id| ui.data(|data| data.get_temp::<Vec2>(id.with("offset")).is_some()));
    let moving = active.map(|original| {
        page.selection_edge
            .and_then(|edge| {
                if bounds[original] == Some(edge) {
                    Some(original)
                } else {
                    bounds.iter().position(|bound| *bound == Some(edge))
                }
            })
            .or_else(|| {
                page.selection_anchor
                    .and_then(|anchor| bounds.iter().position(|bound| *bound == Some(anchor)))
                    .map(|fixed| 1 - fixed)
            })
            .unwrap_or(original)
    });
    let pins = bounds.map(|bound| {
        bound
            .map(|(column, row)| {
                grid.min + vec2((column as f32 + 0.5) * cell.x, (row as f32 + 0.5) * cell.y)
            })
            .filter(|point| area.contains(*point))
    });
    if active.is_none()
        && pins.iter().all(Option::is_none)
        && !page.cells.iter().any(|cell| cell.selected)
    {
        return;
    }
    let block_edges = if block && page.columns > 0 {
        page.cells.chunks(page.columns).find_map(|row| {
            let left = row.iter().position(|c| c.selected)?;
            let right = row.iter().rposition(|c| c.selected)?;
            Some((
                grid.left() + left as f32 * cell.x,
                grid.left() + (right + 1) as f32 * cell.x,
            ))
        })
    } else {
        None
    };
    let mut dragging = terminal.dragged_by(egui::PointerButton::Primary);
    for (index, point) in pins.into_iter().enumerate() {
        if point.is_some() || moving == Some(index) {
            let start = index == 0;
            let id = if active != moving {
                pin_ids[1 - index]
            } else {
                pin_ids[index]
            };
            let left = match (block_edges, point) {
                (Some((left, right)), Some(point)) if right - left > cell.x * 1.5 => {
                    point.x < (left + right) * 0.5
                }
                _ => start,
            };
            dragging |= pin(
                app,
                ui,
                area,
                grid,
                cell,
                Pin {
                    point,
                    start,
                    left,
                    id,
                },
            );
        }
    }

    if dragging || !app.settings.show_selection_buttons {
        return;
    }
    let y = match pins {
        [Some(start), Some(end)] => (start.y + end.y) * 0.5,
        [Some(point), None] | [None, Some(point)] => point.y,
        [None, None] => area.center().y,
    };
    let panel_on_right = far_side(area, pins);
    let (at, pivot) = if let Some((left, right)) = block_edges {
        if area.right() - right >= left - area.left() {
            (pos2(right + 6.0, y), Align2::LEFT_CENTER)
        } else {
            (pos2(left - 6.0, y), Align2::RIGHT_CENTER)
        }
    } else if panel_on_right {
        (pos2(area.right() - 6.0, y), Align2::RIGHT_CENTER)
    } else {
        (pos2(area.left() + 6.0, y), Align2::LEFT_CENTER)
    };
    let id = ui.scope_id().with("selection_actions");
    let (paste, copy, expand, toggle, cancel) = egui::Area::new(id)
        .order(crate::ui::plates::ORDER)
        .movable(false)
        .constrain_to(area)
        .fixed_pos(at)
        .pivot(pivot)
        .show(ui.ctx(), |ui| {
            let frame = egui::Frame::popup(ui.style())
                .fill(ui.visuals().window_fill().gamma_multiply(0.82));
            frame
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let (columns, lines, characters) = size.map_or((0, 0, 0), |size| {
                        (size.columns, size.lines, size.characters)
                    });
                    let count = t!("selection.count", count = characters);
                    ui.set_width(crate::ui::widgets::label_width(ui, &[&count]).max(36.0));
                    ui.vertical_centered(|ui| {
                        ui.label(count).tip(&t!(
                            "selection.statistics",
                            columns = columns,
                            lines = lines,
                            characters = characters
                        ));
                        let paste = ui
                            .add_sized(
                                [36.0, 36.0],
                                egui::Button::new(egui::RichText::new(icons::TASKS).size(23.0)),
                            )
                            .tip(&t!("selection.paste"));
                        let copy = ui
                            .add_sized(
                                [36.0, 36.0],
                                egui::Button::new(egui::RichText::new(icons::COPY).size(23.0)),
                            )
                            .tip(&t!("command.terminal.copy"));
                        let label = match zone {
                            SelectionZone::Terminal => t!("selection.terminal"),
                            SelectionZone::Command => t!("selection.command"),
                            SelectionZone::Output => t!("selection.output"),
                        };
                        let expand = ui
                            .add_sized([36.0, 36.0], egui::Button::new(""))
                            .tip(&label);
                        icons::selection_zone(ui, &expand, zone);
                        let toggle = multiline
                            && ui
                                .add_sized(
                                    [36.0, 36.0],
                                    egui::Button::new(
                                        egui::RichText::new(icons::SELECTION).size(23.0),
                                    )
                                    .selected(block),
                                )
                                .tip(&t!("selection.block"))
                                .clicked();
                        let cancel = ui
                            .add_sized(
                                [36.0, 36.0],
                                egui::Button::new(egui::RichText::new(icons::CLOSE).size(23.0)),
                            )
                            .tip(&t!("selection.cancel"));
                        (
                            paste.clicked(),
                            copy.clicked(),
                            expand.clicked(),
                            toggle,
                            cancel.clicked(),
                        )
                    })
                    .inner
                })
                .inner
        })
        .inner;
    if paste {
        app.paste_selection();
    }
    if copy {
        app.run_command(AppCommand::Copy, ui.ctx());
    }
    if expand {
        app.session.command(Command::SelectZone(zone));
    }
    if toggle {
        app.session.command(Command::SelectToggleBlock);
    }
    if cancel {
        app.leave_selection();
    }
}

fn far_side(area: Rect, pins: [Option<Pos2>; 2]) -> bool {
    let left = pins
        .iter()
        .flatten()
        .map(|pin| pin.x - area.left())
        .fold(f32::INFINITY, f32::min);
    let right = pins
        .iter()
        .flatten()
        .map(|pin| area.right() - pin.x)
        .fold(f32::INFINITY, f32::min);
    right >= left
}

fn pin_position(area: Rect, tip: Pos2, start: bool) -> Pos2 {
    let direction = if start { -1.0 } else { 1.0 };
    let visible = area.shrink2(area.size().min(vec2(PIN_RADIUS, PIN_RADIUS)) * 0.5);
    let touch = area.shrink2(area.size().min(Vec2::splat(PIN_REACH)) * 0.5);
    let y = tip.y + direction * PIN_REACH * 0.5;
    if y < visible.top() || y > visible.bottom() {
        let x = tip.x + direction * PIN_REACH * 0.7;
        let x = if x < touch.left() || x > touch.right() {
            tip.x - direction * PIN_REACH * 0.7
        } else {
            x
        };
        pos2(x, tip.y - direction * PIN_REACH * 0.4).clamp(touch.min, touch.max)
    } else {
        pos2(tip.x, y).clamp(visible.min, visible.max)
    }
}

struct Pin {
    point: Option<Pos2>,
    start: bool,
    left: bool,
    id: egui::Id,
}

fn pin(app: &mut App, ui: &Ui, area: Rect, grid: Rect, cell: Vec2, pin: Pin) -> bool {
    let Pin {
        point,
        start,
        left,
        id,
    } = pin;
    let direction = if start { -1.0 } else { 1.0 };
    let horizontal = if left { -1.0 } else { 1.0 };
    let tip = point.unwrap_or_else(|| area.center())
        + vec2(cell.x * horizontal, cell.y * direction) * 0.5;
    let center = pin_position(area, tip, start);
    let stem = tip - vec2(0.0, cell.y * direction);
    let offset_id = id.with("offset");
    let label = if start {
        t!("selection.start")
    } else {
        t!("selection.end")
    };
    let response = egui::Area::new(id)
        .order(crate::ui::plates::ORDER)
        .movable(false)
        .fixed_pos(center)
        .pivot(Align2::CENTER_CENTER)
        .show(ui.ctx(), |ui| {
            let (rect, response) =
                ui.allocate_exact_size(vec2(PIN_REACH, PIN_REACH), egui::Sense::drag());
            let color = ui.visuals().selection.stroke.color;
            let center = rect.center();
            let painter = ui.painter().with_clip_rect(area);
            let stroke = egui::Stroke::new(2.0, color);
            if point.is_some() {
                painter.line_segment([stem, tip], stroke);
                painter.line_segment([tip, center], stroke);
                painter.circle_filled(center, PIN_RADIUS, color);
            }
            response
                .named(&label)
                .on_hover_cursor(egui::CursorIcon::Grab)
        })
        .inner;
    if response.drag_started()
        && let Some(point) = point
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        ui.data_mut(|data| data.insert_temp(offset_id, point - origin));
    }
    let pointer = response.interact_pointer_pos();
    let scroll = zyt_term_egui::selection_scroll(
        ui,
        &response,
        area,
        cell.y,
        pointer.filter(|_| response.dragged()),
    );
    if (response.dragged() || response.drag_stopped())
        && let Some(pointer) = pointer
        && let Some(offset) = ui.data(|data| data.get_temp::<Vec2>(offset_id))
    {
        let local = (pointer + offset).clamp(area.min, area.max - vec2(0.01, 0.01)) - grid.min;
        let column = (local.x / cell.x) as usize;
        let row = (local.y / cell.y) as usize;
        if response.drag_started() {
            app.session
                .command(Command::SelectMoveEnd { start, column, row });
        }
        let scrolled = scroll.is_some();
        if let Some(scroll) = scroll {
            app.session.command(scroll);
        }
        if !response.drag_started() || scrolled {
            app.session.command(Command::SelectUpdate { column, row });
        }
        if response.drag_stopped() {
            app.session
                .ask(crate::session::Purpose::Publish, Command::Copy);
        }
    }
    if !response.dragged() {
        ui.data_mut(|data| data.remove_temp::<Vec2>(offset_id));
    }
    response.dragged()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_bend_back_inside_at_screen_edges() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0));
        let straight = pin_position(area, pos2(100.0, 50.0), true);
        assert_eq!(straight.x, 100.0);
        assert!(straight.y < 50.0);
        let top = pin_position(area, pos2(100.0, 0.0), true);
        let bottom = pin_position(area, pos2(100.0, 100.0), false);
        assert!(area.contains(top) && top.x < 100.0);
        assert!(area.contains(bottom) && bottom.x > 100.0);
        assert!(far_side(
            area,
            [Some(pos2(20.0, 20.0)), Some(pos2(80.0, 20.0))]
        ));
    }
}
