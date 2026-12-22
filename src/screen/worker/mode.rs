//! tmux control mode on the line of a screen: where it starts and ends in the
//! bytes, what is held meanwhile, and what the plain terminal gets back.
//!
//! Moved from the session with the terminal. The states are the same:
//!
//! ```text
//!              ESC P1000p              first line is %begin … 0
//!   Plain ─────────────────► Entering ─────────────────────► Control
//!     ▲  first line another,    │                               │ %exit, detach,
//!     │  held past the buffer,  │                               │ the switch off
//!     │  or the button: given up│                               ▼
//!     └─────────────────────────┘                            Leaving
//!     ▲                                                         │
//!     └──────────────── ESC \, the button, a disconnect ────────┘
//!     ▲
//!     └──── from Control: a line not of tmux on a console; the button
//!           while tmux is silent
//! ```

use super::Screen;
use crate::screen::board::TmuxSaid;
use crate::screen::command::TmuxCommand;
use crate::tmux::{Control, PaneConfig, Phase};
use zyt_term::TerminalEvent;
use zyt_tmux::Piece;

/// What a start of the mode holds until its first line says whether it is
/// tmux.
#[derive(Debug, Default)]
pub struct Entering {
    /// The bytes after `ESC P1000p`.
    held: Vec<u8>,
    /// What was typed meanwhile.
    input: Vec<u8>,
}

/// What the plain terminal stood with before the mode, back after it.
#[derive(Debug, Default)]
pub struct Plain {
    title: Option<String>,
    working_directory: Option<std::path::PathBuf>,
    progress: Option<zyt_term::ProgressState>,
}

/// What the button of tmux shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TmuxLook {
    /// Entering or leaving: an answer is awaited, and this much input held.
    Waiting {
        /// Bytes typed and held.
        held: usize,
        /// Leaving rather than entering.
        leaving: bool,
    },
    /// The mode stands and tmux is silent: a command waits, and nothing at
    /// all came from it for this long.
    Unanswered {
        /// Seconds since tmux was last heard.
        seconds: u64,
        /// Bytes typed and held.
        held: usize,
    },
    /// The mode stands.
    Shown {
        /// The window shown, once it is known.
        window: Option<String>,
        /// `window` names the pane shown of a window of several.
        pane: bool,
        /// How many windows of the session call: a bell or a notification
        /// while not shown.
        calling: usize,
    },
}

/// Bytes held while entering when no read buffer bounds them.
const HELD_WITHOUT_BUFFER: usize = crate::config::DEFAULT_READ_BUFFER * 1024;

impl Screen {
    /// Takes a chunk of the line: plain bytes to the terminal, the protocol of
    /// tmux to the mode. With the switch off and no mode standing, the path is
    /// the one of before, byte for byte.
    pub(super) fn take_in(&mut self, chunk: &mut [u8]) {
        if !self.tmux_control
            && !self.splitter.inside()
            && self.entering.is_none()
            && self.tmux.is_none()
        {
            self.terminal.feed(chunk);
            return;
        }
        let mut start = 0;
        while start < chunk.len() {
            let rest = &mut chunk[start..];
            let base = rest.as_ptr() as usize;
            let length = rest.len();
            let mut splitter = std::mem::take(&mut self.splitter);
            let mut restart = None;
            splitter.split(rest, |piece| {
                if restart.is_some() {
                    return;
                }
                match piece {
                    Piece::Plain(bytes) => self.terminal.feed(bytes),
                    Piece::Entered => self.entering = Some(Entering::default()),
                    Piece::Control(bytes) => {
                        let end = end_in_chunk(base, length, bytes);
                        if !self.take_control(bytes) {
                            restart = Some(end);
                        }
                    }
                    Piece::Left => self.left(),
                }
            });
            self.splitter = splitter;
            match restart {
                Some(end) => {
                    self.splitter.reset();
                    start += end;
                }
                None => break,
            }
        }
        self.write_commands();
    }

