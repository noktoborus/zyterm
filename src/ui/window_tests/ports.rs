//! The menu of the sources with two ports of one USB device.

use egui_kittest::kittest::Queryable;
use zyterm::line::{PortInfo, PortKind, UsbInfo};

use super::window;

/// A port of the board of two CDC interfaces: one device, one serial number.
fn lilygo(path: &str, interface: &str) -> PortInfo {
    PortInfo {
        path: path.to_string(),
        kind: PortKind::Usb,
        usb: Some(UsbInfo {
            vid: 0x1209,
            pid: 0x0001,
            serial_number: Some("SN1".to_string()),
            manufacturer: Some("LILYGO".to_string()),
            product: Some("t-display-s3-uart".to_string()),
            interface: Some(interface.to_string()),
        }),
        accessible: true,
    }
}

/// Two ports of one device are two entries, and the second one opens the
/// second port: a port is its path (`RULE port.identity`).
#[test]
fn the_second_port_of_one_device_is_the_one_opened() {
    let mut window = window();
    {
        let app = window.harness.state_mut();
        app.ports = vec![
            lilygo("/dev/ttyACM0", "LILYGO Log/Settings"),
            lilygo("/dev/ttyACM1", "LILYGO UART"),
        ];
        let items = crate::ui::connect::items(app);
        app.menu.open(items).expect("the menu opens");
    }
    window.step_until("the menu", |window| window.shows("/dev/ttyACM0"));
    assert!(window.shows("/dev/ttyACM1"));
    window.harness.key_press(egui::Key::ArrowDown);
    window.harness.run_steps(2);
    assert!(
        window
            .harness
            .query_by_label_contains("LILYGO t-display-s3-uart")
            .is_some(),
        "the plate names the model"
    );
    assert!(
        window.harness.query_by_label_contains("SN1").is_some(),
        "the plate carries the serial number"
    );

    window.harness.get_by_label("/dev/ttyACM1").click();
    window.harness.run_steps(4);
    assert_eq!(
        window.harness.state().session.port_path(),
        Some("/dev/ttyACM1")
    );
}

/// A speed the driver rounds: the status bar shows the line the driver has,
/// and the menu of the line says it.
#[test]
fn the_status_bar_shows_the_line_the_driver_has() {
    let mut window = window();
    window.device.lock().unwrap().only_speed = Some(230_400);
    window
        .harness
        .state_mut()
        .set_line_params(zyterm::line::LineParams {
            baud_rate: 250_000,
            ..zyterm::line::LineParams::default()
        });
    window.step_until("the rounded speed", |window| window.shows("230400 8N1"));

    window.harness.get_by_label("230400 8N1").click();
    window.step_until("the menu of the line says what the port has", |window| {
        window
            .harness
            .query_by_label_contains("230400 8N1 now")
            .is_some()
    });
}

/// A press on a line the driver drives takes it by hand and flips its level;
/// the next presses flip it and keep it by hand; the menu of the right button
/// hands it back to the driver, on the level the open left. The fake port
/// reports no level of its own, so that level is down.
#[test]
fn a_press_on_a_line_sets_it_by_hand_and_the_menu_hands_it_back() {
    let mut window = window();
    let held = |window: &super::Window| window.harness.state().session.dtr_hold;
    let level = |window: &super::Window| window.device.lock().unwrap().dtr;
    assert_eq!(
        held(&window),
        zyterm::line::LineHold::Auto,
        "the driver by default"
    );

    window.harness.get_by_label("DTR").click();
    window.step_until("DTR up by hand", |window| level(window) == Some(true));
    assert_eq!(held(&window), zyterm::line::LineHold::Up);

    window.harness.get_by_label("DTR").click();
    window.step_until("DTR down by hand", |window| level(window) == Some(false));
    assert_eq!(held(&window), zyterm::line::LineHold::Down);

    window.harness.get_by_label("DTR").click();
    window.step_until("DTR up again", |window| level(window) == Some(true));

    window.harness.get_by_label("DTR").click_secondary();
    window.step_until("the menu offers the driver", |window| {
        window.shows(&rust_i18n::t!("line_control.driver"))
    });
    window.harness.key_press(egui::Key::ArrowUp);
    window.harness.key_press(egui::Key::Enter);
    window.step_until("DTR given to the driver", |window| {
        held(window) == zyterm::line::LineHold::Auto
    });
    window.step_until("DTR on the level of the open", |window| {
        level(window) == Some(false)
    });
}

