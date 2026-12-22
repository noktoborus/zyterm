//! Icons of the interface, one code point each.

/// Settings, the gear.
pub const SETTINGS: &str = "\u{2699}";
/// One more entry of a list, the cross.
pub const ADD: &str = "\u{271a}";
/// Throwing an entry away, the waste basket.
pub const REMOVE: &str = "\u{1f5d1}";
/// Copying, the sheets.
pub const COPY: &str = "\u{1f5d0}";
/// Starting a console again when it ends, the clockwise arrow.
pub const RESTART: &str = "\u{21bb}";
/// Reading the list again, the turning arrow.
pub const REFRESH: &str = "\u{27f3}";
/// Closing a panel or stopping what runs, the cross in a box.
pub const CLOSE: &str = "\u{1f5d9}";
/// The way back out of the settings, the left triangle.
pub const BACK: &str = "\u{23f4}";
/// A session whose output may be acted on, the shield.
pub const TRUSTED: &str = "\u{1f6e1}";
/// A session whose output may not, the skull.
pub const UNTRUSTED: &str = "\u{2620}";

/// The color those two wear, wherever one of them stands.
///
/// The shield is the green of a connection that holds and the skull is the
/// color the toolkit warns in, so the two say which one they are before the
/// shape of them is read — and they say it the same way in the status bar and
/// in the settings, which is why the color is here and not beside each of them.
pub fn trust_color(ui: &egui::Ui, trusted: bool) -> egui::Color32 {
    if trusted {
        crate::ui::visuals::ok_color(ui)
    } else {
        ui.visuals().warn_fg_color
    }
}
/// What one value becomes, the right triangle.
pub const TO: &str = "\u{23f5}";
/// A step or a move upwards, the up triangle.
///
/// A match towards the beginning of the scrollback, an entry of a list raised
/// over the one above it, a plate sent to the head of the terminal.
pub const UP: &str = "\u{23f6}";
/// A step or a move downwards, the down triangle.
pub const DOWN: &str = "\u{23f7}";
/// Reading the query as the text it is, the capital T.
pub const LITERAL: &str = "\u{ff34}";
/// Reading the query loosely, the almost equal sign.
pub const FUZZY: &str = "\u{2248}";
/// Telling an upper case letter from a lower case one, the capital A.
pub const CASE: &str = "\u{ff21}";
/// Finding a word and not a part of one, the capital W.
pub const WORD: &str = "\u{ff37}";
/// Reading the query as a pattern, the asterisk.
pub const REGEX: &str = "\u{2731}";
/// Marking every match and not only one, the shaded block.
pub const HIGHLIGHT: &str = "\u{2593}";
/// Choosing a directory, the folder.
pub const FOLDER: &str = "\u{1f5c1}";
/// The entry of a menu that names what is in use, the bullet.
pub const CURRENT: &str = "\u{2022}";
/// What was cut off a name too long to show, the ellipsis.
pub const ELLIPSIS: &str = "\u{2026}";
/// The commands a shell marked, the arrow turning back on itself.
pub const HISTORY: &str = "\u{21ba}";
/// A region picked out of the grid, the square inside a square.
pub const SELECTION: &str = "\u{25a3}";
/// The stream of the session held by a program of this side, the chains.
pub const CAPTURED: &str = "\u{26d3}";
/// The mouse asked for by the program of the session, the mouse.
pub const MOUSE: &str = "\u{1f5b1}";
/// Looking through what the screen and the scrollback hold, the magnifier.
pub const SEARCH: &str = "\u{1f50d}";
/// Everything this window has running, the clipboard.
pub const TASKS: &str = "\u{1f4cb}";
/// What a program beside the line wrote down, the page.
pub const LOG: &str = "\u{1f4c4}";
/// Opening a value for writing, the pencil.
pub const EDIT: &str = "\u{270f}";
/// Something that will not work as it stands, the warning triangle.
pub const WARNING: &str = "\u{26a0}";
/// The plate of what the lines and the data have been doing, the bar chart.
pub const SIGNALS: &str = "\u{1f4ca}";
/// How far back a span of time reaches, the left triangle.
pub const EARLIER: &str = "\u{23f4}";