    /// Bytes inside the mode; `false` when the start was given up and the
    /// rest of the chunk is plain.
    fn take_control(&mut self, bytes: &mut [u8]) -> bool {
        if let Some(control) = &mut self.tmux {
            control.feed(bytes);
            return !self.tmux_gone();
        }
        let limit = self.read_buffer.unwrap_or(HELD_WITHOUT_BUFFER);
        let Some(entering) = &mut self.entering else {
            self.terminal.feed(bytes);
            return true;
        };
        entering.held.extend_from_slice(bytes);
        match opens_the_mode(&entering.held) {
            Some(true) => {
                self.begin_tmux();
                !self.tmux_gone()
            }
            Some(false) => {
                self.give_up();
                false
            }
            None if entering.held.len() > limit => {
                self.give_up();
                false
            }
            None => true,
        }
    }

    /// The first line was the opening pair of tmux: the mode stands. What was
    /// typed meanwhile was for the shell, and the shell is gone.
    fn begin_tmux(&mut self) {
        let Some(mut entering) = self.entering.take() else {
            return;
        };
        self.plain = Plain {
            title: self.said.title.clone(),
            working_directory: self.said.working_directory.clone(),
            progress: self.said.progress,
        };
        let mut control = Control::new(
            self.lossy,
            self.pane_config(),
            self.area,
            self.read_buffer.unwrap_or(0),
        );
        control.set_pause(self.tmux_pause);
        control.set_unanswered_after(self.tmux_unanswered_after);
        control.feed(&mut entering.held);
        self.tmux = Some(control);
        log::info!("tmux control mode began");
    }

    /// No tmux after all: what came goes to the plain terminal without
    /// `ESC P1000p`, which would have the emulator swallow what follows, and
    /// what was typed goes to the line. Nothing is written for it.
    fn give_up(&mut self) {
        let Some(entering) = self.entering.take() else {
            return;
        };
        log::info!("the start of tmux control mode was given up");
        self.terminal.feed(&entering.held);
        self.write(&entering.input);
    }

    /// `ESC \` after `%exit`: the end of the mode.
    fn left(&mut self) {
        if self.tmux.is_some() {
            self.end_tmux();
        } else {
            self.give_up();
        }
    }

    /// The mode is over: the plain terminal is shown again at the size of the
    /// area, and what was typed while leaving goes to the shell that came back.
    fn end_tmux(&mut self) {
        let Some(mut control) = self.tmux.take() else {
            return;
        };
        let keys = control.take_keys();
        let leaving = control.phase() == Phase::Leaving;
        self.after_tmux();
        if leaving {
            self.write(&keys);
        }
        log::info!("tmux control mode ended");
    }

    /// Something other than tmux speaks on the line: the shell tmux ran from,
    /// back after the connection under it dropped. The mode is over at once:
    /// what was held is thrown away, since it was for tmux, what came is shown
    /// in the plain terminal, and the desktop is told. `true` when it was so.
    fn tmux_gone(&mut self) -> bool {
        let Some(gone) = self.tmux.as_mut().and_then(Control::take_gone) else {
            return false;
        };
        self.tmux = None;
        self.after_tmux();
        self.splitter.reset();
        self.terminal.feed(&gone);
        self.told
            .messages
            .push(rust_i18n::t!("tmux.gone").to_string());
        log::info!("tmux control mode ended: tmux is gone from the line");
        true
    }

    /// Looks at the clock of the answers of tmux once a turn, and writes what
    /// it let go of.
    pub(super) fn watch_tmux(&mut self) {
        let counting = !self.said.held_for_selection
            && !self.read_hold
            && self
                .wire
                .as_ref()
                .is_none_or(|wire| wire.pending_output() == 0);
        let Some(control) = &mut self.tmux else {
            return;
        };
        let silent = control.unanswered().is_some();
        control.tick(std::time::Instant::now(), counting);
        self.said_moved |= silent != control.unanswered().is_some();
        self.write_commands();
    }

