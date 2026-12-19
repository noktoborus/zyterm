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
        .connect_plugin(&app.plugins[0], name, egui::Context::default())
        .unwrap();
    w.step_until("reopened", |w| {
        w.harness.state().session.state() == super::ConnectionState::Connected
    });
    let session = &mut w.harness.state_mut().session;
    session.disconnect();
    assert!(!session.has_source());
}
