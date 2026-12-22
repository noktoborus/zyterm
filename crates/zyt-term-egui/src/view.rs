//! The terminal widget.

use crate::cache::{Painted, TerminalCache};
use crate::font::TerminalFont;
use crate::scrollbar;
use crate::theme::TerminalTheme;
use egui::epaint::{Mesh, Tessellator};
use egui::{Align2, Color32, Rect, Sense, Shape, Stroke, Ui, Vec2};
use zyt_term::{
    Cell, Command, CursorShape, GapPart, Key, MouseButton, NullPart, RenderableContent,
    SelectionKind, Snapshot, encode_key, encode_mouse, gap_part, null_part,
};

/// Whether a cell carries a character worth drawing.
/// The colour of the toolkit as this crate's own type, which is what the
/// emulation is told the page is painted in.
fn rgb_of(color: egui::Color32) -> zyt_term::Rgb {
    zyt_term::Rgb {
        r: color.r(),
        g: color.g(),
        b: color.b(),
    }
}

fn drawn(cell: &Cell) -> bool {
    !cell.style.wide_spacer && cell.ch != ' ' && cell.ch != '\0'
}

/// Palette entry the frame of a run of NUL bytes is drawn in, the bright red.
///
/// It is the red of the palette of the application and never the one a program
/// painted over: the frame is this program saying what the cells are, and a
/// program that repaints its red must not be able to paint the mark away.
const NULL_FRAME: usize = 9;

/// Where a dash of the rule of a gap begins and ends in its cell, as shares of
/// the width: a gap between two dashes is what makes the rule a dashed one.
const GAP_DASH: (f32, f32) = (0.15, 0.75);

/// Width of the scrollbar on the right edge.
const SCROLLBAR_WIDTH: f32 = 12.0;
/// Width of the bar while the pointer is elsewhere.
const SCROLLBAR_IDLE_WIDTH: f32 = 4.0;

/// How deep into the view the band that creeps a dragged selection reaches,
/// in cells.
const SELECTION_EDGE_CELLS: f32 = 1.5;
/// Rows a second the page creeps at the inner edge of that band.
const SELECTION_EDGE_SLOWEST: f32 = 2.0;
/// Rows a second it creeps at the edge of the view and past it.
const SELECTION_EDGE_FASTEST: f32 = 40.0;
/// The longest frame the creep counts, so a frame the window missed moves the
/// page by a frame and not by the gap.
const SELECTION_EDGE_FRAME: f32 = 0.1;

/// A hyperlink the pointer is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkTarget {
    /// Address of the link.
    pub uri: String,
    /// Text shown for it.
    pub text: String,
}

/// What the widget produced during one frame.
#[derive(Debug, Clone)]
pub struct TerminalOutput {
    /// Bytes that must be written to the device.
    pub bytes: Vec<u8>,
    /// New grid size when the widget area changed: the size the area holds,
    /// for the owner of the terminal to give the grid — at once, or under
    /// `auto_resize(false)` when it may.
    pub resized: Option<(usize, usize)>,
    /// What the widget asks of the terminal, in order, for its owner to apply
    /// with [`zyt_term::Terminal::apply`].
    ///
    /// The text of a selection the user asked to copy is asked for here
    /// ([`Command::Copy`]) and comes back as the answer of the terminal.
    pub commands: Vec<Command>,
    /// Where the grid stands in the area: from its top left corner, as large as
    /// the grid, no larger than the area.
    pub grid: egui::Rect,
    /// The grid is wider than the area, and its right side is cut.
    pub cut_right: bool,
    /// The grid is taller than the area, and its bottom is cut.
    pub cut_bottom: bool,
    /// Link under the pointer.
    pub hovered_link: Option<LinkTarget>,
    /// Link the user opened with the left button.
    pub opened_link: Option<LinkTarget>,
    /// Link the user asked a menu for with the right button.
    pub link_menu: Option<LinkTarget>,
    /// Picture the user asked a menu for with the right button.
    ///
    /// It is the number of a picture of the terminal, which the owner asks
    /// `Terminal::picture` about: what a picture is good for is the caller's
    /// business, and by the time an entry of that menu is chosen the picture
    /// may have been dropped.
    pub image_menu: Option<zyt_term::ImageId>,
    /// A long touch asked for the context menu.
    pub context_requested: bool,
    /// True while the program reads the mouse itself.
    pub wants_mouse: bool,
    /// The middle button was clicked, which pastes in a terminal.
    pub paste_requested: bool,
    /// The view stood on row −1 this frame ([`TerminalView::above_top`]).
    pub at_above_top: bool,
    /// Row −1 was clicked.
    pub above_top_pressed: bool,
}

impl Default for TerminalOutput {
    fn default() -> Self {
        Self {
            bytes: Vec::new(),
            resized: None,
            commands: Vec::new(),
            grid: egui::Rect::NOTHING,
            cut_right: false,
            cut_bottom: false,
            hovered_link: None,
            opened_link: None,
            link_menu: None,
            image_menu: None,
            context_requested: false,
            wants_mouse: false,
            paste_requested: false,
            at_above_top: false,
            above_top_pressed: false,
        }
    }
}

/// Immediate mode terminal widget.
pub struct TerminalView<'a> {
    content: &'a RenderableContent,
    revision: u64,
    cache: &'a mut TerminalCache,
    theme: &'a TerminalTheme,
    font: &'a TerminalFont,
    focused: bool,
    auto_resize: bool,
    resize_delay: std::time::Duration,
    links: bool,
    program_colors: bool,
    mouse_reports: bool,
    selection_ends: bool,
    cursor: bool,
    reported_area: Option<Vec2>,
    /// Which cells of the page the pictures are drawn over.
    ///
    /// It is read off the page once a frame, before the text is laid out,
    /// because a cell a picture covers draws no character of its own.
    drawn: crate::picture::Drawn,
    above_top: Option<crate::AboveTop>,
}

impl<'a> TerminalView<'a> {
    /// Widget drawing the page of a snapshot.
    ///
    /// The widget holds no terminal: what it wants changed comes out as
    /// [`TerminalOutput::commands`]. The cache keeps the shapes of the grid
    /// between frames, so a frame that would paint the same revision of the
    /// page again paints the kept picture.
    pub fn new(
        snapshot: &'a Snapshot,
        cache: &'a mut TerminalCache,
        theme: &'a TerminalTheme,
        font: &'a TerminalFont,
    ) -> Self {
        Self {
            content: snapshot.page(),
            revision: snapshot.revision(),
            cache,
            theme,
            font,
            focused: true,
            auto_resize: true,
            resize_delay: std::time::Duration::ZERO,
            links: true,
            program_colors: true,
            mouse_reports: true,
            selection_ends: true,
            cursor: true,
            reported_area: None,
            drawn: crate::picture::Drawn::default(),
            above_top: None,
        }
    }

    /// A row past the oldest line, row −1: the view may scroll one row past
    /// the top of the scrollback onto it, and it is drawn as the line of a gap
    /// is, saying `row.text`. [`TerminalOutput::at_above_top`] says the view
    /// stands on it, [`TerminalOutput::above_top_pressed`] that it was clicked.
    /// `None`, the view stops at the oldest line.
    pub fn above_top(mut self, row: Option<crate::AboveTop>) -> Self {
        self.above_top = row;
        self
    }

    /// Whether the cursor is drawn at all: a view beside the one the keys go
    /// to may leave it out, so one cursor stands in the window.
    pub fn cursor(mut self, cursor: bool) -> Self {
        self.cursor = cursor;
        self
    }

    /// The area whose size the view reports ([`TerminalOutput::resized`]),
    /// when the view is drawn in a part of it: views drawn side by side, the
    /// whole of them sized as one. `None`, the area the view is drawn in.
    pub fn report_area(mut self, area: Option<Vec2>) -> Self {
        self.reported_area = area;
        self
    }

    /// Marks the widget as focused, which changes the cursor shape.
    ///
    /// The cursor is drawn over the kept picture and not into it, so this
    /// changes nothing the picture is built from and costs no frame.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Enables or disables resizing the grid to the widget area.
    ///
    /// Without it the grid keeps the size its owner gives it and is drawn from
    /// the top left corner, short of the area or cut by it, and the size the
    /// area holds is still reported in [`TerminalOutput::resized`] — once it has
    /// stood still for the delay, and only when it changed — so the owner can
    /// ask whoever sets the size for it.
    pub fn auto_resize(mut self, auto_resize: bool) -> Self {
        self.auto_resize = auto_resize;
        self
    }

    /// How long the area has to stand still before the grid takes its size.
    ///
    /// Until then the grid keeps the size the program was last told and is
    /// drawn at it, cut by the area or short of it, so a window being dragged
    /// is one reflow and one new size for the program instead of one a frame.
    /// The first size of the area is taken at once. Nothing by default.
    pub fn resize_delay(mut self, delay: std::time::Duration) -> Self {
        self.resize_delay = delay;
        self
    }

    /// Enables or disables the colors a program set for itself.
    ///
    /// Disabled, the palette of the caller is what the terminal wears, whatever
    /// the program asked for.
    pub fn program_colors(mut self, program_colors: bool) -> Self {
        self.program_colors = program_colors;
        self
    }

    /// Answers the mouse reports a program asked for, or keeps the mouse here.
    ///
    /// Disabled, a program that asked for the mouse is not answered and the
    /// pointer does what it does in a terminal nobody asked anything of: it
    /// selects, it scrolls and it leaves the buttons to the caller. What the
    /// program asked for is not changed by it — it is left unanswered — so
    /// enabling it again hands the mouse straight back.
    pub fn mouse_reports(mut self, mouse_reports: bool) -> Self {
        self.mouse_reports = mouse_reports;
        self
    }

    /// The modes the widget acts on, which are the modes of the terminal with
    /// the mouse taken out while the caller keeps it.
    fn modes(&self) -> zyt_term::TerminalModes {
        let mut modes = self.content.modes;
        modes.mouse_report &= self.mouse_reports;
        modes
    }

    /// Shows or hides the bar that says where a selection would begin.
    ///
    /// Hidden, the place is still kept and `Shift` and a press still select
    /// from it: what goes away is the mark of it and nothing else. It is a
    /// thing drawn over the grid wherever the last press landed, which is a
    /// mark some readers want and others read as a cursor of a second kind, so
    /// the caller says which it is.
    pub fn selection_ends(mut self, selection_ends: bool) -> Self {
        self.selection_ends = selection_ends;
        self
    }

    /// Enables or disables the links a program reported.
    ///
    /// Disabled, a link is neither underlined nor reported to the caller, so
    /// the text stays text.
    pub fn links(mut self, links: bool) -> Self {
        self.links = links;
        self
    }

    /// Underlines the links of one row, dotted.
    ///
    /// A link is underlined where it stands, so the underline belongs to the
    /// row it runs through and is kept with it. The link under the pointer is
    /// underlined solid over the top of this, which is what covers the dots.
    fn paint_row_links(
        &self,
        shapes: &mut Vec<Shape>,
        cells: &[Cell],
        origin: egui::Pos2,
        cell: Vec2,
        row: usize,
    ) {
        if !self.links || self.content.links.is_empty() {
            return;
        }

        for (column, grid_cell) in cells.iter().enumerate() {
            if grid_cell.link.is_none() {
                continue;
            }

            let y = origin.y + (row as f32 + 1.0) * cell.y - 1.0;
            let left = origin.x + column as f32 * cell.x;
            let color = self.resolve(grid_cell.fg);

            let mut dot = left;
            while dot < left + cell.x {
                let end = (dot + 1.5).min(left + cell.x);
                shapes.push(Shape::line_segment(
                    [egui::pos2(dot, y), egui::pos2(end, y)],
                    Stroke::new(1.0, color),
                ));
                dot += 3.0;
            }
        }
    }