    /// Drops the mode with nothing written: a disconnect by hand.
    pub(super) fn drop_tmux(&mut self) {
        self.entering = None;
        self.splitter.reset();
        if self.tmux.take().is_some() {
            self.after_tmux();
        }
    }

    fn after_tmux(&mut self) {
        let plain = std::mem::take(&mut self.plain);
        self.said.title = plain.title;
        self.said.working_directory = plain.working_directory;
        self.said.progress = plain.progress;
        self.said_moved = true;
        self.told.view_changed = true;
        let (columns, rows) = self.area;
        let _ = self.terminal.resize(columns, rows);
        self.keep_scrollback();
    }

    /// What was typed: held while the mode is entered, sent as `send-keys`
    /// while it stands, and to the line everywhere else.
    pub(super) fn input(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        if let Some(entering) = &mut self.entering {
            entering.input.extend_from_slice(data);
            return;
        }
        if let Some(control) = &mut self.tmux {
            control.input(data);
            self.write_commands();
            return;
        }
        self.write(data);
    }

    pub(super) fn restore_user_size(&mut self) {
        if self.foreground
            && let Some(control) = &mut self.tmux
        {
            control.restore_size(self.area);
        }
    }

    /// Writes a key typed: by `name` to tmux in control mode, which encodes it
    /// for the terminal of its pane; as `bytes`, this terminal's encoding of
    /// it, everywhere else.
    fn key(&mut self, name: &str, bytes: &[u8]) {
        self.restore_user_size();
        match &mut self.tmux {
            Some(control) if self.entering.is_none() => {
                control.key(name, bytes);
                self.write_commands();
            }
            _ => self.input(bytes),
        }
    }

    /// Writes what the mode has for the line and passes on what it has to say.
    pub(super) fn write_commands(&mut self) {
        let Some(control) = &mut self.tmux else {
            return;
        };
        let out = control.take_out();
        let told = control.take_told();
        if control.take_shown_changed() {
            self.told.view_changed = true;
        }
        if control.take_lists_changed() {
            self.told.lists_changed = true;
        }
        self.write(&out);
        self.told.messages.extend(told);
    }

    /// The events of the terminal shown, and in the mode the commands of the
    /// shells of every pane.
    pub(super) fn take_terminal_events(&mut self) -> Vec<TerminalEvent> {
        match &mut self.tmux {
            Some(control) => control.take_events(),
            None => self.terminal.take_events(),
        }
    }

    pub(super) fn pane_config(&self) -> PaneConfig {
        PaneConfig {
            scrollback: crate::config::scrollback_lines(
                self.settings.scrollback_memory,
                self.area.0,
            ),
            clipboard: self.settings.clipboard,
            pictures: self.settings.pictures,
            overflow: self.overflow,
        }
    }

    pub(super) fn configure_panes(&mut self) {
        let config = self.pane_config();
        if let Some(control) = &mut self.tmux {
            control.set_config(config);
        }
    }

    /// Gives the area a size: the grid, or under tmux the panes through tmux.
    pub(super) fn resize(&mut self, columns: usize, rows: usize) {
        self.area = (columns, rows);
        if let Some(control) = &mut self.tmux {
            if self.foreground {
                control.resize(columns, rows);
                self.write_commands();
            }
            return;
        }
        if let Err(error) = self.terminal.resize(columns, rows) {
            log::debug!("the screen keeps its size: {error}");
        }
        self.keep_scrollback();
    }

