//! Selection expansion and shell marks.

use super::{Flags, Terminal, plain};
use crate::event::TerminalEvent;
use crate::osc::{MarkKind, OscReport};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::selection::{SelectionRange, SelectionType};
use alacritty_terminal::term::cell::LineLength;
use alacritty_terminal::term::{TermMode, point_to_viewport};

/// Where a command began, written so that it survives scrolling.
///
/// `grid().cursor.point` names a line of the screen, and the screen moves: one
/// line of output pushes everything up by one, so a line recorded before the
/// command ran would name another row by the time the command is read back.
/// What ever left the screen is the scrollback, and it grows by exactly what
/// the screen moved, so the two added together stand still.
#[derive(Debug, Clone, Copy)]
pub(super) struct CommandStart {
    /// Line, counted from the oldest line the scrollback ever held.
    line: i64,
    /// Column the typing began in.
    column: usize,
}

/// Expansion offered for the current selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionAction {
    /// Row of the button in the viewport.
    pub row: usize,
    /// Whether the button belongs above the boundary.
    pub top: bool,
    /// Text the action takes in.
    pub kind: SelectionActionKind,
    terminal: u64,
    revision: u64,
}

/// Text a selection expansion takes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionActionKind {
    /// One more grid line.
    Line,
    /// The whole shell command.
    Command,
    /// The whole shell command output.
    Output,
}

/// Text selected by the single zone button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionZone {
    /// Screen and scrollback.
    #[default]
    Terminal,
    /// Input marked by the shell.
    Command,
    /// Output marked by the shell.
    Output,
}

pub(super) struct SelectionRegion {
    kind: SelectionActionKind,
    start: CommandStart,
    end: CommandStart,
}

impl Terminal {
    /// Follows the marks of a shell far enough to read the command back.
    ///
    /// What was typed is not in any sequence: it is the text the shell echoed
    /// between the mark that opens the command and the mark that opens its
    /// output, so it is read out of the grid at the moment the second mark
    /// arrives. A mark that opens a prompt or ends a command drops whatever
    /// was recorded, because nothing may be read between those two.
    pub(super) fn note_mark(&mut self, report: &OscReport) {
        let OscReport::Mark(kind) = report else {
            return;
        };
        match kind {
            MarkKind::CommandStart => {
                self.output_start = None;
                self.command_start = Some(self.mark_here());
            }
            MarkKind::OutputStart => {
                self.output_start = Some(self.mark_here());
                let Some(start) = self.command_start.take() else {
                    return;
                };
                self.finish_region(SelectionActionKind::Command, start);
                let Some(start) = self.mark_now(&start) else {
                    return;
                };
                let Some(end) = self.cell_before_cursor() else {
                    return;
                };
                if end < start {
                    return;
                }
                let line = plain(self.term.bounds_to_string(start, end).trim());
                if !line.is_empty() {
                    self.pending.push(TerminalEvent::Command(line));
                }
            }
            MarkKind::PromptStart | MarkKind::CommandEnd(_) => {
                self.command_start = None;
                if let Some(start) = self.output_start.take() {
                    self.finish_region(SelectionActionKind::Output, start);
                }
            }
        }
    }

    pub(super) fn advance(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.track_grid_scroll(|this| this.parser.advance(&mut this.term, bytes));
    }

    pub(super) fn clear_selection_regions(&mut self) {
        self.selection_origin = None;
        self.command_start = None;
        self.output_start = None;
        self.selection_regions.clear();
        self.oldest_text.set(None);
        self.dropped_lines = 0;
    }