/// A notification is headed with the port of the window and nothing else, so
/// the desktop tells two windows apart; what was said as a heading opens the
/// body. With nothing connected it is headed with the program.
#[test]
fn a_notification_names_the_port() {
    let mut window = window();
    let app = window.harness.state_mut();
    let path = app.session.port_path().expect("a port").to_string();

    assert_eq!(
        app.notification("built", "in 3 s"),
        (path.clone(), "built\nin 3 s".to_string())
    );
    assert_eq!(app.notification(" ", "built"), (path, "built".to_string()));

    app.session.disconnect();
    assert_eq!(
        app.notification("built", ""),
        (crate::WINDOW_TITLE.to_string(), "built".to_string())
    );
}

#[test]
fn long_source_lists_group_only_when_types_differ() {
    let mut w = window();
    let app = w.harness.state_mut();
    app.ports = (0..24)
        .map(|i| lilygo(&format!("/dev/ttyACM{i}"), "UART"))
        .collect();
    app.consoles.clear();
    app.menu.open(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    assert!(w.shows("/dev/ttyACM0"));
    let app = w.harness.state_mut();
    let mut console = crate::consoles::default_console();
    console.program = "/usr/bin/sh".into();
    app.consoles.push(console);
    app.menu.refill(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    assert!(!w.shows("/dev/ttyACM0"));
    assert!(w.harness.state().menu.holds("sources.ports"));
    assert!(w.harness.state().menu.holds("sources.consoles"));
    if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
        w.harness
            .render()
            .unwrap()
            .save(std::path::Path::new(&dir).join("source-groups.png"))
            .unwrap();
    }
    w.harness.key_press(egui::Key::ArrowDown);
    w.harness.run_steps(2);
    w.harness.key_press(egui::Key::Enter);
    w.harness.run_steps(3);
    assert_eq!(w.harness.state().menu.level(), ["sources.ports"]);
    assert!(w.shows("/dev/ttyACM0"));
    w.harness.key_press(egui::Key::Escape);
    w.harness.run_steps(2);
    assert!(w.harness.state().menu.level().is_empty());
}

#[test]
fn empty_sources_offer_a_rescan() {
    let mut w = window();
    let app = w.harness.state_mut();
    app.ports.clear();
    app.consoles.clear();
    app.menu.open(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    let console = crate::consoles::default_console();
    crate::consoles::save(&w.harness.state().store, &console).unwrap();
    w.harness.get_by_label(&rust_i18n::t!("exec.empty")).click();
    w.harness.run_steps(3);
    assert!(
        w.harness
            .state()
            .menu
            .holds(&format!("source:{}", console.key()))
    );
    assert!(!w.harness.state().menu.holds("sources.refresh"));
}

#[test]
fn source_groups_follow_font_size_and_scale() {
    let mut w = window();
    let ctx = w.harness.ctx.clone();
    let app = w.harness.state_mut();
    app.ports = (0..7)
        .map(|i| lilygo(&format!("/dev/ttyACM{i}"), "UART"))
        .collect();
    app.consoles = vec![crate::consoles::default_console()];
    app.menu.open(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    assert!(w.shows("/dev/ttyACM0"));
    let app = w.harness.state_mut();
    app.settings.interface_font_size *= 2.0;
    app.apply_interface_size(&ctx);
    w.harness.run_steps(3);
    assert!(w.harness.state().menu.holds("sources.ports"));
    w.harness.set_pixels_per_point(1.5);
    w.harness.run_steps(3);
    assert!(w.harness.state().menu.holds("sources.ports"));
    w.harness.set_size(egui::vec2(1000.0, 1200.0));
    w.harness.run_steps(4);
    assert!(w.shows("/dev/ttyACM0"));
}

#[test]
fn removing_a_selected_port_never_opens_its_neighbor() {
    let mut w = window();
    let app = w.harness.state_mut();
    app.ports = (0..16)
        .map(|i| lilygo(&format!("/dev/ttyACM{i}"), "UART"))
        .collect();
    app.consoles = vec![crate::consoles::default_console()];
    app.menu.open(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    let ports = rust_i18n::t!("ports.group");
    w.harness.get_by_label(&ports).click();
    w.harness.run_steps(3);
    assert!(w.shows("/dev/ttyACM0"));
    let back = format!("‹ {ports}");
    w.harness.get_by_label(&back).hover();
    w.harness.run_steps(3);
    w.harness.get_by_label(&back).click();
    w.harness.run_steps(3);
    assert!(w.harness.state().menu.level().is_empty());
    w.harness
        .get_by_label(&rust_i18n::t!("ports.consoles"))
        .click();
    w.harness.run_steps(3);
    assert_eq!(w.harness.state().menu.level(), ["sources.consoles"]);
    w.harness.event(egui::Event::Text("ttyACM".into()));
    w.harness.run_steps(3);
    assert!(!w.shows("/dev/ttyACM0"));
    w.harness.set_size(egui::vec2(1000.0, 1300.0));
    w.harness.run_steps(3);
    assert!(w.shows("/dev/ttyACM0"));
    assert!(w.shows("/dev/ttyACM1"));
    assert!(w.harness.state().menu.level().is_empty());
    w.harness.key_press(egui::Key::ArrowDown);
    w.harness.run_steps(2);
    assert_eq!(w.harness.state().menu.selected(), Some(0));
    let app = w.harness.state_mut();
    app.ports.remove(0);
    app.menu.refill(crate::ui::connect::items(app)).unwrap();
    w.harness.key_press(egui::Key::Enter);
    w.harness.run_steps(3);
    assert!(w.harness.state().menu.is_open());
    assert!(!w.shows("/dev/ttyACM0"));
    assert!(w.shows("/dev/ttyACM1"));
    assert_eq!(w.harness.state().session.port_path(), Some("/dev/fake"));
}

#[test]
fn resizing_a_source_search_keeps_the_selected_port() {
    let mut w = window();
    let app = w.harness.state_mut();
    app.ports = (0..16)
        .map(|i| lilygo(&format!("/dev/ttyACM{i}"), "UART"))
        .collect();
    let mut console = crate::consoles::default_console();
    console.program = "ttyACM7-console".into();
    app.consoles = vec![console];
    app.menu.open(crate::ui::connect::items(app)).unwrap();
    w.harness.run_steps(3);
    w.harness
        .get_by_label(&rust_i18n::t!("ports.group"))
        .click();
    w.harness.run_steps(3);
    w.harness.event(egui::Event::Text("ttyACM7".into()));
    w.harness.run_steps(3);
    assert!(w.shows("/dev/ttyACM7"));
    assert!(!w.shows("ttyACM7-console"));
    w.harness.set_size(egui::vec2(1000.0, 1300.0));
    w.harness.run_steps(3);
    assert!(w.shows("ttyACM7-console"));
    assert!(!w.shows("/dev/ttyACM0"));
    w.harness.set_size(egui::vec2(1000.0, 640.0));
    w.harness.run_steps(3);
    assert_eq!(w.harness.state().menu.level(), ["sources.ports"]);
    assert!(!w.shows("ttyACM7-console"));
    w.harness.key_press(egui::Key::Enter);
    w.harness.run_steps(3);
    assert_eq!(w.harness.state().session.port_path(), Some("/dev/ttyACM7"));
}