    /// Underlines the link under the pointer, solid, wherever it stands.
    ///
    /// It is drawn beside the kept picture and not into it: the pointer finds
    /// another link as often as it is moved, and a picture that had to be built
    /// again for it would be built again for every link the pointer crosses.
    /// A handful of lines a frame is nothing, and the dotted underline of the
    /// link, which belongs to the text, is covered by them.
    fn paint_hovered_link(
        &self,
        painter: &egui::Painter,
        origin: egui::Pos2,
        cell: Vec2,
        hovered: Option<&LinkTarget>,
    ) {
        if !self.links {
            return;
        }
        let Some(target) = hovered else {
            return;
        };

        let columns = self.content.columns.max(1);
        for (index, grid_cell) in self.content.cells.iter().enumerate() {
            let Some(id) = grid_cell.link else {
                continue;
            };
            if self.content.links.get(usize::from(id.0)) != Some(&target.uri) {
                continue;
            }

            let row = index / columns;
            let column = index % columns;
            let y = origin.y + (row as f32 + 1.0) * cell.y - 1.0;
            let left = origin.x + column as f32 * cell.x;

            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(left + cell.x, y)],
                Stroke::new(1.0, self.resolve(grid_cell.fg)),
            );
        }
    }

    /// Tells a program that reads the mouse where the pointer went.
    ///
    /// A press and a release alone are not enough for an editor: a selection
    /// with the mouse needs the motion between them, which is reported while a
    /// button is held (1002) or at all times (1003). Only a change of cell is
    /// reported, so a slow line is not flooded.
    #[allow(clippy::too_many_arguments)]
    fn report_motion(
        &self,
        ui: &Ui,
        held: Option<egui::PointerButton>,
        column: usize,
        row: usize,
        modifiers: zyt_term::Modifiers,
        modes: zyt_term::TerminalModes,
        output: &mut TerminalOutput,
    ) {
        if !modes.mouse_drag && !modes.mouse_motion {
            return;
        }
        if held.is_none() && !modes.mouse_motion {
            return;
        }

        let id = ui.scope_id().with("terminal_pointer_cell");
        let last: Option<(usize, usize)> = ui.data(|data| data.get_temp(id));
        if last == Some((column, row)) {
            return;
        }
        ui.data_mut(|data| data.insert_temp(id, (column, row)));

        let button = match held {
            Some(egui::PointerButton::Primary) => MouseButton::LeftMove,
            Some(egui::PointerButton::Middle) => MouseButton::MiddleMove,
            Some(egui::PointerButton::Secondary) => MouseButton::RightMove,
            _ => MouseButton::NoneMove,
        };
        if let Some(bytes) = encode_mouse(button, true, column, row, modifiers, modes) {
            output.bytes.extend(bytes);
        }
    }

    /// Background in use: the one the program set, else the one of the theme.
    fn background(&self) -> egui::Color32 {
        match self.content.background.filter(|_| self.program_colors) {
            Some(color) => egui::Color32::from_rgb(color.r, color.g, color.b),
            None => self.theme.background,
        }
    }

    /// Foreground in use: the one the program set, else the one of the theme.
    fn foreground(&self) -> egui::Color32 {
        match self.content.foreground.filter(|_| self.program_colors) {
            Some(color) => egui::Color32::from_rgb(color.r, color.g, color.b),
            None => self.theme.foreground,
        }
    }

    /// Color of the cursor: the one the program set for it, the foreground it
    /// set where it set no cursor color, and the cursor color of the theme
    /// where it set neither or may not have either.
    ///
    /// A program that paints the screen in its own pair and leaves the cursor
    /// alone would otherwise draw it in a color of the theme against a
    /// background of its own, which is how a cursor goes missing.
    fn cursor_color(&self) -> egui::Color32 {
        if self.program_colors {
            if let Some(color) = self.content.cursor_color {
                return egui::Color32::from_rgb(color.r, color.g, color.b);
            }
            if self.content.foreground.is_some() {
                return self.foreground();
            }
        }
        self.theme.cursor
    }

    /// One entry of the color table as the program painted it, where it did and
    /// where it may.
    ///
    /// The table is empty until a program paints over it, so an ordinary
    /// snapshot answers nothing here and every cell is drawn in the colors of
    /// the theme.
    fn painted(&self, index: u8) -> Option<egui::Color32> {
        if !self.program_colors {
            return None;
        }
        let color = (*self.content.palette.get(usize::from(index))?)?;
        Some(egui::Color32::from_rgb(color.r, color.g, color.b))
    }

    /// One cell color, with what the program set taken into account.
    fn resolve(&self, color: zyt_term::Color) -> egui::Color32 {
        match color {
            zyt_term::Color::Background => self.background(),
            zyt_term::Color::Foreground => self.foreground(),
            zyt_term::Color::Palette(index) | zyt_term::Color::Indexed(index) => self
                .painted(index)
                .unwrap_or_else(|| self.theme.resolve(color)),
            other => self.theme.resolve(other),
        }
    }

    /// Gives the grid the size of the area, once the area has stood still for
    /// the delay. Report cell pixels with the grid so a zoom cannot send
    /// the console an early resize with the old row and column counts.
    fn follow_area(&mut self, ui: &Ui, area: egui::Vec2, cell: Vec2, output: &mut TerminalOutput) {
        let wanted = self.font.grid_size(ui.ctx(), area);
        let now = ui.input(|input| input.time);
        let current = match self.auto_resize {
            true => (self.content.columns, self.content.rows),
            false => self.cache.reported().unwrap_or_default(),
        };
        let step = self
            .cache
            .resize()
            .step(current, wanted, now, self.resize_delay.as_secs_f64());
        match step {
            crate::resize::Step::Settled => {}
            crate::resize::Step::Now if !self.auto_resize => {
                self.cache.set_reported(wanted);
                output.resized = Some(wanted);
            }
            crate::resize::Step::Now => output.resized = Some(wanted),
            crate::resize::Step::Wait(seconds) => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(seconds));
                return;
            }
        }
        let scale = ui.ctx().pixels_per_point();
        output.commands.push(Command::CellSize {
            width: (cell.x * scale).round().max(1.0) as usize,
            height: (cell.y * scale).round().max(1.0) as usize,
        });
    }

    /// Draws the widget and handles mouse and touch input.
    pub fn show(mut self, ui: &mut Ui) -> (egui::Response, TerminalOutput) {
        let mut output = TerminalOutput::default();
        let cell = self.font.cell_size(ui.ctx());
        let area = ui.available_size();
        let (response, painter) = ui.allocate_painter(area, self.sense());
        let full_rect = response.rect;
        let above_id = response.id.with("above_top");
        if self.above_top.is_none() || self.content.display_offset < self.content.history_size {
            crate::above::stand(ui, above_id, false);
        }
        let above = crate::above::standing(ui, above_id);
        let shift = if above { cell.y } else { 0.0 };
        let grid_rect = full_rect.translate(Vec2::new(0.0, shift));
        let origin = grid_rect.min;

        self.follow_area(
            ui,
            self.reported_area.unwrap_or(full_rect.size()),
            cell,
            &mut output,
        );

        // What the page is painted in is this side of the wall as well: a
        // theme, and whether a program may repaint it.
        output
            .commands
            .push(Command::Colors(zyt_term::DefaultColors {
                foreground: rgb_of(self.foreground()),
                background: rgb_of(self.background()),
                cursor: rgb_of(self.cursor_color()),
            }));
        output
            .commands
            .push(Command::Scheme(zyt_term::ColorScheme::of(rgb_of(
                self.theme.background,
            ))));

        self.keep_keyboard(ui, &response);

        let grabs_mouse = self.modes().mouse_report;
        let on_scrollbar = !grabs_mouse
            && self
                .scrollbar_geometry(full_rect)
                .map(|(track, _)| ui.rect_contains_pointer(track))
                .unwrap_or(false);
        let pinching = ui.input(|input| input.multi_touch().is_some());
        let touch = crate::touch::read(ui, &response, on_scrollbar, pinching, cell.y);
        if let Some(touch) = touch {
            self.handle_touch(ui, response.id, touch, origin, cell, &mut output);
        } else if !on_scrollbar && !pinching {
            output.above_top_pressed = above
                && response.clicked()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|pointer| pointer.y < origin.y);
            self.handle_mouse(ui, &response, cell, origin, &mut output);
        }
        if !grabs_mouse && !pinching {
            self.handle_scrollbar(ui, full_rect, &mut output);
        }

        // Which cells the pictures are drawn over is worked out before the
        // text is laid out: a cell a picture covers draws no character, and a
        // picture with the words behind it showing through its transparent
        // pixels would be the line and the picture at once.
        self.drawn = crate::picture::Drawn::of(self.content);
        self.paint_cached_grid(ui, &painter, grid_rect, cell);
        self.cache
            .draw_pictures(ui, &painter, self.content, &self.drawn, origin, cell);
        self.paint_cursor(&painter, full_rect.min, cell);
        self.paint_selection_ends(&painter, full_rect.min, cell);
        self.paint_hovered_link(&painter, origin, cell, output.hovered_link.as_ref());
        if output.hovered_link.is_some() && opens_link_now(ui) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if let Some(row) = self.above_top.as_ref().filter(|_| above) {
            crate::above::paint(
                &painter,
                Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), cell.y)),
                cell,
                &self.font.font_id(),
                &row.text,
                self.theme.palette[NULL_FRAME],
                self.background(),
            );
        }
        self.paint_scrollbar(ui, &painter, full_rect);

        let (columns, rows) = (self.content.columns, self.content.rows);
        let size = Vec2::new(columns as f32 * cell.x, rows as f32 * cell.y);
        output.grid = Rect::from_min_size(origin, size).intersect(full_rect);
        output.cut_right = size.x > full_rect.width() + 0.5;
        output.cut_bottom = size.y > full_rect.height() + 0.5;
        output.wants_mouse = self.modes().mouse_report;
        output.at_above_top = self.above_top.is_some() && crate::above::standing(ui, above_id);
        (response, output)
    }

    /// Columns and rows of the page.
    fn size(&self) -> (usize, usize) {
        (self.content.columns, self.content.rows)
    }

    /// What the widget senses.
    ///
    /// The mouse is answered either way, but only the focused part of the
    /// interface stands in the focus order of the toolkit: a terminal that is
    /// not it would take the keyboard from whatever is — Tab and the arrow keys
    /// walk every focusable widget of the frame — and never give it back,
    /// because [`Self::keep_keyboard`] leaves it where it found it.
    fn sense(&self) -> Sense {
        if self.focused {
            Sense::click_and_drag()
        } else {
            Sense::CLICK | Sense::DRAG
        }
    }

    /// Keeps the keyboard inside the terminal.
    ///
    /// The toolkit moves the focus with Tab and the arrow keys, which would
    /// take those keys away from the device. While the terminal is the focused
    /// part of the interface it therefore holds the toolkit focus as well and
    /// locks those keys to itself; the caller decides when to hand the keyboard
    /// somewhere else.
    fn keep_keyboard(&self, ui: &Ui, response: &egui::Response) {
        if !self.focused {
            return;
        }

        let mine = ui.memory(|memory| memory.has_focus(response.id));
        if !mine && (response.clicked() || ui.memory(|memory| memory.focused().is_none())) {
            response.request_focus();
        }

        if ui.memory(|memory| memory.has_focus(response.id)) {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
    }

    /// Geometry of the scrollbar track and its thumb, when there is history.
    fn scrollbar_geometry(&self, rect: Rect) -> Option<(Rect, Rect)> {
        let history = self.content.history_size;
        if history == 0 {
            return None;
        }

        let track = Rect::from_min_max(
            egui::pos2(rect.max.x - SCROLLBAR_WIDTH, rect.min.y),
            rect.max,
        );
        let metrics = scrollbar::metrics(
            track.height(),
            self.content.rows,
            history,
            self.content.display_offset,
        );
        let thumb = Rect::from_min_size(
            egui::pos2(track.min.x + 2.0, track.min.y + metrics.top),
            Vec2::new(SCROLLBAR_WIDTH - 4.0, metrics.height),
        );
        Some((track, thumb))
    }

    fn handle_scrollbar(&mut self, ui: &Ui, rect: Rect, output: &mut TerminalOutput) {
        let Some((track, thumb)) = self.scrollbar_geometry(rect) else {
            return;
        };

        // The left button and no other: the bar is a control the pointer
        // takes hold of, and the right button held over it is the page being
        // dragged, which is another thing entirely.
        let response = ui.interact(
            track,
            ui.scope_id().with("terminal_scrollbar"),
            self.sense(),
        );
        if !response.dragged_by(egui::PointerButton::Primary)
            && !response.clicked_by(egui::PointerButton::Primary)
        {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };

        let offset = scrollbar::offset_at(
            track.height(),
            thumb.height(),
            self.content.history_size,
            pointer.y - track.min.y,
        );
        output.commands.push(Command::ScrollTo(offset));
    }

    /// Draws the bar over the text, so it takes no column of its own and
    /// nothing of the interface stands beside a background a program painted.
    fn paint_scrollbar(&self, ui: &Ui, painter: &egui::Painter, rect: Rect) {
        let Some((track, thumb)) = self.scrollbar_geometry(rect) else {
            return;
        };
        let hovered = ui.rect_contains_pointer(track);

        let width = if hovered {
            SCROLLBAR_WIDTH - 4.0
        } else {
            SCROLLBAR_IDLE_WIDTH
        };
        let bar = Rect::from_min_size(
            egui::pos2(track.max.x - width - 2.0, thumb.min.y),
            Vec2::new(width, thumb.height()),
        );
        let color = if hovered {
            self.foreground().gamma_multiply(0.7)
        } else {
            self.foreground().gamma_multiply(0.4)
        };
        painter.rect_filled(bar, 3.0, color);
    }

    fn handle_mouse(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        cell: Vec2,
        origin: egui::Pos2,
        output: &mut TerminalOutput,
    ) {
        let modes = self.modes();
        let position = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .map(|pointer| grid_position(pointer, origin, cell, self.size()));

        if response.hovered() {
            let pages = crate::wheel::notches(ui, response.id.with("pages"), |held| {
                held.shift && !held.ctrl && !held.command
            });
            if pages != 0 {
                self.scroll_wheel(ui, response.id, pages * self.content.rows as i32, output);
            }
        }

        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() >= 1.0 && response.hovered() {
            let lines = (scroll / cell.y).round() as i32;
            if lines != 0 {
                let modifiers = ui.input(|input| input.modifiers);
                if alt_held(ui, &modifiers) {
                    // The wheel with `Alt` held is the arrow keys, not the view
                    // moving: what the wheel steps through is then the history
                    // of the shell, or whatever list the program has under the
                    // cursor, and the scrollback stays where it was.
                    let key = wheel_key(lines);
                    for _ in 0..lines.abs().min(5) {
                        if let Some(bytes) = encode_key(
                            &key,
                            zyt_term::Modifiers::default(),
                            modes,
                            zyt_term::ShiftEnter::default(),
                        ) {
                            output.bytes.extend(bytes);
                        }
                    }
                } else {
                    self.scroll_lines(ui, response.id, lines, position, output);
                }
            }
        }

        let Some((column, row)) = position else {
            return;
        };

        let held = ui.input(|input| input.modifiers);
        let alt = alt_held(ui, &held);
        if modes.mouse_report && !forced_block(&held, alt) {
            let modifiers = crate::input_map::map_modifiers(&held);
            let mut held = None;

            for button in [
                egui::PointerButton::Primary,
                egui::PointerButton::Middle,
                egui::PointerButton::Secondary,
            ] {
                let (pressed, released, down) = ui.input(|input| {
                    (
                        input.pointer.button_pressed(button),
                        input.pointer.button_released(button),
                        input.pointer.button_down(button),
                    )
                });
                if down {
                    held = Some(button);
                }
                if !pressed && !released {
                    continue;
                }
                if let Some(mapped) = crate::input_map::map_button(button)
                    && let Some(bytes) =
                        encode_mouse(mapped, pressed, column, row, modifiers, modes)
                {
                    output.bytes.extend(bytes);
                }
            }

            self.report_motion(ui, held, column, row, modifiers, modes, output);
            return;
        }

        if response.clicked_by(egui::PointerButton::Middle) {
            output.paste_requested = true;
        }
        self.drag_scroll(ui, response, cell, output);
        self.selection_creep(ui, response, cell, output);

        let extending = extends_selection(&held, alt);

        if self.links
            && let Some(target) = link_at(self.content, column, row)
        {
            output.hovered_link = Some(target.clone());
            if response.clicked_by(egui::PointerButton::Primary) && opens_link(&held, alt) {
                output.opened_link = Some(target.clone());
            }
            if response.clicked_by(egui::PointerButton::Secondary) {
                output.link_menu = Some(target);
            }
        }

        // A picture is asked about the way a link is: the right button is a
        // question and not an act, and the left one belongs to the selection
        // whatever it is drawn over.
        if response.clicked_by(egui::PointerButton::Secondary)
            && let Some(id) = self
                .content
                .cell(column, row)
                .and_then(|cell| cell.image.map(|part| part.id))
        {
            output.image_menu = Some(id);
        }

        // Every selection begins where the button went down, and never where the
        // toolkit noticed the drag: it calls a press a drag once the pointer has
        // moved a few points, which on a grid of this size is a cell or two away
        // from what was aimed at.
        let (press_column, press_row) = self.press_cell(ui, response, origin, cell, position);
        let pointer = ui.input(|input| {
            (response.contains_pointer() && input.pointer.primary_pressed())
                .then(|| input.pointer.interact_pos())
                .flatten()
        });
        let clicks = count_clicks(ui, response.id.with("mouse_click_run"), pointer);
        let block = block_selection(&held, alt);

        let press = (press_column, press_row);
        let to_pointer = Command::SelectUpdate { column, row };
        let commands = &mut output.commands;
        if response.drag_started_by(egui::PointerButton::Primary) {
            commands.push(match extending {
                true => select_extend(press),
                false => select_start(drag_kind(clicks, block), press),
            });
            // The pointer has left that cell by now, so the far end goes where it
            // stands rather than waiting for the next frame to catch up.
            commands.push(to_pointer);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            commands.push(to_pointer);
        } else if response.drag_stopped_by(egui::PointerButton::Primary) {
            commands.push(Command::Copy);
        } else if response.clicked_by(egui::PointerButton::Primary) && extending {
            commands.extend([select_extend(press), Command::Copy]);
        } else if response.clicked_by(egui::PointerButton::Primary) && output.opened_link.is_none()
        {
            self.select_click(press, clicks, commands);
        }
    }

    fn select_click(&self, (column, row): (usize, usize), clicks: u8, commands: &mut Vec<Command>) {
        if clicks > 1 {
            commands.extend([
                select_start(drag_kind(clicks, false), (column, row)),
                Command::Copy,
            ]);
        } else if !self
            .content
            .cell(column, row)
            .is_some_and(|cell| cell.selected)
        {
            commands.extend([Command::SelectClear, Command::SelectAnchor { column, row }]);
        }
    }

    /// The cell the primary button went down on.
    ///
    /// The toolkit only keeps that place while the button is down, and a click is
    /// answered on the frame it comes up, so it is kept here from the press until
    /// the next one. Where the pointer is now is what answers for a press this
    /// widget never saw.
    fn press_cell(
        &self,
        ui: &Ui,
        response: &egui::Response,
        origin: egui::Pos2,
        cell: Vec2,
        position: Option<(usize, usize)>,
    ) -> (usize, usize) {
        let id = response.id.with("press_cell");
        let pressed = ui.input(|input| input.pointer.primary_pressed());
        if pressed
            && response.contains_pointer()
            && let Some(pointer) = ui.input(|input| input.pointer.press_origin())
        {
            let at = grid_position(pointer, origin, cell, self.size());
            ui.data_mut(|data| data.insert_temp(id, at));
            return at;
        }
        ui.data(|data| data.get_temp::<(usize, usize)>(id))
            .or(position)
            .unwrap_or_default()
    }

    fn handle_touch(
        &mut self,
        ui: &Ui,
        id: egui::Id,
        touch: crate::touch::Action,
        origin: egui::Pos2,
        cell: Vec2,
        output: &mut TerminalOutput,
    ) {
        use crate::touch::Action;
        let position = |pointer| grid_position(pointer, origin, cell, self.size());
        match touch {
            Action::Hold(pointer) => {
                let (column, row) = position(pointer);
                output.context_requested = true;
                if self.links {
                    output.link_menu = link_at(self.content, column, row);
                }
                output.image_menu = self
                    .content
                    .cell(column, row)
                    .and_then(|cell| cell.image.map(|part| part.id));
            }
            Action::Tap(pointer) if self.modes().mouse_report && !self.content.selecting => {
                let (column, row) = position(pointer);
                for pressed in [true, false] {
                    if let Some(bytes) = encode_mouse(
                        MouseButton::Left,
                        pressed,
                        column,
                        row,
                        zyt_term::Modifiers::default(),
                        self.modes(),
                    ) {
                        output.bytes.extend(bytes);
                    }
                }
            }
            Action::Tap(pointer) if pointer.y < origin.y => {
                output.above_top_pressed = crate::above::standing(ui, id.with("above_top"));
            }
            Action::Tap(pointer) => {
                let clicks = count_clicks(ui, id.with("touch_click_run"), Some(pointer));
                self.select_click(position(pointer), clicks, &mut output.commands);
            }
            Action::Scroll(lines, pointer) if lines != 0 => {
                if self.content.selecting {
                    self.scroll_wheel(ui, id, lines, output);
                } else {
                    self.scroll_lines(ui, id, lines, Some(position(pointer)), output);
                }
            }
            _ => {}
        }
    }

    /// Scrolls the page by the right button held down and the pointer moved.
    ///
    /// The page follows the pointer rather than running from it: what is
    /// dragged is the text itself, the way a finger moves it, so a pointer
    /// pulled down brings back what stood above. It is the right button
    /// because the left one selects and the middle one pastes, and it is only
    /// the drag: a right button pressed and let go where it was opened a menu
    /// before this and opens one still.
    ///
    /// What the pointer has moved is kept between frames in points and spent in
    /// whole lines, because a terminal scrolls in lines: a pointer moved by
    /// less than the height of one has not scrolled nothing, it has scrolled
    /// part of a line, and throwing that part away on every frame is a drag
    /// that moves a page by nothing.
    fn drag_scroll(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        cell: Vec2,
        output: &mut TerminalOutput,
    ) {
        let id = response.id.with("drag_scroll");
        if !response.dragged_by(egui::PointerButton::Secondary) {
            ui.data_mut(|data| data.remove_temp::<f32>(id));
            return;
        }

        let moved = ui.input(|input| input.pointer.delta().y);
        let lines = ui.data_mut(|data| {
            let carried: &mut f32 = data.get_temp_mut_or_default(id);
            let (lines, left) = dragged_lines(*carried, moved, cell.y);
            *carried = left;
            lines
        });

        if lines != 0 {
            output.commands.push(Command::Scroll(lines));
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }

    /// Gives scroll steps to a full-screen program that reads the mouse.
    fn scroll_lines(
        &mut self,
        ui: &Ui,
        id: egui::Id,
        lines: i32,
        position: Option<(usize, usize)>,
        output: &mut TerminalOutput,
    ) {
        let modes = self.modes();
        if !modes.mouse_report || !modes.alt_screen {
            self.scroll_wheel(ui, id, lines, output);
            return;
        }

        let button = if lines > 0 {
            MouseButton::WheelUp
        } else {
            MouseButton::WheelDown
        };
        if let Some((column, row)) = position {
            for _ in 0..lines.abs().min(5) {
                if let Some(bytes) = encode_mouse(
                    button,
                    true,
                    column,
                    row,
                    zyt_term::Modifiers::default(),
                    modes,
                ) {
                    output.bytes.extend(bytes);
                }
            }
        }
    }

    /// Scrolls by the wheel, onto row −1 past the top while the caller gives
    /// one, and off it again.
    fn scroll_wheel(&mut self, ui: &Ui, id: egui::Id, lines: i32, output: &mut TerminalOutput) {
        let above = id.with("above_top");
        if self.above_top.is_some() {
            let top = self.content.display_offset >= self.content.history_size;
            if lines > 0 && top {
                crate::above::stand(ui, above, true);
                return;
            }
            if lines < 0 && crate::above::standing(ui, above) {
                crate::above::stand(ui, above, false);
                output.commands.push(Command::Scroll(lines + 1));
                return;
            }
        }
        output.commands.push(Command::Scroll(lines));
    }

    /// Creeps the page while a selection is dragged against the top or the
    /// bottom of the view.
    ///
    /// A selection reaches what is on the page and nothing else, so a pointer
    /// held against an edge is somebody asking for the line beyond it. The page
    /// comes to the pointer rather than the pointer to the line: the band is
    /// measured in cells and the speed in rows a second, slowest where the band
    /// begins and fastest at the edge of the view, where the pointer has left
    /// it altogether. The far end of the selection is then put where the pointer
    /// stands, which is the row that has just arrived — the drag of the frame
    /// does that, and this runs before it.
    ///
    /// The part of a row a frame is worth is carried to the next one, the way
    /// `drag_scroll` carries it, and a frame is asked for while the band holds
    /// the pointer: a pointer standing still is no input and nothing else would
    /// wake the window.
    fn selection_creep(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        cell: Vec2,
        output: &mut TerminalOutput,
    ) {
        let id = response.id.with("selection_creep");
        let forget = || ui.data_mut(|data| data.remove_temp::<f32>(id));

        let pointer = response
            .interact_pointer_pos()
            .filter(|_| response.dragged_by(egui::PointerButton::Primary))
            .filter(|_| self.content.selecting);
        let Some(pointer) = pointer else {
            forget();
            return;
        };

        let rate = edge_rate(pointer.y, response.rect, cell.y);
        if rate == 0.0 {
            forget();
            return;
        }

        let rows = rate * ui.input(|input| input.stable_dt).min(SELECTION_EDGE_FRAME);
        let lines = ui.data_mut(|data| {
            let carried: &mut f32 = data.get_temp_mut_or_default(id);
            let (lines, left) = crept_lines(*carried, rows);
            *carried = left;
            lines
        });

        if lines != 0 {
            output.commands.push(Command::Scroll(lines));
        }
        ui.ctx().request_repaint();
    }

    fn paint_cached_grid(&mut self, ui: &Ui, painter: &egui::Painter, area: Rect, cell: Vec2) {
        let pixels_per_point = ui.ctx().pixels_per_point();
        let font_texture = ui.ctx().fonts(|fonts| fonts.font_image_size());
        let painted = Painted {
            revision: self.revision,
            area,
            cell,
            pixels_per_point,
            font_texture,
            font: self.font.clone(),
            theme: self.theme.clone(),
            program_colors: self.program_colors,
            links: self.links,
        };

        if !self.cache.holds(&painted) {
            let (mesh, atlas) = self.build_picture(ui, painter, area, cell);
            self.cache.keep(
                Painted {
                    font_texture: atlas,
                    ..painted
                },
                mesh,
            );
            if atlas != font_texture {
                ui.ctx().request_repaint();
            }
        }

        if let Some(mesh) = self.cache.mesh() {
            painter.add(Shape::Mesh(mesh));
        }
    }

    /// Cuts the whole grid into one mesh: the background, the cells with their
    /// lines and the underlines of their links, and the size of the atlas its
    /// glyphs were named against.
    ///
    /// The cursor and the link under the pointer are not in it — they are drawn
    /// over it, every frame, because each of them moves while the page stands
    /// still.
    ///
    /// The shapes are made first and cut afterwards. Laying a character out is
    /// what grows the atlas, and a mesh names its glyphs as a share of it, so
    /// the size is read once every character of the page has been laid out and
    /// the whole picture is cut against a size that stands.
    fn build_picture(
        &mut self,
        ui: &Ui,
        painter: &egui::Painter,
        area: Rect,
        cell: Vec2,
    ) -> (Mesh, [usize; 2]) {
        let mut shapes = vec![Shape::rect_filled(area, 0.0, self.background())];
        let font_id = self.font.font_id();
        for (row, cells) in self.content.rows().take(self.content.rows).enumerate() {
            self.paint_row(painter, &mut shapes, cells, area.min, cell, row, &font_id);
        }

        let atlas = painter.ctx().fonts(|fonts| fonts.font_image_size());
        let mut tessellator = Tessellator::new(
            ui.ctx().pixels_per_point(),
            ui.ctx().tessellation_options(|options| *options),
            atlas,
            Vec::new(),
        );
        let mut mesh = self.cache.take_mesh();
        for shape in shapes {
            tessellator.tessellate_shape(shape, &mut mesh);
        }
        (mesh, atlas)
    }

    /// Draws one row.
    ///
    /// Cells that agree on their colors and their style are one run, so a row
    /// of ordinary text is one rectangle of background and nothing else. Each
    /// character is placed in the middle of its own cell: the toolkit lays a
    /// string out by advancing a cursor glyph by glyph and rounding it to the
    /// pixel grid, so a row laid out as one piece drifts off the cells, and a
    /// selection cutting the row would start that drift again from another
    /// place and make the letters jump.
    ///
    /// A cell is painted in its own rectangle and nowhere else. A grid of whole
    /// cells rarely fills the widget exactly, and what is left over beside it
    /// keeps the background of the widget: a line that paints itself is a line
    /// and not a border, so its color stops where its last cell does.
    #[expect(
        clippy::too_many_arguments,
        reason = "where a row goes and what draws it"
    )]
    fn paint_row(
        &self,
        painter: &egui::Painter,
        shapes: &mut Vec<Shape>,
        cells: &[Cell],
        origin: egui::Pos2,
        cell: Vec2,
        row: usize,
        font_id: &egui::FontId,
    ) {
        let top = origin.y + row as f32 * cell.y;
        let mut column = 0;
        while column < cells.len() {
            let current = &cells[column];
            if current.style.wide_spacer {
                column += 1;
                continue;
            }

            if null_part(current.ch).is_some() {
                column = self
                    .paint_null_block(painter, shapes, cells, origin, cell, top, column, font_id);
                continue;
            }

            if let Some(part) = gap_part(current.ch) {
                let left = egui::pos2(origin.x + column as f32 * cell.x, top);
                self.paint_gap(shapes, Rect::from_min_size(left, cell), part);
                column += 1;
                continue;
            }

            let (fg, bg) = self.cell_colors(current);
            let mut run_end = column + 1;
            while let Some(next) = cells.get(run_end) {
                if null_part(next.ch).is_some() || gap_part(next.ch).is_some() {
                    break;
                }
                if !next.style.wide_spacer
                    && (self.cell_colors(next) != (fg, bg) || next.style != current.style)
                {
                    break;
                }
                run_end += 1;
            }

            let rect = Rect::from_min_size(
                egui::pos2(origin.x + column as f32 * cell.x, top),
                Vec2::new((run_end - column) as f32 * cell.x, cell.y),
            );
            if bg != self.background() {
                shapes.push(Shape::rect_filled(rect, 0.0, bg));
            }

            if !current.style.hidden {
                for (index, glyph) in cells[column..run_end].iter().enumerate() {
                    if !drawn(glyph) || self.covered(glyph) {
                        continue;
                    }
                    let at = egui::pos2(
                        origin.x + (column + index) as f32 * cell.x + cell.x / 2.0,
                        top,
                    );
                    let galley = painter.layout_no_wrap(glyph.ch.to_string(), font_id.clone(), fg);
                    if galley.is_empty() {
                        continue;
                    }
                    let placed = Align2::CENTER_TOP.anchor_size(at, galley.size());
                    shapes.push(Shape::galley(placed.min, galley, fg));
                }
                self.paint_lines(shapes, rect, fg, current);
            }

            column = run_end;
        }

        self.paint_row_links(shapes, cells, origin, cell, row);
    }

    /// Whether a picture of the page covers the character of this cell.
    ///
    /// Every cell of a picture that is drawn draws no character of its own, the
    /// cells past the right edge of the page among them: the line a picture
    /// leaves is read where no picture is drawn, and a page that drew both
    /// would be a picture with the words behind it showing through wherever its
    /// pixels are transparent — which is most of a thumbnail whose background
    /// was cut away.
    ///
    /// A cell of a picture nothing draws shows the line, which says what the
    /// picture is: one the store has dropped, one the reader folded, one of a
    /// terminal that keeps its pictures out of sight.
    fn covered(&self, cell: &Cell) -> bool {
        let Some(part) = cell.image else {
            return false;
        };
        self.content
            .picture(part.id)
            .is_some_and(|picture| !picture.folded)
    }

    /// Draws one block of cells standing for a run of NUL bytes, and answers
    /// the column after it.
    ///
    /// The block is the mark and, where the run was longer than one byte, the
    /// sign and the count. It is drawn as one thing and not as the cells it
    /// happens to take: the colours of the cell are exchanged, so the block
    /// stands out of the text around it whatever that text is painted in, and a
    /// frame is drawn round the whole of it, so the digits are read as a count
    /// and not as output.
    ///
    /// The mark is drawn by [`crate::mark`] and the rest is text of the font of
    /// the terminal. Two halves, because the two are asked different questions: a
    /// count is digits, which every font carries and which have to match the line
    /// they stand in, and the mark is the one glyph no font can be promised to
    /// carry at all.
    ///
    /// The run ends at the next mark, so two marks that met — a run cut between
    /// two reads — are two blocks and not one frame round both. A row that begins
    /// with the count of a block the row above started carries it as a block of
    /// its own, frame and all: the grid is what a block stands in, and a frame
    /// round cells of two rows would be a frame round everything between them.
    #[expect(
        clippy::too_many_arguments,
        reason = "where the block goes and what draws it"
    )]
    fn paint_null_block(
        &self,
        painter: &egui::Painter,
        shapes: &mut Vec<Shape>,
        cells: &[Cell],
        origin: egui::Pos2,
        cell: Vec2,
        top: f32,
        column: usize,
        font_id: &egui::FontId,
    ) -> usize {
        let mut run_end = column + 1;
        while cells.get(run_end).is_some_and(|next| {
            matches!(
                null_part(next.ch),
                Some(NullPart::Times | NullPart::Digit(_))
            )
        }) {
            run_end += 1;
        }

        let (fg, bg) = self.cell_colors(&cells[column]);
        let (fg, bg) = (bg, fg);
        let rect = Rect::from_min_size(
            egui::pos2(origin.x + column as f32 * cell.x, top),
            Vec2::new((run_end - column) as f32 * cell.x, cell.y),
        );
        shapes.push(Shape::rect_filled(rect, 0.0, bg));

        for (index, glyph) in cells[column..run_end].iter().enumerate() {
            let Some(part) = null_part(glyph.ch) else {
                continue;
            };
            let left = egui::pos2(origin.x + (column + index) as f32 * cell.x, top);
            let Some(text) = part.text() else {
                crate::mark::paint(shapes, Rect::from_min_size(left, cell), fg);
                continue;
            };
            let at = egui::pos2(left.x + cell.x / 2.0, top);
            let galley = painter.layout_no_wrap(text.to_string(), font_id.clone(), fg);
            if galley.is_empty() {
                continue;
            }
            let placed = Align2::CENTER_TOP.anchor_size(at, galley.size());
            shapes.push(Shape::galley(placed.min, galley, fg));
        }

        shapes.push(Shape::rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, self.theme.palette[NULL_FRAME]),
            egui::StrokeKind::Inside,
        ));
        run_end
    }

    /// One cell of the line of a gap, drawn and not taken from a font, in the
    /// colour the block of a NUL run is framed with: a dash of the rule across
    /// the middle of the cell, or the two bars of the sign of a pause.
    fn paint_gap(&self, shapes: &mut Vec<Shape>, rect: Rect, part: GapPart) {
        let color = self.theme.palette[NULL_FRAME];
        let width = (rect.height() / 12.0).clamp(1.0, 2.0);
        let stroke = Stroke::new(width, color);
        let middle = rect.center().y;
        match part {
            GapPart::Rule => {
                let from = rect.left() + rect.width() * GAP_DASH.0;
                let to = rect.left() + rect.width() * GAP_DASH.1;
                shapes.push(Shape::line_segment(
                    [egui::pos2(from, middle), egui::pos2(to, middle)],
                    stroke,
                ));
            }
            GapPart::Mark => {
                let half = rect.height() * 0.3;
                for share in [0.35, 0.65] {
                    let x = rect.left() + rect.width() * share;
                    shapes.push(Shape::line_segment(
                        [egui::pos2(x, middle - half), egui::pos2(x, middle + half)],
                        Stroke::new(width * 1.5, color),
                    ));
                }
            }
        }
    }

    fn paint_lines(&self, shapes: &mut Vec<Shape>, rect: Rect, color: Color32, cell: &Cell) {
        if cell.style.underline {
            let y = rect.bottom() - 1.0;
            shapes.push(Shape::line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                Stroke::new(1.0, color),
            ));
        }
        if cell.style.strikeout {
            let y = rect.center().y;
            shapes.push(Shape::line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                Stroke::new(1.0, color),
            ));
        }
    }

    fn cell_colors(&self, cell: &Cell) -> (Color32, Color32) {
        let mut fg = self.resolve(cell.fg);
        let mut bg = self.resolve(cell.bg);
        if cell.style.inverse {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.style.dim {
            fg = fg.gamma_multiply(0.6);
        }
        if cell.matched {
            bg = self.theme.search_match;
        }
        if cell.selected {
            bg = self.theme.selection;
        }
        (fg, bg)
    }

    /// Draws the two ends of a selection: where it begins and where it is
    /// growing.
    ///
    /// Each is a corner laid into the cell it names, and the two point away
    /// from each other: the one that began the selection hugs its upper left
    /// edges, the one that is growing hugs its lower right, so the pair reads
    /// as a bracket round what is taken and says which end a key or the pointer
    /// is moving. A mark that named a place between two characters would say
    /// less than the truth, because both ends take the whole of the character
    /// they stand on.
    ///
    /// They are drawn over the picture and never into it, the way the cursor
    /// is: they move with a press and the page under them does not change, so a
    /// picture built again for them would be a picture built for a click.
    fn paint_selection_ends(&self, painter: &egui::Painter, origin: egui::Pos2, cell: Vec2) {
        if !self.selection_ends {
            return;
        }
        let (anchor, edge) = (self.content.selection_anchor, self.content.selection_edge);
        for (place, corner) in [
            (anchor, ends_corner(anchor, edge, true)),
            (edge, ends_corner(anchor, edge, false)),
        ] {
            let Some((column, row)) = place else {
                continue;
            };
            let at = origin + Vec2::new(column as f32 * cell.x, row as f32 * cell.y);
            self.paint_corner(painter, Rect::from_min_size(at, cell), corner);
        }
    }

    /// One corner of a cell, as two arms along the edges that meet in it.
    ///
    /// It is drawn as one line of two segments rather than as two rectangles,
    /// so the arms meet cleanly, and it is inset by half its width so the whole
    /// of it lies inside the cell: an arm that straddled the edge would take a
    /// pixel of the character beside it. The arms are a third of the cell,
    /// which is enough to read as a corner and little enough to leave the
    /// character under it legible.
    fn paint_corner(&self, painter: &egui::Painter, cell: Rect, corner: egui::Align2) {
        let width = (cell.width() * 0.14).clamp(1.0, 3.0);
        let inset = width * 0.5;
        let inner = cell.shrink(inset);
        let at = corner.pos_in_rect(&inner);
        let arm = Vec2::new(inner.width() / 3.0, inner.height() / 3.0);
        let along = Vec2::new(
            match corner.x() {
                egui::Align::Min => arm.x,
                _ => -arm.x,
            },
            match corner.y() {
                egui::Align::Min => arm.y,
                _ => -arm.y,
            },
        );

        painter.add(Shape::line(
            vec![
                egui::pos2(at.x + along.x, at.y),
                at,
                egui::pos2(at.x, at.y + along.y),
            ],
            egui::Stroke::new(width, self.theme.cursor),
        ));
    }

    fn paint_cursor(&self, painter: &egui::Painter, origin: egui::Pos2, cell: Vec2) {
        let Some(cursor) = self.content.cursor.filter(|_| self.cursor) else {
            return;
        };
        if matches!(cursor.shape, CursorShape::Hidden) {
            return;
        }
        let position =
            origin + Vec2::new(cursor.column as f32 * cell.x, cursor.row as f32 * cell.y);
        let color = self.cursor_color();
        let shape = if self.focused {
            cursor.shape
        } else {
            CursorShape::Hollow
        };

        match shape {
            CursorShape::Block => {
                let rect = Rect::from_min_size(position, cell);
                painter.add(Shape::rect_filled(rect, 0.0, color));
                if let Some(under) = self.content.cell(cursor.column, cursor.row) {
                    let galley = painter.layout_no_wrap(
                        under.ch.to_string(),
                        self.font.font_id(),
                        self.background(),
                    );
                    if !galley.is_empty() {
                        painter.add(Shape::galley(rect.left_top(), galley, self.background()));
                    }
                }
            }
            CursorShape::Hollow => {
                painter.add(Shape::rect_stroke(
                    Rect::from_min_size(position, cell),
                    0.0,
                    Stroke::new(1.0, color),
                    egui::StrokeKind::Inside,
                ));
            }
            CursorShape::Beam => {
                painter.add(Shape::rect_filled(
                    Rect::from_min_size(position, Vec2::new(2.0, cell.y)),
                    0.0,
                    color,
                ));
            }
            CursorShape::Underline => {
                painter.add(Shape::rect_filled(
                    Rect::from_min_size(
                        position + Vec2::new(0.0, cell.y - 2.0),
                        Vec2::new(cell.x, 2.0),
                    ),
                    0.0,
                    color,
                ));
            }
            CursorShape::Hidden => {}
        }
    }
}