    /// The history size stops growing at its limit. Follow the row allocations
    /// that the grid rotates to count the lines dropped from the oldest end.
    pub(super) fn track_grid_scroll(&mut self, update: impl FnOnce(&mut Self)) {
        if self.command_start.is_none()
            && self.output_start.is_none()
            && self.selection_regions.is_empty()
        {
            update(self);
            return;
        }
        let history = self.history_size() as i32;
        let alternate = self.term.mode().contains(TermMode::ALT_SCREEN);
        let last = self.size.rows as i32 - 1;
        let probes = [(history > 0).then_some(-1), Some(last)].map(|line| {
            line.map(|line| (line, &self.term.grid()[Line(line)][Column(0)] as *const _))
        });
        update(self);
        let new_history = self.history_size() as i32;
        if new_history < history || alternate != self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.clear_selection_regions();
        } else if new_history as usize >= self.scrollback {
            let overflow = probes
                .into_iter()
                .flatten()
                .find_map(|(line, row_id)| {
                    let expected = line - (new_history - history);
                    (-new_history..=expected)
                        .rev()
                        .find(|&at| std::ptr::eq(row_id, &self.term.grid()[Line(at)][Column(0)]))
                        .map(|at| expected - at)
                })
                .unwrap_or(last + 1 + new_history);
            self.dropped_lines += i64::from(overflow);
            for start in [&mut self.command_start, &mut self.output_start] {
                if start.is_some_and(|mark| mark.line < self.dropped_lines) {
                    *start = None;
                }
            }
            while self
                .selection_regions
                .front()
                .is_some_and(|region| region.start.line < self.dropped_lines)
            {
                self.selection_regions.pop_front();
            }
        }
    }

    fn finish_region(&mut self, kind: SelectionActionKind, start: CommandStart) {
        let Some(end) = self.cell_before_cursor() else {
            return;
        };
        let end = CommandStart {
            line: self.line_base() + i64::from(end.line.0),
            column: end.column.0,
        };
        if (start.line, start.column) > (end.line, end.column) {
            return;
        }
        while self.selection_regions.back().is_some_and(|region| {
            (region.end.line, region.end.column) >= (start.line, start.column)
        }) {
            self.selection_regions.pop_back();
        }
        self.selection_regions
            .push_back(SelectionRegion { kind, start, end });
    }

    /// Where the cursor stands, written so that it survives scrolling.
    fn mark_here(&self) -> CommandStart {
        let point = self.term.grid().cursor.point;
        CommandStart {
            line: self.line_base() + i64::from(point.line.0),
            column: point.column.0,
        }
    }

    fn line_base(&self) -> i64 {
        self.dropped_lines + self.history_size() as i64
    }

    /// The marked place as the grid numbers it now.
    fn mark_now(&self, start: &CommandStart) -> Option<Point> {
        (start.line >= self.dropped_lines).then(|| {
            Point::new(
                Line((start.line - self.line_base()) as i32),
                Column(start.column),
            )
        })
    }

    /// The cell before the cursor, excluding padding at a line break.
    fn cell_before_cursor(&self) -> Option<Point> {
        let grid = self.term.grid();
        let cursor = &grid.cursor;
        let point = cursor.point;
        if cursor.input_needs_wrap {
            return Some(point);
        }
        if point.column.0 > 0 {
            return Some(Point::new(point.line, Column(point.column.0 - 1)));
        }
        if point.line.0 <= -(self.history_size() as i32) {
            return None;
        }
        let line = point.line - 1_i32;
        let column = grid[line].line_length().0.saturating_sub(1);
        Some(Point::new(line, Column(column)))
    }

    /// An editor can move the cursor back into the command before Enter.
    fn input_end(&self) -> Point {
        let grid = self.term.grid();
        let mut line = grid.cursor.point.line;
        while line < grid.bottommost_line()
            && grid[line][grid.last_column()]
                .flags
                .contains(Flags::WRAPLINE)
        {
            line += 1;
        }
        Point::new(line, Column(grid[line].line_length().0.saturating_sub(1)))
    }

    /// The expansion available at a visible boundary of the selection.
    pub fn selection_action(&self) -> Option<SelectionAction> {
        self.selection_expansion().map(|(action, _)| action)
    }

    /// Applies an expansion and reports whether it still belonged to the selection.
    pub fn expand_selection(&mut self, action: SelectionAction) -> bool {
        let Some((current, range)) = self.selection_expansion() else {
            return false;
        };
        if current != action {
            return false;
        }
        let (anchor, caret) = if action.top {
            (range.end, range.start)
        } else {
            (range.start, range.end)
        };
        let kind = if range.is_block {
            SelectionType::Block
        } else {
            SelectionType::Simple
        };
        self.set_anchor(anchor);
        self.set_caret(caret);
        self.by_key = false;
        self.select(kind, anchor, caret);
        true
    }

    pub(super) fn remember_origin(&mut self, point: Point) {
        self.selection_origin = Some(CommandStart {
            line: self.line_base() + i64::from(point.line.0),
            column: point.column.0,
        });
    }

    fn shell_region(&self, point: Point) -> Option<(Point, Point, SelectionActionKind)> {
        let start_line = self.line_base() + i64::from(point.line.0);
        let index = self.selection_regions.partition_point(|region| {
            (region.start.line, region.start.column) <= (start_line, point.column.0)
        });
        let active = self
            .output_start
            .map(|start| (start, SelectionActionKind::Output))
            .or_else(|| {
                self.command_start
                    .map(|start| (start, SelectionActionKind::Command))
            })
            .and_then(|(start, kind)| {
                let end = if kind == SelectionActionKind::Command {
                    self.input_end()
                } else {
                    self.cell_before_cursor()?
                };
                Some((self.mark_now(&start)?, end, kind))
            });
        let completed = index
            .checked_sub(1)
            .and_then(|i| self.selection_regions.get(i))
            .and_then(|region| {
                Some((
                    self.mark_now(&region.start)?,
                    self.mark_now(&region.end)?,
                    region.kind,
                ))
            });
        active
            .into_iter()
            .chain(completed)
            .find(|&(start, end, _)| start <= point && point <= end)
    }

    pub(super) fn selection_zone(&self) -> (SelectionZone, Point, Point) {
        let grid = self.term.grid();
        let region = self
            .selection_origin
            .as_ref()
            .and_then(|origin| self.mark_now(origin))
            .or_else(|| self.anchor_point())
            .and_then(|point| self.shell_region(point));
        match region {
            Some((start, end, SelectionActionKind::Command)) => {
                (SelectionZone::Command, start, end)
            }
            Some((start, end, SelectionActionKind::Output)) => (SelectionZone::Output, start, end),
            _ => (
                SelectionZone::Terminal,
                Point::new(grid.topmost_line(), Column(0)),
                Point::new(grid.bottommost_line(), grid.last_column()),
            ),
        }
    }

    pub(crate) fn select_zone(&mut self, zone: SelectionZone) {
        let (current, start, end) = self.selection_zone();
        if self.selecting() && current == zone {
            self.by_key = false;
            self.set_anchor(start);
            self.set_caret(end);
            self.select(SelectionType::Simple, start, end);
        }
    }

    fn selection_expansion(&self) -> Option<(SelectionAction, SelectionRange)> {
        let mut range = self.selection_range()?;
        let grid = self.term.grid();
        let row = |point| {
            let row = point_to_viewport(grid.display_offset(), point)?.line;
            (row < self.size.rows).then_some(row)
        };
        let action = |row, top, kind| SelectionAction {
            row,
            top,
            kind,
            terminal: self.identity,
            revision: self.changes,
        };
        let top_first = self
            .caret_point()
            .is_some_and(|point| point.line == range.start.line);
        let sides = [top_first, !top_first];
        let history = grid.history_size() as i32;
        if !range.is_block
            && let Some((start, end, kind)) = self.shell_region(range.start)
            && range.end <= end
        {
            for top in sides {
                let (boundary, expands) = if top {
                    (start, range.start > start)
                } else {
                    (end, range.end < end)
                };
                if expands && let Some(row) = row(boundary) {
                    return Some((
                        action(row, top, kind),
                        SelectionRange::new(start, end, false),
                    ));
                }
            }
        }
        for top in sides {
            if top && let Some(row) = row(range.start) {
                let oldest = self.oldest_text.get().unwrap_or_else(|| {
                    let oldest = (-history..self.size.rows as i32)
                        .find(|&line| !grid[Line(line)].is_clear())
                        .unwrap_or(self.size.rows as i32);
                    self.oldest_text.set(Some(oldest));
                    oldest
                });
                if oldest < range.start.line.0 {
                    range.start.line -= 1_i32;
                    if !range.is_block {
                        range.start.column = Column(0);
                    }
                    return Some((action(row, true, SelectionActionKind::Line), range));
                }
            }
            if !top && let Some(row) = row(range.end) {
                let next = range.end.line + 1_i32;
                if (next.0..self.size.rows as i32).any(|line| !grid[Line(line)].is_clear()) {
                    range.end.line = next;
                    if !range.is_block {
                        range.end.column = Column(self.size.columns - 1);
                    }
                    return Some((action(row, false, SelectionActionKind::Line), range));
                }
            }
        }
        None
    }
}