/// The plate a command of several lines is written in, the memo.
///
/// A page with a pencil on it: what it opens is a field to write in, which is
/// what tells it from the page of [`LOG`], a file something else wrote, and
/// from the pencil of [`EDIT`], one value of a list opened for writing.
pub const BLOCK: &str = "\u{1f4dd}";

/// A command sent with its carets read as control codes, the caret itself.
///
/// The notation is what the marker is about, so the marker is a character of
/// it: `crate::caret` reads `^C` and the plate of that command says `^`.
pub const CARET: &str = "^";

/// tmux in control mode: a square cut in four, as tmux shows its panes.
pub const TMUX: &str = "\u{229e}";

/// A session of tmux in its menu: two windows, one over the other.
pub const SESSION: &str = "\u{1f5d7}";
/// A window of tmux in its menu: a window with its title bar.
pub const WINDOW: &str = "\u{1f5d6}";
/// A pane of tmux in its menu: a square cut in two, a part of `TMUX`.
pub const PANE: &str = "\u{229f}";

/// A window that rang the bell.
pub const BELL: &str = "\u{1f514}";
/// A window of tmux calling with a notification, the envelope.
pub const NOTE: &str = "\u{2709}";

/// The microfont covers these icons. The caret is ordinary text.
#[cfg(test)]
pub const ALL: &[&str] = &[
    SETTINGS, ADD, REMOVE, COPY, RESTART, REFRESH, CLOSE, BACK, TRUSTED, UNTRUSTED, FOLDER, TO, UP,
    DOWN, LITERAL, FUZZY, CURRENT, CASE, WORD, REGEX, HIGHLIGHT, ELLIPSIS, HISTORY, CAPTURED,
    MOUSE, SEARCH, TASKS, LOG, EDIT, WARNING, SIGNALS, EARLIER, SELECTION, BLOCK, TMUX, BELL,
    SESSION, WINDOW, PANE, NOTE,
];

#[test]
fn icons_lead_only_the_interface_families() {
    use egui::FontFamily;
    let mut window = crate::ui::window_tests::window();
    let app = window.harness.state_mut();
    app.settings.fonts.interface = Some("missing family".into());
    app.mark_fonts_dirty();
    window.harness.run_steps(3);
    assert!(window.shows(&rust_i18n::t!("command.search.open")));
    window.harness.ctx.fonts_mut(|fonts| {
        let grid = crate::fonts::terminal_family();
        assert!(
            !fonts.definitions().families[&grid]
                .iter()
                .any(|name| name == "icons")
        );
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            assert_eq!(fonts.definitions().families[&family][0], "icons");
            let chars = fonts.characters(&family);
            for icon in ALL {
                let point = icon.chars().next().unwrap();
                assert!(chars[&point].iter().any(|name| name == "icons"), "{icon}");
            }
            for point in "AaЯя^".chars() {
                assert!(chars[&point].iter().all(|name| name != "icons"));
            }
        }
    });
}

/// Outward arrows around a window, command prompt or output lines.
pub fn selection_zone(ui: &egui::Ui, response: &egui::Response, zone: zyt_term::SelectionZone) {
    use egui::{Rect, Stroke, StrokeKind, vec2};
    use zyt_term::SelectionZone;
    let center = response.rect.center();
    let painter = ui.painter();
    let stroke = Stroke::new(1.6, ui.style().interact(response).fg_stroke.color);
    let line = |x, y, u, v| {
        painter.line_segment([center + vec2(x, y), center + vec2(u, v)], stroke);
    };
    painter.rect_stroke(
        Rect::from_center_size(center, vec2(16., 14.)),
        2.,
        stroke,
        StrokeKind::Middle,
    );
    for sign in [-1., 1.] {
        line(8. * sign, 0., 14. * sign, 0.);
        for y in [-3., 3.] {
            line(11. * sign, y, 14. * sign, 0.);
        }
    }
    match zone {
        SelectionZone::Terminal => line(-8., -3., 8., -3.),
        SelectionZone::Command => {
            line(-4., -3., 0., 0.);
            line(0., 0., -4., 3.);
            line(1., 3., 5., 3.);
        }
        SelectionZone::Output => {
            for y in [-3., 0., 3.] {
                line(-5., y, 5., y);
            }
        }
    }
}