/// A selection started on a cell.
fn select_start(kind: SelectionKind, (column, row): (usize, usize)) -> Command {
    Command::SelectStart { kind, column, row }
}

/// A selection grown to a cell.
fn select_extend((column, row): (usize, usize)) -> Command {
    Command::SelectExtend { column, row }
}

/// The link of a cell together with the text of its run.
fn link_at(content: &RenderableContent, column: usize, row: usize) -> Option<LinkTarget> {
    let uri = content.link_at(column, row)?.to_string();
    let id = content.cell(column, row)?.link?;
    let columns = content.columns.max(1);
    let index = row * columns + column;

    let mut start = index;
    while start > 0 && content.cells[start - 1].link == Some(id) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < content.cells.len() && content.cells[end + 1].link == Some(id) {
        end += 1;
    }

    let text: String = content.cells[start..=end]
        .iter()
        .filter(|cell| !cell.style.wide_spacer)
        .map(|cell| cell.ch)
        .collect();
    Some(LinkTarget {
        uri,
        text: text.trim().to_string(),
    })
}

/// One run of presses of the primary button, kept between frames.
fn count_clicks(ui: &Ui, id: egui::Id, position: Option<egui::Pos2>) -> u8 {
    let last: Option<ClickRun> = ui.data(|data| data.get_temp(id));
    let Some(position) = position else {
        return last.map_or(1, |run| run.count);
    };
    let (delay, distance) = ui.ctx().options(|options| {
        (
            options.input_options.max_double_click_delay,
            options.input_options.max_click_dist,
        )
    });
    let time = ui.input(|input| input.time);
    let count = last
        .filter(|run| {
            time - run.time < delay && run.position.distance(position) < distance && run.count < 4
        })
        .map_or(1, |run| run.count + 1);
    ui.data_mut(|data| {
        data.insert_temp(
            id,
            ClickRun {
                time,
                position,
                count,
            },
        )
    });
    count
}

