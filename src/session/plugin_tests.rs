//! Exercise a trusted source through the window and both owners of the line.
use crate::ui::window_tests::window;
use egui_kittest::kittest::Queryable;
use std::path::Path;
use zyt_script::Line as _;
#[path = "../../tests/data/build_plugin.rs"]
mod build_plugin;

#[test]
fn echo_from_menu_through_script_and_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    std::fs::copy("plugins/echo/plugin.json", &path).unwrap();
    let mut w = window();
    let app = w.harness.state_mut();
    assert!(app.plugins.is_empty());
    app.settings.plugins.insert("echo".into(), path);
    app.plugins = crate::plugins::targets(&app.settings);
    let name = app.plugins[0].name(app.settings.locale.code()).to_owned();
    app.open_source_menu();
    w.step_until("echo in the menu without a library", |w| w.shows(&name));
    if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
        w.harness.run_steps(3);
        w.harness
            .render()
            .unwrap()
            .save(Path::new(&dir).join("plugins.png"))
            .unwrap();
    }
    w.harness.get_by_label(&name).click();
    w.step_until("missing library reported", |w| {
        w.harness
            .state()
            .last_notice
            .as_ref()
            .is_some_and(|text| text.contains(&*rust_i18n::t!("error.plugin")))
            && w.shows(&name)
    });
    assert!(w.harness.state().session.is_serial());
    build_plugin::compile(
        Path::new("plugins/echo/lib.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    w.harness.get_by_label(&name).click();
    w.step_until("plugin connected", |w| {
        let session = &w.harness.state().session;
        session.source_shown() == Some(&name)
            && session.state() == super::ConnectionState::Connected
    });
    let session = &mut w.harness.state_mut().session;
    session.set_read_buffer(Some(2));
    session.set_read_hold(true).unwrap();
    let script = session
        .link
        .run(true, std::sync::Arc::new(|_, _| false), None);
    script.write(&[0, 255, 42]);
    assert_eq!(script.pending_output(), 3);
    session.set_read_hold(false).unwrap();
    w.step_until("full RX", |_| script.waiting() == 2);
    let mut bytes = Vec::new();
    script.read(&mut bytes);
    assert_eq!(bytes, [0, 255]);
    w.step_until("remaining byte", |_| script.waiting() == 1);
    script.read(&mut bytes);
    assert_eq!(bytes, [42]);
    script.close();
    w.harness.event(egui::Event::Text("wire".into()));
    w.step_until("terminal echo", |w| {
        let page = w.harness.state().session.content();
        "wire"
            .chars()
            .enumerate()
            .all(|(i, c)| page.cell(i, 0).is_some_and(|cell| cell.ch == c))
    });
    let session = &mut w.harness.state_mut().session;
    assert_eq!(session.link.counters().bytes_in, 7);
    assert_eq!(session.link.counters().bytes_out, 7);
    drop(session.leave());
    let app = w.harness.state_mut();
    app.session
        .connect_plugin(&mut app.plugins[0], None, name, egui::Context::default())
        .unwrap();
    w.step_until("reopened", |w| {
        w.harness.state().session.state() == super::ConnectionState::Connected
    });
    let session = &mut w.harness.state_mut().session;
    session.disconnect();
    assert!(!session.has_source());
}

#[test]
fn discovery_preserves_selection_and_cancels_on_close() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    let mut m: serde_json::Value =
        serde_json::from_str(include_str!("../../plugins/echo/plugin.json")).unwrap();
    m["types"][0]["capabilities"] = serde_json::json!(["discover"]);
    std::fs::write(&path, m.to_string()).unwrap();
    build_plugin::compile(
        Path::new("tests/data/worker.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let mut w = window();
    let app = w.harness.state_mut();
    app.settings.plugins.insert("echo".into(), path);
    app.plugins = crate::plugins::targets(&app.settings);
    app.open_source_menu();
    w.step_until("both targets", |w| w.shows("Alpha") && w.shows("Beta"));
    let app = w.harness.state_mut();
    app.menu
        .open_at(crate::ui::connect::items(app), "plugin:echo:a:1")
        .unwrap();
    app.plugins[0].refresh(&egui::Context::default());
    w.step_until("reordered targets", |w| {
        w.harness.state().plugins[0]
            .rows
            .as_ref()
            .unwrap()
            .first()
            .is_some_and(|r| r.id == "b")
    });
    w.harness.key_press(egui::Key::Enter);
    w.step_until("Alpha connected", |w| {
        w.harness
            .state()
            .session
            .source_shown()
            .is_some_and(|name| name == "Alpha")
    });
    let app = w.harness.state_mut();
    let script = app
        .session
        .link
        .run(true, std::sync::Arc::new(|_, _| false), None);
    app.open_source_menu();
    w.step_until("active scan", |_| script.waiting() == 1);
    w.harness.key_press(egui::Key::Escape);
    w.step_until("closed", |w| !w.harness.state().menu.is_open());
    w.harness.state_mut().open_source_menu();
    w.step_until("fresh results after cancellation", |w| {
        w.shows("Beta") && w.harness.state().session.source_shown() == Some("Alpha")
    });
    script.close();
}