    /// Applies a command of the window for the mode.
    pub(super) fn tmux_command(&mut self, command: TmuxCommand) {
        let dismiss_selection = match &command {
            TmuxCommand::Choose(crate::tmux::Choice::Settle) => false,
            TmuxCommand::Press
            | TmuxCommand::Jump
            | TmuxCommand::Choose(_)
            | TmuxCommand::Refresh => true,
            _ => false,
        };
        if dismiss_selection {
            self.shown_mut().selection_clear();
        }
        match command {
            TmuxCommand::Key { name, bytes } => return self.key(&name, &bytes),
            TmuxCommand::Allowed(on) => return self.set_tmux_control(on),
            TmuxCommand::Press => {
                self.said_moved = true;
                return self.press_tmux();
            }
            TmuxCommand::Pause(pause) => {
                if self.tmux_pause == pause {
                    return;
                }
                self.tmux_pause = pause;
                if let Some(control) = &mut self.tmux {
                    control.set_pause(pause);
                }
            }
            TmuxCommand::Overflow(overflow) => {
                if self.overflow != overflow {
                    self.overflow = overflow;
                    self.configure_panes();
                }
            }
            TmuxCommand::ReadBuffer(bytes) => {
                self.read_buffer = bytes;
                if let Some(control) = &mut self.tmux {
                    control.fit(bytes.unwrap_or(0));
                }
            }
            TmuxCommand::LoadHistory => {
                if let Some(control) = &mut self.tmux {
                    control.load_history();
                }
            }
            TmuxCommand::Jump => {
                if let Some(control) = &mut self.tmux {
                    control.jump_to_now();
                }
            }
            TmuxCommand::Foreground(active) => {
                self.foreground = active;
                if !active && let Some(control) = &mut self.tmux {
                    control.defer_size();
                }
            }
            TmuxCommand::RestoreSize => {
                if let Some(control) = &mut self.tmux {
                    control.restore_size(self.area);
                }
            }
            TmuxCommand::LocalFocus(window, pane) => {
                if let Some(control) = &mut self.tmux {
                    control.choose(crate::tmux::Choice::Focus { window, pane });
                }
            }
            TmuxCommand::Choose(choice) => {
                if let Some(control) = &mut self.tmux {
                    if self.foreground {
                        control.prepare_choice(&choice, self.area);
                    }
                    control.choose(choice);
                }
            }
            TmuxCommand::InputTo(pane, bytes) => {
                self.restore_user_size();
                if let Some(control) = &mut self.tmux {
                    control.input_to(pane, &bytes);
                }
            }
            TmuxCommand::Refresh => {
                if let Some(control) = &mut self.tmux {
                    control.refresh();
                }
            }
            TmuxCommand::LineLost => {
                if let Some(control) = &mut self.tmux {
                    control.line_lost();
                }
            }
            TmuxCommand::LineBack => {
                if let Some(control) = &mut self.tmux {
                    control.line_back();
                }
            }
            TmuxCommand::UnansweredAfter(after) => {
                if self.tmux_unanswered_after == after {
                    return;
                }
                self.tmux_unanswered_after = after;
                if let Some(control) = &mut self.tmux {
                    control.set_unanswered_after(after);
                }
            }
            TmuxCommand::ReadHold(held) => self.read_hold = held,
        }
        self.write_commands();
    }

    /// Whether `ESC P1000p` may start the mode. Turned off while the mode
    /// stands, the mode is left with `detach`, as from the menu, rather than
    /// cut: tmux would go on writing its protocol into a terminal that no
    /// longer reads it.
    fn set_tmux_control(&mut self, on: bool) {
        self.tmux_control = on;
        if on {
            return;
        }
        if self.entering.is_some() {
            self.give_up();
            self.splitter.reset();
        }
        if let Some(control) = &mut self.tmux {
            control.detach();
            self.write_commands();
        }
    }

    /// The button of tmux was pressed.
    ///
    /// Entering, it gives up: what came is shown as text, what was typed is
    /// sent. Leaving, the plain terminal is back at once, and what more comes
    /// of the protocol reaches it as text. With tmux silent, the same, after
    /// `detach` alone: what was held for tmux is thrown away.
    fn press_tmux(&mut self) {
        if self.entering.is_some() {
            self.give_up();
            self.splitter.reset();
            return;
        }
        if let Some(control) = self
            .tmux
            .as_mut()
            .filter(|control| control.unanswered().is_some())
        {
            let detach = control.abandon();
            self.write(&detach);
            self.end_tmux();
            self.splitter.reset();
            return;
        }
        if self
            .tmux
            .as_ref()
            .is_some_and(|control| control.phase() == Phase::Leaving)
        {
            self.end_tmux();
            self.splitter.reset();
        }
    }