#[derive(Debug, Clone, Copy)]
struct ClickRun {
    /// When the last press of the run arrived.
    time: f64,
    /// Where it arrived.
    position: egui::Pos2,
    /// How many presses the run holds, one to four.
    count: u8,
}

/// Whole lines a drag comes to, and the part of a line it leaves behind.
///
/// The part is carried to the next frame instead of being rounded away: a
/// pointer moved slowly moves by a fraction of a line a frame, and a fraction
/// rounded to nothing every time is a page that never moves. Positive is
/// towards what stood above, which is where a page pulled down goes.
pub(crate) fn dragged_lines(carried: f32, moved: f32, cell_height: f32) -> (i32, f32) {
    if cell_height <= 0.0 {
        return (0, carried);
    }

    let wanted = carried + moved / cell_height;
    let lines = wanted.trunc();

    (lines as i32, wanted - lines)
}

/// Whole lines a creep comes to, and the part of a line it leaves behind.
///
/// The part is carried the way `dragged_lines` carries it, and for the same
/// reason: the slowest creep is a fraction of a row a frame, and a fraction
/// rounded away every time is a page that never moves.
fn crept_lines(carried: f32, rows: f32) -> (i32, f32) {
    let wanted = carried + rows;
    let lines = wanted.trunc();

    (lines as i32, wanted - lines)
}

/// Rows a second the page creeps while a selection is dragged to an edge, and
/// nought while the pointer is between the two bands.
///
/// The sign is the one `Terminal::scroll` reads, so the top of the view answers
/// positive: what a selection grown upwards asks for is the lines that stood
/// above. The band is a share of the view as well as a count of cells, because
/// two bands of a view three rows tall would leave no middle and a selection
/// could not be dragged inside it at all.
fn edge_rate(y: f32, rect: Rect, row_height: f32) -> f32 {
    let band = (row_height * SELECTION_EDGE_CELLS).min(rect.height() / 3.0);
    if band <= 0.0 {
        return 0.0;
    }

    let above = rect.min.y + band - y;
    let below = y - (rect.max.y - band);
    let depth = above.max(below);
    if depth <= 0.0 {
        return 0.0;
    }

    let share = (depth / band).min(1.0);
    let rate = SELECTION_EDGE_SLOWEST + (SELECTION_EDGE_FASTEST - SELECTION_EDGE_SLOWEST) * share;
    match above >= below {
        true => rate,
        false => -rate,
    }
}

/// Whether the keys held say to move the end of the selection to the press
/// rather than to begin one there.
///
/// `Shift` and nothing else. `Ctrl` with it asks for a rectangle and takes the
/// pointer from a program that is reading it, which is a press about something
/// else, and a press cannot be both.
fn extends_selection(held: &egui::Modifiers, alt: bool) -> bool {
    held.shift && !held.ctrl && !held.command && !alt
}

/// Whether the keys held now are the ones a press on a link is opened with.
///
/// The hand is what says a press would open something, so it is shown while
/// that is true and not whenever a link is under the pointer: a pointer that
/// says it opens links and a press that puts a selection away instead are two
/// answers to one question. The link is underlined and its address read in the
/// corner either way, which is what says there is one.
fn opens_link_now(ui: &Ui) -> bool {
    let held = ui.input(|input| input.modifiers);
    opens_link(&held, alt_held(ui, &held))
}

/// Whether the keys held make a press on a link an opening of it.
///
/// `Ctrl` is asked for because what a link is drawn over is text: it is
/// double-clicked for its word, dragged over for its run, and pressed on to put
/// a selection away — all of them a press somebody meant for the terminal, and
/// none of them undone once the desktop has opened something. `Shift` is what a
/// selection is grown with and `Alt` asks for a rectangle, so neither of them
/// opens anything either. The right button is not asked anything: it opens the
/// menu of the link, which is a question and not an act.
fn opens_link(held: &egui::Modifiers, alt: bool) -> bool {
    (held.ctrl || held.command) && !held.shift && !alt
}

/// Whether the keys held ask for a rectangle rather than a run of text.
///
/// `Ctrl` alone asks for one. `Ctrl+Shift` does not, because a caller may have
/// given that pair a meaning of its own — taking the mouse back from a program
/// that asked for it is the one this application gives it — so a selection made
/// while it is held is the ordinary kind. Adding `Alt` to it asks for a
/// rectangle again: three keys are nothing a pair is pressed by accident.
fn block_selection(held: &egui::Modifiers, alt: bool) -> bool {
    let ctrl = held.ctrl || held.command;
    ctrl && (!held.shift || alt)
}

/// Whether `Alt` is down, asked of both the state and the key.
///
/// The state of the modifiers is what a platform says the keys held *mean*, and
/// the right `Alt` does not always mean `Alt`: on a layout with a third level —
/// which is every layout that types another alphabet — it is `AltGr`, a
/// modifier of its own that the state does not report as this one. The key
/// itself is reported either way, because it is a key, so both are asked and
/// either answers.
/// The key the wheel stands for while `Alt` is held, by the direction it was
/// turned: up is `Up` and down is `Down`.
fn wheel_key(lines: i32) -> Key {
    if lines > 0 { Key::Up } else { Key::Down }
}

fn alt_held(ui: &Ui, held: &egui::Modifiers) -> bool {
    held.alt
        || ui.input(|input| {
            input.key_down(egui::Key::AltLeft) || input.key_down(egui::Key::AltRight)
        })
}

/// Whether the keys held take the pointer from a program that asked for it, to
/// select a rectangle whatever that program wanted with it.
///
/// A program holding the mouse holds every button of it, and what is on the
/// screen under one — a table, a column of numbers, a log with a prefix nobody
/// wants — is still text somebody may need. `Ctrl+Shift+Alt` is the way to it
/// that does not depend on the caller having handed the mouse back first: the
/// press is not reported, it selects.
fn forced_block(held: &egui::Modifiers, alt: bool) -> bool {
    (held.ctrl || held.command) && held.shift && alt
}

/// What a drag selects, by the press it started from.
///
/// Repeated presses select a word, a line, then a paragraph.
///
/// A single press can begin a rectangular drag when the modifier is held.
fn drag_kind(clicks: u8, block: bool) -> SelectionKind {
    match clicks {
        2 => SelectionKind::Semantic,
        3 => SelectionKind::Lines,
        4 => SelectionKind::Paragraph,
        _ if block => SelectionKind::Block,
        _ => SelectionKind::Simple,
    }
}

/// The cell a point of the screen stands on.
///
/// The cell and nothing finer. Which half of it the pointer is over used to
/// decide whether the character was in the selection or out of it, and a
/// character half in is a character nobody aimed at: what is pointed at is taken
/// whole, at both ends of a selection.
fn grid_position(
    pointer: egui::Pos2,
    origin: egui::Pos2,
    cell: Vec2,
    size: (usize, usize),
) -> (usize, usize) {
    let local = pointer - origin;
    let column = ((local.x / cell.x).max(0.0) as usize).min(size.0.saturating_sub(1));
    let row = ((local.y / cell.y).max(0.0) as usize).min(size.1.saturating_sub(1));
    (column, row)
}

/// Which corner of its cell an end of a selection takes.
///
/// The two corners point away from each other, so the pair brackets what is
/// taken from the outside: the end that is up and to the left takes the upper
/// left corner of its cell and the other takes the lower right. Which of the
/// two ends that is follows the selection and not the order they were made in,
/// because a selection dragged leftwards or upwards is the same block as one
/// dragged the other way and a corner that pointed inwards would read as
/// another block.
///
/// A selection with one end off the page has no pair to be measured against, so
/// the corner is the one it would take if the other end lay the usual way.
fn ends_corner(
    anchor: Option<(usize, usize)>,
    edge: Option<(usize, usize)>,
    of_anchor: bool,
) -> egui::Align2 {
    let (first, second) = match (anchor, edge) {
        (Some(anchor), Some(edge)) => (anchor, edge),
        _ => return outer_corner(of_anchor, true, true),
    };
    let leftwards = first.0 <= second.0;
    let upwards = first.1 <= second.1;
    outer_corner(of_anchor, leftwards, upwards)
}