    /// What the window reads of the mode, as it stands.
    pub(super) fn tmux_said(&self) -> TmuxSaid {
        let look = match (&self.entering, &self.tmux) {
            (Some(entering), _) => Some(TmuxLook::Waiting {
                held: entering.input.len(),
                leaving: false,
            }),
            (None, Some(control)) => Some(match control.phase() {
                _ if let Some(silent) = control.unanswered() => TmuxLook::Unanswered {
                    seconds: silent.as_secs(),
                    held: control.keys_held(),
                },
                Phase::Control => TmuxLook::Shown {
                    window: control.label(),
                    pane: control.named_pane().is_some(),
                    calling: control.calling(),
                },
                Phase::Leaving => TmuxLook::Waiting {
                    held: control.keys_held(),
                    leaving: true,
                },
            }),
            (None, None) => None,
        };
        let control = self.tmux.as_ref();
        TmuxSaid {
            look,
            menu: control
                .filter(|control| {
                    control.phase() == Phase::Control && control.unanswered().is_none()
                })
                .map(Control::menu),
            lag: control.and_then(Control::lag),
            above_top: control.and_then(Control::above_top),
            loading: control.is_some_and(Control::loading),
            places: control.map(Control::places).unwrap_or_default(),
            report: control.map(Control::report),
            sets_size: control.is_some(),
            takes_names: control.is_some() && self.entering.is_none(),
        }
    }
}

/// Where a piece ends in the chunk it was cut from; past the chunk when it is
/// a piece the splitter held back, which is all of it.
fn end_in_chunk(base: usize, length: usize, piece: &[u8]) -> usize {
    let start = piece.as_ptr() as usize;
    match start.checked_sub(base) {
        Some(offset) if offset + piece.len() <= length => offset + piece.len(),
        _ => length,
    }
}

/// Whether the first line after `ESC P1000p` is the opening pair of tmux:
/// `%begin`, three numbers, flags with no `1` in them. `None` until the line
/// is whole.
fn opens_the_mode(held: &[u8]) -> Option<bool> {
    let end = memchr::memchr(b'\n', held)?;
    let line = held[..end].strip_suffix(b"\r").unwrap_or(&held[..end]);
    let words: Vec<&[u8]> = line.split(|&byte| byte == b' ').collect();
    let opening = match words.as_slice() {
        [b"%begin", time, number, flags] => {
            let numbers = [time, number, flags]
                .iter()
                .all(|word| !word.is_empty() && word.iter().all(u8::is_ascii_digit));
            numbers && flags.iter().all(|&digit| digit == b'0')
        }
        _ => false,
    };
    Some(opening)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opening_pair_is_known_by_its_first_line() {
        assert_eq!(opens_the_mode(b"%begin 1792 260 0\r\n%end"), Some(true));
        assert_eq!(opens_the_mode(b"%begin 1792 260 1\r\n"), Some(false));
        assert_eq!(opens_the_mode(b"hello\r\n"), Some(false));
        assert_eq!(opens_the_mode(b"%begin 1 2\r\n"), Some(false));
        assert_eq!(opens_the_mode(b"%begin 1792 2"), None);
    }

    #[test]
    fn a_piece_held_back_ends_the_chunk() {
        let chunk = [0u8; 10];
        let base = chunk.as_ptr() as usize;
        assert_eq!(end_in_chunk(base, 10, &chunk[2..5]), 5);
        assert_eq!(end_in_chunk(base, 10, b"\x1b"), 10);
    }
}