/// The corner one of the two ends takes, told which end it is and where the
/// anchor lies against the other.
fn outer_corner(of_anchor: bool, anchor_leftwards: bool, anchor_upwards: bool) -> egui::Align2 {
    let left = anchor_leftwards == of_anchor;
    let top = anchor_upwards == of_anchor;
    egui::Align2([
        match left {
            true => egui::Align::Min,
            false => egui::Align::Max,
        },
        match top {
            true => egui::Align::Min,
            false => egui::Align::Max,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use zyt_term::{Answer, Terminal};

    /// Shows the widget over the page of `terminal` the way its owner does:
    /// the page is taken, the widget drawn, and what it asked applied in order.
    ///
    /// The text a copy answers is handed back beside the output.
    #[allow(clippy::too_many_arguments)]
    fn own_copied(
        ui: &mut Ui,
        terminal: &mut Terminal,
        snapshot: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        theme: &TerminalTheme,
        font: &TerminalFont,
        build: impl FnOnce(TerminalView<'_>) -> TerminalView<'_>,
    ) -> (egui::Response, TerminalOutput, Option<String>) {
        snapshot.take(terminal);
        let view = build(TerminalView::new(snapshot, cache, theme, font));
        let resizes = view.auto_resize;
        let (response, mut output) = view.show(ui);
        let mut copied = None;
        for command in output.commands.clone() {
            if let Some(Answer::Copied(text)) = terminal.apply(command) {
                copied = text;
            }
        }
        if let Some((columns, rows)) = output.resized.filter(|_| resizes) {
            let _ = terminal.resize(columns, rows);
        }
        output.bytes.extend(terminal.take_output());
        snapshot.take(terminal);
        (response, output, copied)
    }

    /// [`own_copied`], without the text of a copy.
    fn own(
        ui: &mut Ui,
        terminal: &mut Terminal,
        snapshot: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        theme: &TerminalTheme,
        font: &TerminalFont,
        build: impl FnOnce(TerminalView<'_>) -> TerminalView<'_>,
    ) -> (egui::Response, TerminalOutput) {
        let (response, output, _) = own_copied(ui, terminal, snapshot, cache, theme, font, build);
        (response, output)
    }

    fn held(keys: &[&str]) -> egui::Modifiers {
        egui::Modifiers {
            ctrl: keys.contains(&"ctrl"),
            shift: keys.contains(&"shift"),
            alt: keys.contains(&"alt"),
            command: keys.contains(&"ctrl"),
            mac_cmd: false,
        }
    }

    /// `Ctrl` asks for a rectangle and `Ctrl+Shift` does not, because a caller
    /// may have given that pair a meaning of its own; `Ctrl+Shift+Alt` asks for
    /// one again, and asks for it over a program that is holding the mouse.
    #[test]
    fn the_keys_that_ask_for_a_rectangle() {
        let alt = |keys: &[&str]| keys.contains(&"alt");

        for keys in [
            &["ctrl"][..],
            &["ctrl", "alt"][..],
            &["ctrl", "shift", "alt"][..],
        ] {
            assert!(block_selection(&held(keys), alt(keys)), "{keys:?}");
        }
        for keys in [&["ctrl", "shift"][..], &[][..], &["shift", "alt"][..]] {
            assert!(!block_selection(&held(keys), alt(keys)), "{keys:?}");
        }

        assert!(!extends_selection(&held(&["ctrl", "shift", "alt"]), true));
        assert!(!extends_selection(&held(&["ctrl", "shift"]), false));
        assert!(!extends_selection(&held(&["shift"]), true));
        assert!(extends_selection(&held(&["shift"]), false));
        assert!(!extends_selection(&held(&[]), false));

        assert!(forced_block(&held(&["ctrl", "shift", "alt"]), true));
        assert!(!forced_block(&held(&["ctrl", "alt"]), true));
        assert!(!forced_block(&held(&["ctrl", "shift"]), false));
        assert!(!forced_block(&held(&["ctrl"]), false));

        // The right `Alt` of a layout with a third level means `AltGr`, which
        // the state of the modifiers does not report as `Alt`; the key is
        // reported all the same, and it is the same three keys held.
        assert!(block_selection(&held(&["ctrl", "shift"]), true));
        assert!(forced_block(&held(&["ctrl", "shift"]), true));
    }

    /// A point of the screen names the cell it is in and nothing finer, wherever
    /// in that cell it falls, and a point outside the grid names the cell at the
    /// edge it went past.
    #[test]
    fn a_point_names_the_cell_it_stands_in() {
        let origin = egui::pos2(10.0, 20.0);
        let cell = Vec2::new(8.0, 16.0);
        let at = |x: f32, y: f32| grid_position(egui::pos2(x, y), origin, cell, (80, 24));

        assert_eq!(
            at(10.0, 20.0),
            (0, 0),
            "the first cell begins at the origin"
        );
        assert_eq!(at(17.9, 35.9), (0, 0), "and ends a hair short of the next");
        assert_eq!(
            at(21.0, 20.0),
            (1, 0),
            "the far half of a cell is that cell too"
        );
        assert_eq!(at(18.0, 36.0), (1, 1));
        assert_eq!(at(0.0, 0.0), (0, 0), "before the grid is its first cell");
        assert_eq!(at(9_000.0, 9_000.0), (79, 23), "and past it, its last");
    }

    /// A drag is spent in whole lines and what is left of one is carried to the
    /// next frame: a pointer moved slowly moves by a fraction of a line a
    /// frame, and a fraction rounded away every time is a page that never
    /// moves.
    #[test]
    fn a_drag_is_spent_in_whole_lines_and_carries_the_rest() {
        let cell = 20.0;

        let (lines, carried) = dragged_lines(0.0, 5.0, cell);
        assert_eq!(lines, 0, "a quarter of a line is not a line yet");

        let (lines, carried) = dragged_lines(carried, 5.0, cell);
        assert_eq!(lines, 0);
        let (lines, carried) = dragged_lines(carried, 5.0, cell);
        assert_eq!(lines, 0);
        let (lines, carried) = dragged_lines(carried, 5.0, cell);
        assert_eq!(lines, 1, "and four of them are");
        assert!(carried.abs() < 0.001, "with nothing left over");

        let (lines, _) = dragged_lines(0.0, -50.0, cell);
        assert_eq!(lines, -2, "the other way is the other way");

        let (lines, _) = dragged_lines(0.0, 5.0, 0.0);
        assert_eq!(lines, 0, "a cell of no height is a page of no lines");
    }

    /// `Alt` and the wheel are the arrow keys, and the bytes are the ones the
    /// key itself sends, so a program reading a cursor key reads this as one.
    #[test]
    fn alt_and_the_wheel_are_the_arrow_keys() {
        assert_eq!(wheel_key(1), Key::Up, "turning it up is Up");
        assert_eq!(wheel_key(-1), Key::Down, "turning it down is Down");

        let modes = zyt_term::TerminalModes::default();
        assert_eq!(
            encode_key(
                &wheel_key(1),
                zyt_term::Modifiers::default(),
                modes,
                zyt_term::ShiftEnter::default()
            ),
            encode_key(
                &Key::Up,
                zyt_term::Modifiers::default(),
                modes,
                zyt_term::ShiftEnter::default()
            ),
        );
    }

    /// A rectangle is asked for by a single press. Two presses are words and
    /// three are lines whatever is held, because a rectangle of words is not a
    /// thing to select.
    #[test]
    fn a_rectangle_is_asked_for_by_one_press_only() {
        assert_eq!(drag_kind(1, true), SelectionKind::Block);
        assert_eq!(drag_kind(1, false), SelectionKind::Simple);
        assert_eq!(drag_kind(2, true), SelectionKind::Semantic);
        assert_eq!(drag_kind(3, true), SelectionKind::Lines);
    }

    /// The bar of the anchor is painted only while the caller asks for it, and
    /// what it marks stands whether it is painted or not.
    #[test]
    fn the_cursors_of_a_selection_are_painted_only_when_they_are_asked_for() {
        let mut painted = Vec::new();
        for asked in [true, false] {
            let context = egui::Context::default();
            let mut terminal = Terminal::new(zyt_term::TerminalConfig {
                columns: 40,
                rows: 8,
                ..zyt_term::TerminalConfig::default()
            })
            .expect("a terminal");
            let mut content = Snapshot::new();
            let mut cache = crate::cache::TerminalCache::new();
            terminal
                .set_selection_anchor(5, 2)
                .expect("the anchor stands on the page");

            // The first frame builds the atlas the second one is drawn from,
            // so it is the second that says what the picture is.
            let _ = painted_frame_with(&context, &mut terminal, &mut content, &mut cache, asked);
            painted.push(painted_frame_with(
                &context,
                &mut terminal,
                &mut content,
                &mut cache,
                asked,
            ));
            assert_eq!(
                content.page().selection_anchor,
                Some((5, 2)),
                "the place a selection would begin at is kept either way"
            );
        }

        let [shown, hidden] = painted.as_slice() else {
            unreachable!("one picture per answer")
        };
        assert!(
            shown.len() > hidden.len(),
            "a corner is a shape of its own, so the picture with it is the larger"
        );
        let corner: Vec<_> = shown.iter().filter(|part| !hidden.contains(part)).collect();
        assert!(!corner.is_empty(), "and it is what stands between the two");
    }

    #[test]
    fn the_two_ends_of_a_selection_point_away_from_each_other() {
        // Dragged rightwards and downwards: the anchor holds the upper left
        // corner of its cell, the end that is growing the lower right.
        let anchor = Some((2, 1));
        let edge = Some((7, 4));
        assert_eq!(ends_corner(anchor, edge, true), egui::Align2::LEFT_TOP);
        assert_eq!(ends_corner(anchor, edge, false), egui::Align2::RIGHT_BOTTOM);

        // Dragged the other way, the same block: the corners follow the block
        // and not the order the two ends were made in.
        assert_eq!(ends_corner(edge, anchor, true), egui::Align2::RIGHT_BOTTOM);
        assert_eq!(ends_corner(edge, anchor, false), egui::Align2::LEFT_TOP);
    }

    #[test]
    fn one_row_and_one_column_are_bracketed_the_same_way() {
        let left = Some((2, 3));
        let right = Some((9, 3));
        assert_eq!(ends_corner(left, right, true), egui::Align2::LEFT_TOP);
        assert_eq!(ends_corner(left, right, false), egui::Align2::RIGHT_BOTTOM);

        let above = Some((4, 1));
        let below = Some((4, 6));
        assert_eq!(ends_corner(above, below, true), egui::Align2::LEFT_TOP);
        assert_eq!(ends_corner(above, below, false), egui::Align2::RIGHT_BOTTOM);
    }

    #[test]
    fn an_end_alone_on_the_page_takes_the_corner_it_usually_would() {
        assert_eq!(
            ends_corner(Some((1, 1)), None, true),
            egui::Align2::LEFT_TOP
        );
        assert_eq!(
            ends_corner(None, Some((1, 1)), false),
            egui::Align2::RIGHT_BOTTOM
        );
    }

    /// A color a program painted over is what the cell is drawn in, and a caller
    /// that refuses it the palette gets the color of the theme back.
    ///
    /// The switch is the whole of the answer: the same bytes, the same cell,
    /// two pictures.
    #[test]
    fn a_painted_color_is_drawn_and_can_be_refused() {
        let painted = Color32::from_rgb(0xff, 0x00, 0x7f);
        let mut pictures = Vec::new();

        for allowed in [true, false] {
            let context = egui::Context::default();
            let mut terminal = Terminal::new(zyt_term::TerminalConfig {
                columns: 40,
                rows: 8,
                ..zyt_term::TerminalConfig::default()
            })
            .expect("a terminal");
            let mut content = Snapshot::new();
            let mut cache = crate::cache::TerminalCache::new();
            terminal.feed(b"\x1b]4;1;rgb:ff/00/7f\x07\x1b[31mred");

            // The first frame builds the atlas the second one is drawn from,
            // so it is the second that says what the picture is.
            let _ = painted_colors(&context, &mut terminal, &mut content, &mut cache, allowed);
            pictures.push(painted_colors(
                &context,
                &mut terminal,
                &mut content,
                &mut cache,
                allowed,
            ));
        }

        let [with, without] = pictures.as_slice() else {
            unreachable!("one picture per answer")
        };
        assert!(with.contains(&painted), "the color the program asked for");
        assert!(
            !without.contains(&painted),
            "and nothing of it where it is refused"
        );
    }

    /// A cursor color a program asked for is what the cursor is drawn in, and a
    /// caller that refuses the palette gets the cursor color of the theme.
    #[test]
    fn a_cursor_color_is_drawn_and_can_be_refused() {
        let asked = Color32::from_rgb(0x00, 0xff, 0x00);
        let theme = TerminalTheme::dark();
        let mut pictures = Vec::new();

        for allowed in [true, false] {
            let context = egui::Context::default();
            let mut terminal = Terminal::new(zyt_term::TerminalConfig {
                columns: 40,
                rows: 8,
                ..zyt_term::TerminalConfig::default()
            })
            .expect("a terminal");
            let mut content = Snapshot::new();
            let mut cache = crate::cache::TerminalCache::new();
            terminal.feed(b"\x1b]12;rgb:00/ff/00\x07");

            // The first frame builds the atlas the second one is drawn from,
            // so it is the second that says what the picture is.
            let _ = painted_colors(&context, &mut terminal, &mut content, &mut cache, allowed);
            pictures.push(painted_colors(
                &context,
                &mut terminal,
                &mut content,
                &mut cache,
                allowed,
            ));
        }

        let [with, without] = pictures.as_slice() else {
            unreachable!("one picture per answer")
        };
        assert!(with.contains(&asked), "the color the program asked for");
        assert!(!without.contains(&asked));
        assert!(
            without.contains(&theme.cursor),
            "and the cursor of the theme where it is refused"
        );
    }

    /// A run of NUL bytes is drawn as a block: the frame is painted in the red
    /// of the palette of the application, and a program that repaints its own
    /// red cannot paint the mark away.
    #[test]
    fn a_run_of_nul_bytes_is_drawn_with_a_frame_of_its_own() {
        let theme = TerminalTheme::dark();
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        // The first frame builds the atlas the second one is drawn from, so it
        // is the second that says what the picture is.
        let _ = painted_colors(&context, &mut terminal, &mut content, &mut cache, true);
        let quiet = painted_colors(&context, &mut terminal, &mut content, &mut cache, true);
        assert!(
            !quiet.contains(&theme.palette[NULL_FRAME]),
            "a page with no run in it carries no frame"
        );

        terminal.feed(b"\x1b]4;9;rgb:00/ff/00\x07a\0\0\0b");
        let _ = painted_colors(&context, &mut terminal, &mut content, &mut cache, true);
        let with = painted_colors(&context, &mut terminal, &mut content, &mut cache, true);

        assert!(
            with.contains(&theme.palette[NULL_FRAME]),
            "the frame of the block"
        );
    }

    /// The colors one frame of the widget paints, with the palette of a program
    /// allowed or refused.
    fn painted_colors(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        program_colors: bool,
    ) -> Vec<Color32> {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };

        let mut output = context.run_ui(input, |ui| {
            own(ui, terminal, content, cache, &theme, &font, |view| {
                view.auto_resize(false).program_colors(program_colors)
            });
        });
        output.textures_delta.clear();

        context
            .tessellate(output.shapes, output.pixels_per_point)
            .into_iter()
            .flat_map(|primitive| match primitive.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.vertices,
                egui::epaint::Primitive::Callback(_) => Vec::new(),
            })
            .map(|vertex| vertex.color)
            .collect()
    }

    /// Everything one frame of the widget paints, as triangles.
    fn painted_frame(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
    ) -> Vec<(egui::Pos2, egui::Pos2, Color32)> {
        painted_frame_with(context, terminal, content, cache, true)
    }

    /// Which textures one frame of the widget drew from, and how much of the
    /// area each covered.
    fn drawn_textures(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
    ) -> Vec<(egui::TextureId, Rect)> {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };

        let mut output = context.run_ui(input, |ui| {
            own(ui, terminal, content, cache, &theme, &font, |view| {
                view.auto_resize(false)
            });
        });
        output.textures_delta.clear();

        context
            .tessellate(output.shapes, output.pixels_per_point)
            .into_iter()
            .filter_map(|primitive| match primitive.primitive {
                egui::epaint::Primitive::Mesh(mesh) => Some((mesh.texture_id, mesh.calc_bounds())),
                egui::epaint::Primitive::Callback(_) => None,
            })
            .collect()
    }

    /// One frame of a view that does not resize its grid, in an area of
    /// `size` points.
    fn frame_without_resize(
        context: &egui::Context,
        terminal: &mut Terminal,
        cache: &mut crate::cache::TerminalCache,
        size: egui::Vec2,
    ) -> TerminalOutput {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let mut content = Snapshot::new();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut output = None;
        let mut frame = context.run_ui(input, |ui| {
            let (_, shown) = own(ui, terminal, &mut content, cache, &theme, &font, |view| {
                view.auto_resize(false)
            });
            output = Some(shown);
        });
        frame.textures_delta.clear();
        output.expect("the view was shown")
    }

    fn small_terminal(columns: usize, rows: usize) -> Terminal {
        Terminal::new(zyt_term::TerminalConfig {
            columns,
            rows,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal")
    }

    /// Without resizing, the grid keeps its size and the size of the area is
    /// reported once, and again only when it changes.
    #[test]
    fn a_grid_that_is_not_resized_reports_the_area_once() {
        let context = egui::Context::default();
        let mut terminal = small_terminal(40, 10);
        let mut cache = crate::cache::TerminalCache::new();
        let area = egui::vec2(800.0, 400.0);

        let first = frame_without_resize(&context, &mut terminal, &mut cache, area);
        let wanted = TerminalFont::default().grid_size(&context, area);
        assert_eq!(first.resized, Some(wanted));
        assert_eq!(
            terminal.size(),
            (40, 10),
            "the grid keeps the size it was given"
        );

        let second = frame_without_resize(&context, &mut terminal, &mut cache, area);
        assert_eq!(
            second.resized, None,
            "an area that stands is not reported again"
        );

        let wider = egui::vec2(1000.0, 400.0);
        let third = frame_without_resize(&context, &mut terminal, &mut cache, wider);
        assert_eq!(
            third.resized,
            Some(TerminalFont::default().grid_size(&context, wider))
        );
        assert_eq!(terminal.size(), (40, 10));
    }

    /// A grid smaller than the area stands in its corner, and one larger is
    /// cut on the sides it passes.
    #[test]
    fn the_rect_of_the_grid_and_the_sides_cut() {
        let context = egui::Context::default();
        let area = egui::vec2(800.0, 400.0);

        let mut small = small_terminal(40, 10);
        let mut cache = crate::cache::TerminalCache::new();
        let output = frame_without_resize(&context, &mut small, &mut cache, area);
        let cell = TerminalFont::default().cell_size(&context);
        assert_eq!(output.grid.min, egui::Pos2::ZERO);
        assert!(
            (output.grid.width() - 40.0 * cell.x).abs() < 0.5,
            "{:?}",
            output.grid
        );
        assert!(
            (output.grid.height() - 10.0 * cell.y).abs() < 0.5,
            "{:?}",
            output.grid
        );
        assert!(!output.cut_right && !output.cut_bottom);

        let mut wide = small_terminal(400, 10);
        let mut cache = crate::cache::TerminalCache::new();
        let output = frame_without_resize(&context, &mut wide, &mut cache, area);
        assert!(output.cut_right && !output.cut_bottom);
        assert!(
            (output.grid.width() - 800.0).abs() < 0.5,
            "{:?}",
            output.grid
        );

        let mut tall = small_terminal(40, 200);
        let mut cache = crate::cache::TerminalCache::new();
        let output = frame_without_resize(&context, &mut tall, &mut cache, area);
        assert!(!output.cut_right && output.cut_bottom);
    }

    /// A picture is drawn, from a texture of its own and over the cells it was
    /// placed in.
    #[test]
    fn a_picture_is_drawn_over_the_cells_it_was_placed_in() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 10,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.set_sixel_placeholder(Some(std::sync::Arc::new(|_: &zyt_term::SixelReport| {
            "<picture>".to_string()
        })));
        terminal.set_cell_size(8, 17);

        // A frame of text alone, to learn which textures are the font's.
        terminal.feed(b"text of the terminal");
        let before = drawn_textures(&context, &mut terminal, &mut content, &mut cache);
        let fonts: Vec<egui::TextureId> = before.iter().map(|(id, _)| *id).collect();
        assert!(!fonts.is_empty(), "the text was drawn from something");

        terminal.feed(b"\r\n\x1bPq\"1;1;64;36#0;2;100;0;0#0~~~~$-\x1b\\");
        let drawn = drawn_textures(&context, &mut terminal, &mut content, &mut cache);

        let (_, area) = drawn
            .iter()
            .find(|(id, _)| !fonts.contains(id))
            .expect("the picture is drawn from a texture of its own");

        // It stands on the second row, where the line that placed it was, and
        // covers the cells it was given.
        assert!(area.min.y > 1.0, "below the line of text: {area:?}");
        assert!(area.width() > 8.0, "as wide as its cells: {area:?}");
        assert!(area.height() > 8.0, "as tall as its rows: {area:?}");
    }

    /// A window made narrower draws as much of a picture as the page holds and
    /// cuts the rest off, never a strip of one under it.
    #[test]
    fn a_narrower_window_draws_what_the_page_holds_of_a_picture() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 10,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.set_sixel_placeholder(Some(std::sync::Arc::new(|_: &zyt_term::SixelReport| {
            "<picture>".to_string()
        })));
        terminal.set_cell_size(8, 17);

        terminal.feed(b"text of the terminal");
        let fonts: Vec<egui::TextureId> =
            drawn_textures(&context, &mut terminal, &mut content, &mut cache)
                .iter()
                .map(|(id, _)| *id)
                .collect();

        terminal.feed(b"\r\n\x1bPq\"1;1;256;17#0;2;100;0;0#0~~~~$-\x1b\\");
        let drawn = drawn_textures(&context, &mut terminal, &mut content, &mut cache);
        let (_, wide) = drawn
            .iter()
            .find(|(id, _)| !fonts.contains(id))
            .expect("the picture is drawn");

        terminal.resize(20, 10).expect("the window narrows");
        terminal.scroll(i32::from(u8::MAX));
        let narrow = drawn_textures(&context, &mut terminal, &mut content, &mut cache);
        let quads: Vec<&Rect> = narrow
            .iter()
            .filter(|(id, _)| !fonts.contains(id))
            .map(|(_, area)| area)
            .collect();
        assert_eq!(
            quads.len(),
            1,
            "one quad: what the page holds of the row, and nothing of the rest"
        );
        assert!(
            quads[0].width() < wide.width(),
            "cut off at the width of the page: {:?} of {wide:?}",
            quads[0]
        );
    }

    /// A picture a reader folded is not drawn: the line of it shows until it is
    /// unfolded.
    #[test]
    fn a_folded_picture_is_not_drawn() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 10,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.set_sixel_placeholder(Some(std::sync::Arc::new(|_: &zyt_term::SixelReport| {
            "<picture>".to_string()
        })));
        terminal.set_cell_size(8, 17);

        terminal.feed(b"text of the terminal");
        let fonts: Vec<egui::TextureId> =
            drawn_textures(&context, &mut terminal, &mut content, &mut cache)
                .iter()
                .map(|(id, _)| *id)
                .collect();

        terminal.feed(b"\r\n\x1bPq\"1;1;64;17#0;2;100;0;0#0~~~~$-\x1b\\");
        assert!(
            drawn_textures(&context, &mut terminal, &mut content, &mut cache)
                .iter()
                .any(|(texture, _)| !fonts.contains(texture)),
            "it is drawn while it is unfolded"
        );
        let id = content
            .page()
            .cell(0, 1)
            .and_then(|cell| cell.image.map(|part| part.id))
            .expect("the cells of the picture name it");

        terminal.fold_picture(id, true);
        assert!(
            drawn_textures(&context, &mut terminal, &mut content, &mut cache)
                .iter()
                .all(|(texture, _)| fonts.contains(texture)),
            "and nothing of it is drawn while it is folded"
        );

        terminal.fold_picture(id, false);
        assert!(
            drawn_textures(&context, &mut terminal, &mut content, &mut cache)
                .iter()
                .any(|(texture, _)| !fonts.contains(texture)),
            "unfolded, it is the picture again"
        );
    }

    /// The same frame, with the bar of the anchor asked for or left out.
    fn painted_frame_with(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        selection_ends: bool,
    ) -> Vec<(egui::Pos2, egui::Pos2, Color32)> {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };

        let mut output = context.run_ui(input, |ui| {
            own(ui, terminal, content, cache, &theme, &font, |view| {
                view.auto_resize(false).selection_ends(selection_ends)
            });
        });
        output.textures_delta.clear();

        context
            .tessellate(output.shapes, output.pixels_per_point)
            .into_iter()
            .flat_map(|primitive| match primitive.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.vertices,
                egui::epaint::Primitive::Callback(_) => Vec::new(),
            })
            .map(|vertex| (vertex.pos, vertex.uv, vertex.color))
            .collect()
    }

    /// One frame of the widget with the events of that frame.
    fn frame_with(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        events: Vec<egui::Event>,
    ) -> TerminalOutput {
        frame_held(
            context,
            terminal,
            content,
            cache,
            events,
            egui::Modifiers::NONE,
        )
    }

    /// The same frame, with keys held while it is drawn.
    ///
    /// What a widget asks for is the state of the modifiers, which the toolkit
    /// keeps from one frame to the next and reads from the events of a frame;
    /// so the keys are the first event of this one, and a frame of no keys says
    /// so rather than inheriting whatever the last one held.
    fn frame_held(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> TerminalOutput {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let mut held = vec![egui::Event::ModifiersChanged(modifiers)];
        held.extend(events);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            events: held,
            ..Default::default()
        };

        let mut reported = TerminalOutput::default();
        let mut output = context.run_ui(input, |ui| {
            let (_, out) = own(ui, terminal, content, cache, &theme, &font, |view| {
                view.auto_resize(false)
            });
            reported = out;
        });
        output.textures_delta.clear();
        reported
    }

    fn frame_at(
        context: &egui::Context,
        terminal: &mut Terminal,
        content: &mut Snapshot,
        cache: &mut crate::cache::TerminalCache,
        events: Vec<egui::Event>,
        time: f64,
    ) -> TerminalOutput {
        let theme = TerminalTheme::dark();
        let font = TerminalFont::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            events,
            time: Some(time),
            ..Default::default()
        };

        let mut reported = TerminalOutput::default();
        let mut output = context.run_ui(input, |ui| {
            let (_, out) = own(ui, terminal, content, cache, &theme, &font, |view| {
                view.auto_resize(false)
            });
            reported = out;
        });
        output.textures_delta.clear();
        reported
    }

    fn selected_lines(terminal: &Terminal) -> usize {
        terminal
            .selected_text()
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.is_empty())
            .count()
    }

    fn finger(phase: egui::TouchPhase, at: egui::Pos2) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(1),
            phase,
            pos: at,
            force: None,
        }
    }

    #[test]
    fn four_presses_select_a_word_then_a_line_then_a_paragraph() {
        for touch in [false, true] {
            let context = egui::Context::default();
            let mut terminal = Terminal::new(zyt_term::TerminalConfig {
                columns: 40,
                rows: 8,
                ..Default::default()
            })
            .unwrap();
            terminal.feed(b"alpha beta\r\nsecond\r\n\r\nthird");
            let mut content = Snapshot::new();
            let mut cache = crate::cache::TerminalCache::new();
            let mut frame = |events, time| {
                frame_at(
                    &context,
                    &mut terminal,
                    &mut content,
                    &mut cache,
                    events,
                    time,
                )
            };
            let at = egui::pos2(16.0, 10.0);
            frame(vec![egui::Event::PointerMoved(at)], 0.0);
            for (index, kind) in [
                None,
                Some(SelectionKind::Semantic),
                Some(SelectionKind::Lines),
                Some(SelectionKind::Paragraph),
            ]
            .into_iter()
            .enumerate()
            {
                let mut events = Vec::new();
                for pressed in [true, false] {
                    if touch {
                        let phase = if pressed {
                            egui::TouchPhase::Start
                        } else {
                            egui::TouchPhase::End
                        };
                        events.push(finger(phase, at));
                    }
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = frame(events, 0.1 * (index + 1) as f64);
                let found = output.commands.iter().find_map(|command| match command {
                    Command::SelectStart { kind, .. } => Some(*kind),
                    _ => None,
                });
                assert_eq!(found, kind, "touch = {touch}, press {}", index + 1);
            }
            assert_eq!(
                terminal.selected_text().as_deref().map(str::trim_end),
                Some("alpha beta\nsecond")
            );
        }
    }

    #[test]
    fn a_finger_opens_the_menu_on_hold_and_scrolls_on_drag() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        let word = "abcdefghijabcdefghijabcdefghijabcdefghij";
        for _ in 0..16 {
            terminal.feed(word.as_bytes());
            terminal.feed(b"\r\n");
        }

        terminal.feed(b"\x1b[?1000h\x1b[?1006h");
        let at = egui::pos2(30.0, 20.0);
        let far = egui::pos2(65.0, 20.0);
        let down = egui::pos2(30.0, 70.0);
        let primary = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let start = |pos| {
            vec![
                finger(egui::TouchPhase::Start, pos),
                egui::Event::PointerMoved(pos),
                primary(pos, true),
            ]
        };
        let end = |pos| {
            vec![
                finger(egui::TouchPhase::End, pos),
                primary(pos, false),
                egui::Event::PointerGone,
            ]
        };
        let mut frame = |events, time| {
            frame_at(
                &context,
                &mut terminal,
                &mut content,
                &mut cache,
                events,
                time,
            )
        };

        frame(vec![egui::Event::PointerMoved(at)], 0.0);
        let click = frame(start(at).into_iter().chain(end(at)).collect(), 0.05);
        assert!(click.bytes.ends_with(b"m"));
        assert!(click.bytes.contains(&b'M'));

        frame(start(at), 0.1);
        let held = frame(vec![], 1.0);
        assert!(held.context_requested);
        assert!(!frame(end(at), 1.1).commands.contains(&Command::Copy));

        frame(start(at), 1.4);
        assert!(frame(vec![], 2.3).context_requested);
        let moved = frame(
            vec![
                finger(egui::TouchPhase::Move, down),
                egui::Event::PointerMoved(down),
            ],
            2.4,
        );
        assert!(moved.commands.iter().any(|command| matches!(command,
            Command::Scroll(lines) if *lines > 0)));
        assert!(!moved.commands.iter().any(|command| matches!(
            command,
            Command::SelectStart { .. }
                | Command::SelectUpdate { .. }
                | Command::SelectExtend { .. }
                | Command::SelectClear
        )));
        let released = frame(end(down), 2.5);
        assert!(!released.commands.contains(&Command::Copy));

        let pinch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(2),
            phase,
            pos: far,
            force: None,
        };
        frame(start(at), 2.6);
        frame(vec![pinch(egui::TouchPhase::Start)], 2.7);
        let pinched = frame(
            vec![
                finger(egui::TouchPhase::Move, down),
                egui::Event::PointerMoved(down),
            ],
            2.8,
        );
        assert!(
            !pinched
                .commands
                .iter()
                .any(|command| matches!(command, Command::Scroll(_)))
        );
        frame(vec![pinch(egui::TouchPhase::End)], 2.9);
        let after_pinch = frame(end(down), 3.0);
        assert!(
            !after_pinch.commands.iter().any(|command| matches!(
                command,
                Command::Scroll(_) | Command::SelectExtend { .. }
            ))
        );

        assert!(terminal.selected_text().is_none());
    }

    /// A page another reader took from the terminal in between is still the
    /// page the view draws next.
    ///
    /// Whoever else reads the terminal — a test, a report — once took the mark
    /// of having changed off it, and the grid stayed what it was until a key
    /// was pressed.
    #[test]
    fn a_page_read_elsewhere_is_still_drawn() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.feed(b"first");
        let _ = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            Vec::new(),
        );

        terminal.feed(b" and second");
        terminal.render_into(&mut RenderableContent::default());
        cache.forget();
        let _ = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            Vec::new(),
        );

        assert!(
            content.page().cells.iter().any(|cell| cell.ch == 'd'),
            "the view draws the page the terminal holds"
        );
    }

    /// A program reading the mouse is told about the press, and the selection
    /// goes away under it just as it would with nothing reading the mouse.
    /// A link is opened by `ctrl` and the left button together. The button
    /// alone is a press on the text the link is drawn over, and the link is
    /// still reported as the one under the pointer, which is what underlines it
    /// and shows its address.
    #[test]
    fn a_link_is_opened_with_ctrl_and_never_by_the_left_button_alone() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.feed(
            b"\x1b]8;;https://example.invalid/one\x1b\\a link worth pressing on\x1b]8;;\x1b\\",
        );

        // A point in the first row, which is the row the link stands in.
        let at = egui::pos2(30.0, 6.0);
        let press = |modifiers: egui::Modifiers| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                },
            ]
        };

        // The toolkit decides what the pointer is over from the frame before
        // it, so the pointer arrives in one frame and presses in the next.
        let arrive = || vec![egui::Event::PointerMoved(at)];

        let _ = frame_with(&context, &mut terminal, &mut content, &mut cache, arrive());
        let alone = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            press(egui::Modifiers::NONE),
        );
        assert!(
            alone.hovered_link.is_some(),
            "the link is the one under the pointer"
        );
        assert!(
            alone.opened_link.is_none(),
            "and the left button alone opens nothing"
        );

        let ctrl = held(&["ctrl"]);
        let _ = frame_held(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            arrive(),
            ctrl,
        );
        let opened = frame_held(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            press(ctrl),
            ctrl,
        );
        assert_eq!(
            opened.opened_link.map(|target| target.uri),
            Some("https://example.invalid/one".to_string()),
            "ctrl and the left button together open it"
        );

        // The right button is not asked for a modifier: it opens the menu of
        // the link, which is a question and not an act.
        let menu = |modifiers: egui::Modifiers| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers,
                },
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers,
                },
            ]
        };
        let _ = frame_with(&context, &mut terminal, &mut content, &mut cache, arrive());
        let asked = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            menu(egui::Modifiers::NONE),
        );
        assert_eq!(
            asked.link_menu.map(|target| target.uri),
            Some("https://example.invalid/one".to_string()),
            "the right button alone still asks for its menu"
        );
    }

    /// `Ctrl` opens a link, and the keys a selection is made with do not.
    #[test]
    fn the_keys_that_open_a_link() {
        assert!(opens_link(&held(&["ctrl"]), false));
        assert!(!opens_link(&held(&[]), false));
        assert!(!opens_link(&held(&["shift"]), false));
        assert!(!opens_link(&held(&["ctrl", "shift"]), false));
        assert!(!opens_link(&held(&["ctrl", "alt"]), true));
        // The right `Alt` of a layout with a third level is reported as the key
        // and not as the modifier, and it is the same two keys held.
        assert!(!opens_link(&held(&["ctrl"]), true));
    }

    /// A press reported to a program is bytes for the device and nothing else:
    /// whether input ends a selection is the caller's to decide, and the
    /// caller decides it for every byte it sends, not only for the mouse.
    #[test]
    fn a_press_reported_to_a_program_leaves_the_selection_to_the_caller() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.feed(b"\x1b[?1000hsomething worth selecting");
        assert!(terminal.modes().mouse_report, "the program reads the mouse");
        terminal
            .selection_start(SelectionKind::Lines, 0, 0)
            .expect("a selection");
        assert!(
            terminal
                .selected_text()
                .is_some_and(|text| !text.is_empty()),
            "there is something selected"
        );
        let selected = terminal.selected_text();

        // The toolkit decides what the pointer is over from the frame before
        // it, so the pointer arrives in one frame and presses in the next.
        let at = egui::pos2(30.0, 20.0);
        let _ = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            vec![egui::Event::PointerMoved(at)],
        );
        let output = frame_with(
            &context,
            &mut terminal,
            &mut content,
            &mut cache,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
        );

        assert!(!output.bytes.is_empty(), "the press is reported");
        assert_eq!(
            terminal.selected_text(),
            selected,
            "and the widget left the selection where it was"
        );
    }

    #[test]
    fn only_a_picture_that_grew_the_atlas_asks_for_another_frame() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        terminal.feed(b"a line of plain text\r\n");
        let _ = painted_frame(&context, &mut terminal, &mut content, &mut cache);
        assert!(
            context.has_requested_repaint(),
            "the letters of the first picture grew the atlas, so the frame that sees it is asked for"
        );

        let settled = egui::Context::default();
        let mut kept = crate::cache::TerminalCache::new();
        for _ in 0..3 {
            terminal.feed(b"a line of plain text\r\n");
            let _ = painted_frame(&settled, &mut terminal, &mut content, &mut kept);
        }
        terminal.feed(b"a line of plain text\r\n");
        let built = painted_frame(&settled, &mut terminal, &mut content, &mut kept);
        assert!(!built.is_empty(), "something was painted");
        assert!(
            !settled.has_requested_repaint(),
            "a picture of letters that were already laid out grew nothing and asks for nothing"
        );

        // nothing changed, so nothing is built and nothing is asked for
        let quiet = egui::Context::default();
        let mut still = crate::cache::TerminalCache::new();
        let _ = painted_frame(&quiet, &mut terminal, &mut content, &mut still);
        let _ = painted_frame(&quiet, &mut terminal, &mut content, &mut still);
        let settled = painted_frame(&quiet, &mut terminal, &mut content, &mut still);
        assert!(
            !quiet.has_requested_repaint(),
            "a frame that painted the picture it kept asks for nothing"
        );
        assert!(!settled.is_empty(), "something was painted");
    }

    #[test]
    fn a_picture_survives_an_atlas_that_grew_under_it() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 60,
            rows: 12,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut kept = crate::cache::TerminalCache::new();

        terminal.feed(b"plain ascii to start with\r\n");
        let _ = painted_frame(&context, &mut terminal, &mut content, &mut kept);
        let first_atlas = context.fonts(|fonts| fonts.font_image_size());

        let blocks = [
            0x0400_u32, 0x0450, 0x0370, 0x03b0, 0x2500, 0x2540, 0x00c0, 0x0100,
        ];
        for block in blocks {
            for step in (0..40).step_by(40) {
                let line: String = (0..40)
                    .filter_map(|at| char::from_u32(block + step + at))
                    .collect();
                terminal.feed(line.as_bytes());
                terminal.feed(b"\r\n");
            }
            let _ = painted_frame(&context, &mut terminal, &mut content, &mut kept);
        }
        for block in [0x1f600_u32, 0x1f630, 0x1f680] {
            let line: String = (0..30)
                .filter_map(|at| char::from_u32(block + at))
                .collect();
            terminal.feed(line.as_bytes());
            terminal.feed(b"\r\n");
            let _ = painted_frame(&context, &mut terminal, &mut content, &mut kept);
        }

        let grown = context.fonts(|fonts| fonts.font_image_size());
        assert_ne!(
            grown, first_atlas,
            "the characters of this test are meant to grow the atlas"
        );

        let with_kept_glyphs = painted_frame(&context, &mut terminal, &mut content, &mut kept);
        let mut fresh = crate::cache::TerminalCache::new();
        let from_nothing = painted_frame(&context, &mut terminal, &mut content, &mut fresh);

        assert_eq!(
            with_kept_glyphs.len(),
            from_nothing.len(),
            "the same glyphs"
        );
        for (place, (kept_vertex, fresh_vertex)) in
            with_kept_glyphs.iter().zip(&from_nothing).enumerate()
        {
            assert_eq!(
                kept_vertex, fresh_vertex,
                "vertex {place} of a picture whose atlas grew under it"
            );
        }
    }

    #[test]
    fn a_picture_kept_and_built_again_is_the_one_built_from_nothing() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut kept = crate::cache::TerminalCache::new();

        terminal.feed(b"first line\r\nsecond line\r\n\x1b[32mgreen\x1b[0m and plain\r\n");
        let _ = painted_frame(&context, &mut terminal, &mut content, &mut kept);

        terminal.feed(b"\x1b[1;1Hchanged\r\n");
        terminal.feed(b"\x1b[7mreverse\x1b[0m tail\r\n");
        let grown = painted_frame(&context, &mut terminal, &mut content, &mut kept);

        let mut fresh = crate::cache::TerminalCache::new();
        let whole = painted_frame(&context, &mut terminal, &mut content, &mut fresh);

        assert!(!whole.is_empty(), "something was painted");
        assert_eq!(
            grown.len(),
            whole.len(),
            "a picture kept row by row has the triangles of one built in full"
        );
        for (place, (kept_vertex, fresh_vertex)) in grown.iter().zip(&whole).enumerate() {
            assert_eq!(kept_vertex, fresh_vertex, "vertex {place}");
        }
    }

    /// The band creeps the page only at the two edges, upwards at the top and
    /// downwards at the bottom, and faster the further into it the pointer
    /// stands.
    #[test]
    fn the_band_that_creeps_the_page() {
        let row = 10.0;
        let rect = Rect::from_min_size(egui::pos2(0.0, 100.0), Vec2::new(200.0, 300.0));
        let band = row * SELECTION_EDGE_CELLS;

        assert_eq!(edge_rate(250.0, rect, row), 0.0, "the middle of the view");
        assert_eq!(
            edge_rate(rect.min.y + band, rect, row),
            0.0,
            "where the band begins"
        );

        let shallow = edge_rate(rect.min.y + band - 1.0, rect, row);
        assert!(shallow > 0.0, "the top brings back what stood above");
        assert!(shallow < SELECTION_EDGE_FASTEST);
        assert!(
            edge_rate(rect.min.y, rect, row) > shallow,
            "deeper is faster"
        );
        assert_eq!(edge_rate(rect.min.y, rect, row), SELECTION_EDGE_FASTEST);
        assert_eq!(
            edge_rate(rect.min.y - 500.0, rect, row),
            SELECTION_EDGE_FASTEST,
            "a pointer off the view is held at the fastest"
        );

        assert_eq!(edge_rate(rect.max.y, rect, row), -SELECTION_EDGE_FASTEST);
        assert!(edge_rate(rect.max.y - band + 1.0, rect, row) < 0.0);

        let thin = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(200.0, 30.0));
        assert_eq!(edge_rate(15.0, thin, row), 0.0, "a view of three rows");
    }

    /// A creep slower than a row a frame still moves the page, because the part
    /// of a row it came to is carried to the next frame.
    #[test]
    fn a_creep_of_part_of_a_row() {
        let mut carried = 0.0;
        let mut moved = 0;
        for _ in 0..4 {
            let (lines, left) = crept_lines(carried, 0.3);
            carried = left;
            moved += lines;
        }

        assert_eq!(moved, 1);
        assert_eq!(crept_lines(0.5, -2.75), (-2, -0.25));
    }

    /// A selection dragged against the top of the view creeps the page, and
    /// what arrives is added to the selection.
    ///
    /// The pointer stands still at the edge for those frames: what moves the
    /// page is the time the drag spends there and not another movement, because
    /// a pointer already at the edge has nowhere left to move.
    #[test]
    fn a_selection_dragged_to_the_edge_creeps_the_page() {
        let context = egui::Context::default();
        let mut terminal = Terminal::new(zyt_term::TerminalConfig {
            columns: 40,
            rows: 8,
            ..zyt_term::TerminalConfig::default()
        })
        .expect("a terminal");
        let mut content = Snapshot::new();
        let mut cache = crate::cache::TerminalCache::new();

        for line in 0..30 {
            terminal.feed(format!("line{line:02}\r\n").as_bytes());
        }

        let middle = egui::pos2(30.0, 200.0);
        let edge = egui::pos2(30.0, 1.0);
        let mut time = 0.0;
        let mut frame = |terminal: &mut Terminal, events: Vec<egui::Event>| {
            time += 0.05;
            let _ = frame_at(&context, terminal, &mut content, &mut cache, events, time);
        };

        frame(&mut terminal, vec![egui::Event::PointerMoved(middle)]);
        frame(
            &mut terminal,
            vec![egui::Event::PointerButton {
                pos: middle,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
        );
        frame(&mut terminal, vec![egui::Event::PointerMoved(edge)]);

        assert!(terminal.selecting(), "the drag picks out a selection");
        assert_eq!(terminal.display_offset(), 0, "nothing has crept yet");
        let reached = selected_lines(&terminal);

        for _ in 0..8 {
            frame(&mut terminal, Vec::new());
        }

        let offset = terminal.display_offset();
        assert!(offset > 0, "the page came to the pointer");
        assert_eq!(
            selected_lines(&terminal),
            reached + offset,
            "every line that arrived was added to the selection"
        );

        let before = offset;
        for _ in 0..4 {
            frame(&mut terminal, Vec::new());
        }
        assert!(terminal.display_offset() > before, "and it keeps creeping");

        frame(
            &mut terminal,
            vec![
                egui::Event::PointerButton {
                    pos: edge,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
                egui::Event::PointerGone,
            ],
        );
        let stopped = terminal.display_offset();
        frame(&mut terminal, Vec::new());
        assert_eq!(
            terminal.display_offset(),
            stopped,
            "a drag that is over moves nothing"
        );
    }
}
