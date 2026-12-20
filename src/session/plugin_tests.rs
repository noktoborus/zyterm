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
        .connect_plugin(
            &mut app.plugins[0],
            None,
            name,
            None,
            egui::Context::default(),
        )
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
    m["types"][0]["general"] = serde_json::json!([
        {"key":"limit","type":"integer","default":5,"label":{"en":"Limit","ru":"Предел"}}
    ]);
    m["types"][0]["profile"] = serde_json::json!([
        {"key":"baud","type":"integer","default":9600,"label":{"en":"Speed","ru":"Скорость"}}
    ]);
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
    w.step_until("target form", |w| w.shows(&rust_i18n::t!("ask.connect")));
    w.harness.run_steps(3);
    w.harness
        .get_by_label(&rust_i18n::t!("ask.connect"))
        .click();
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

#[test]
#[cfg(unix)]
fn console_plugin_keeps_the_last_bytes_and_status() {
    use crate::plugins::Connection;
    use crate::screen::Wire;
    use std::{
        sync::{Arc, mpsc},
        time::Duration,
    };
    let (wake, events) = mpsc::channel();
    let args = serde_json::json!({
        "program":"sh","args":["-c","stty -echo; printf R; read line; stty size; printf '%s' \"$TEST:$line\"; exit 17"],
        "environment":[["TEST","value"]],"columns":80,"rows":24
    });
    let console = Connection::console(
        args,
        1,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    )
    .unwrap();
    let mut block = Vec::new();
    let mut data = Vec::new();
    let timeout = Duration::from_secs(5);
    events.recv_timeout(timeout).unwrap();
    console.read_into(&mut block);
    assert_eq!(block, b"R");
    console.hold(true);
    let (reply, ack) = mpsc::channel();
    console.resize(98, 32, (8, 16), Some(reply)).unwrap();
    assert!(ack.recv_timeout(timeout).unwrap());
    console.write(b"ok\n");
    assert_eq!(console.waiting(), 0);
    console.hold(false);
    while console.is_running() {
        events.recv_timeout(timeout).unwrap();
        console.read_into(&mut block);
        assert!(block.len() <= 1);
        data.extend_from_slice(&block);
    }
    assert_eq!(data, b"32 98\r\nvalue:ok");
    assert_eq!(console.exit_code(), Some(17));
    console.shutdown();
}

#[test]
#[cfg(unix)]
fn failed_console_keeps_the_current_source() {
    let mut w = window();
    let session = &mut w.harness.state_mut().session;
    let console = crate::consoles::Console {
        program: "/no-such-zyterm-program".into(),
        ..crate::consoles::default_console()
    };
    assert_eq!(
        session.connect_console(&console).unwrap_err().message_key(),
        "error.pty.spawn"
    );
    assert!(session.is_serial());
}

#[test]
#[cfg(target_os = "linux")]
fn closing_a_held_console_reaps_the_child() {
    use crate::plugins::Connection;
    use crate::screen::Wire;
    use std::{
        sync::{Arc, mpsc},
        time::Duration,
    };
    let (wake, events) = mpsc::channel();
    let console = Connection::console(
        serde_json::json!({
            "program":"sh","args":["-c","echo $$; exec sleep 60"],"columns":80,"rows":24
        }),
        0,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    )
    .unwrap();
    let mut pid = Vec::new();
    let mut block = Vec::new();
    while !pid.ends_with(b"\n") {
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        console.read_into(&mut block);
        pid.extend_from_slice(&block);
    }
    let child = Path::new("/proc").join(std::str::from_utf8(&pid).unwrap().trim());
    assert!(child.exists());
    console.hold(true);
    console.shutdown();
    assert!(!child.exists());
}

#[test]
#[cfg(target_os = "linux")]
fn serial_library_drives_the_window_through_a_pty() {
    use std::{
        io::{Read, Write},
        time::Duration,
    };
    let mut w = window();
    let pair = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize::default())
        .unwrap();
    let path = pair
        .master
        .tty_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut reader = pair.master.try_clone_reader().unwrap();
    let mut writer = pair.master.take_writer().unwrap();
    let session = &mut w.harness.state_mut().session;
    session
        .connect_serial(
            zyterm::line::PortId::Path(path.clone()),
            path,
            Default::default(),
            Default::default(),
        )
        .unwrap();
    w.step_until("serial plugin connected", |w| {
        w.harness.state().session.state() == super::ConnectionState::Connected
    });
    writer.write_all(b"serial-ready").unwrap();
    w.step_until("serial bytes on screen", |w| {
        let page = w.harness.state().session.content();
        "serial-ready"
            .chars()
            .enumerate()
            .all(|(i, c)| page.cell(i, 0).is_some_and(|cell| cell.ch == c))
    });
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = [0; 4];
        reader.read_exact(&mut bytes).unwrap();
        let _ = send.send(bytes);
    });
    w.harness.event(egui::Event::Text("send".into()));
    w.harness.run_steps(3);
    assert_eq!(recv.recv_timeout(Duration::from_secs(5)).unwrap(), *b"send");
    w.harness.state_mut().session.disconnect();
}

#[test]
#[cfg(unix)]
fn console_library_accepts_keyboard_input_in_the_window() {
    let mut w = window();
    w.harness
        .state_mut()
        .session
        .connect_console(&crate::consoles::Console {
            program: "sh".into(),
            args: vec![
                "-c".into(),
                "stty -echo; printf R; read word; printf %s \"$word\"; read next".into(),
            ],
            ..crate::consoles::default_console()
        })
        .unwrap();
    w.step_until("shell ready", |w| {
        w.harness
            .state()
            .session
            .content()
            .cell(0, 0)
            .is_some_and(|cell| cell.ch == 'R')
    });
    w.harness.event(egui::Event::Text("hello".into()));
    w.harness.key_press(egui::Key::Enter);
    w.step_until("command reply", |w| {
        let page = w.harness.state().session.content();
        "Rhello"
            .chars()
            .enumerate()
            .all(|(i, c)| page.cell(i, 0).is_some_and(|cell| cell.ch == c))
    });
    w.harness.state_mut().session.disconnect();
}

#[test]
fn edit_and_reset_plugin_settings_without_loading_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    let mut m: serde_json::Value =
        serde_json::from_str(include_str!("../../plugins/echo/plugin.json")).unwrap();
    m["types"][0]["general"] = serde_json::json!([
        {"key":"flag","type":"bool","default":false,"label":{"en":"Echo input","ru":"Echo input"}},
        {"key":"speed","type":"integer","min":1,"max":10,"default":4,"label":{"en":"Echo speed","ru":"Echo speed"}},
        {"key":"text","type":"string","label":{"en":"Echo text","ru":"Echo text"}}
    ]);
    std::fs::write(&path, m.to_string()).unwrap();
    let mut w = window();
    let app = w.harness.state_mut();
    app.settings.plugins.insert("echo".into(), path);
    app.plugins = crate::plugins::targets(&app.settings);
    app.show_view(crate::app::MainView::Settings);
    w.harness.run_steps(3);
    w.harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Echo input")
        .click();
    w.harness.run_steps(3);
    assert_eq!(
        w.harness.state().settings.plugin_settings["echo"].types["echo"]["flag"],
        true
    );
    if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
        w.harness
            .render()
            .unwrap()
            .save(Path::new(&dir).join("plugin-settings.png"))
            .unwrap();
    }
    w.harness
        .get_by_label(&rust_i18n::t!("settings.plugin_inherit"))
        .click();
    w.harness.run_steps(3);
    assert!(!w.harness.state().settings.plugin_settings["echo"].types["echo"].contains_key("flag"));

    w.harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Echo text")
        .click();
    w.harness.run_steps(2);
    w.harness.event(egui::Event::Text("sample".into()));
    w.harness.run_steps(3);
    assert_eq!(
        w.harness.state().settings.plugin_settings["echo"].types["echo"]["text"],
        "sample"
    );
}

#[test]
fn edit_plugin_collections_and_revoke_an_offline_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    let mut m: serde_json::Value =
        serde_json::from_str(include_str!("../../plugins/echo/plugin.json")).unwrap();
    m["types"][0]["general"] = serde_json::json!([
        {"key":"args","type":"strings","default":["one","two"],"label":{"en":"Args","ru":"Args"}},
        {"key":"env","type":"map","default":{"TERM":"xterm"},"label":{"en":"Env","ru":"Env"}},
        {"key":"ids","type":"target_set","default":["gone"],"label":{"en":"Devices","ru":"Devices"}}
    ]);
    std::fs::write(&path, m.to_string()).unwrap();
    let mut w = window();
    let app = w.harness.state_mut();
    app.settings.plugins.insert("echo".into(), path);
    app.plugins = crate::plugins::targets(&app.settings);
    app.plugins[0].choices.insert("live".into(), "Radio".into());
    app.show_view(crate::app::MainView::Settings);
    w.harness.run_steps(4);
    if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
        w.harness
            .render()
            .unwrap()
            .save(Path::new(&dir).join("plugin-collections.png"))
            .unwrap();
    }
    for label in [
        format!("{} Args 2", rust_i18n::t!("settings.plugin_up")),
        format!("{} Env TERM", rust_i18n::t!("settings.remove")),
        "gone".into(),
        "Radio (live)".into(),
    ] {
        w.harness.get_by_label(&label).click();
        w.harness.run_steps(4);
    }
    let key = format!("{} Env", rust_i18n::t!("settings.plugin_key"));
    w.harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, &key)
        .click();
    w.harness.run_steps(2);
    w.harness.event(egui::Event::Text("LANG".into()));
    w.harness.run_steps(3);
    w.harness
        .get_by_label(&format!("{} Env", rust_i18n::t!("settings.font_add")))
        .click();
    w.harness.run_steps(3);
    let values = &w.harness.state().settings.plugin_settings["echo"].types["echo"];
    assert_eq!(values["args"], serde_json::json!(["two", "one"]));
    assert_eq!(values["ids"], serde_json::json!(["live"]));
    assert_eq!(values["env"], serde_json::json!({"LANG":""}));
}

#[test]
fn profiles_keep_answers_separate_and_cancel_preserves_the_line() {
    use egui_kittest::kittest::NodeT;
    use rust_i18n::t;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    let mut m: serde_json::Value =
        serde_json::from_str(include_str!("../../plugins/echo/plugin.json")).unwrap();
    m["types"][0]["profile"] = serde_json::json!([
        {"key":"user","type":"string","label":{"en":"Login","ru":"Login"}},
        {"key":"pin","type":"string","sensitive":true,"label":{"en":"PIN","ru":"PIN"}}
    ]);
    std::fs::write(&path, m.to_string()).unwrap();
    build_plugin::compile(
        Path::new("plugins/echo/lib.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let mut w = window();
    let app = w.harness.state_mut();
    app.settings.plugins.insert("echo".into(), path);
    app.plugins = crate::plugins::targets(&app.settings);
    let name = app.plugins[0].name(app.settings.locale.code()).to_owned();
    let settings = app
        .settings
        .plugin_settings
        .entry("echo".into())
        .or_default();
    for (profile, user) in [("First", "a"), ("Second", "b")] {
        settings.profiles.insert(
            profile.into(),
            zyterm::Profile {
                kind: "echo".into(),
                target: None,
                name: profile.into(),
                values: serde_json::from_value(serde_json::json!({"user":user})).unwrap(),
            },
        );
    }
    let before = settings.clone();
    app.open_source_menu();
    w.step_until("echo", |w| w.shows(&name));
    for (profile, user) in [("First", "a"), ("Second", "b")] {
        w.harness.get_by_label(&name).click();
        w.step_until("profiles", |w| w.shows(profile));
        w.harness.run_steps(3);
        w.harness.get_by_label(profile).click();
        w.harness.run_steps(3);
        let login = w
            .harness
            .get_by_role_and_label(egui::accesskit::Role::TextInput, "Login");
        assert_eq!(login.accesskit_node().value().as_deref(), Some(user));
        login.click();
        w.harness.run_steps(2);
        w.harness.key_press(egui::Key::End);
        w.harness.run_steps(2);
        w.harness.event(egui::Event::Text("x".into()));
        w.harness.run_steps(2);
        w.harness
            .get_by_role_and_label(egui::accesskit::Role::PasswordInput, "PIN")
            .click();
        w.harness.run_steps(2);
        w.harness.event(egui::Event::Text("1234".into()));
        w.harness.run_steps(3);
        if profile == "First" {
            w.harness.key_press(egui::Key::Escape);
            w.step_until("back to menu", |w| {
                w.harness.state().menu.is_open() && w.shows(&name)
            });
            assert!(w.harness.state().session.is_serial());
            assert_eq!(w.harness.state().settings.plugin_settings["echo"], before);
        } else {
            if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
                w.harness
                    .render()
                    .unwrap()
                    .save(Path::new(&dir).join("plugin-profile.png"))
                    .unwrap();
            }
            w.harness.get_by_label(&t!("ask.connect")).click();
            w.step_until("profile opened", |w| {
                w.harness.state().session.source_shown() == Some(&name)
            });
            let saved = w
                .harness
                .state()
                .store
                .load::<crate::config::Settings>(crate::config::SETTINGS_FILE)
                .unwrap()
                .unwrap();
            let profiles = &saved.plugin_settings["echo"].profiles;
            assert_eq!(profiles["First"], before.profiles["First"]);
            assert_eq!(
                profiles["Second"].values,
                serde_json::from_value::<serde_json::Map<String, serde_json::Value>>(
                    serde_json::json!({"user":"bx"})
                )
                .unwrap()
            );
        }
    }
}

#[test]
fn live_plugin_choices_cancel_and_reuse_the_prepared_worker() {
    use rust_i18n::t;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.json");
    std::fs::copy("tests/data/prepare.json", &path).unwrap();
    build_plugin::compile(
        Path::new("tests/data/prepare.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let mut w = window();
    let app = w.harness.state_mut();
    app.settings.plugins.insert("echo".into(), path);
    app.settings
        .plugin_settings
        .entry("echo".into())
        .or_default()
        .general
        .insert("slow".into(), true.into());
    app.plugins = crate::plugins::targets(&app.settings);
    let name = app.plugins[0].name(app.settings.locale.code()).to_owned();
    app.open_source_menu();
    for slow in [true, false] {
        w.step_until("source menu", |w| w.shows(&name));
        w.harness.run_steps(3);
        w.harness.get_by_label(&name).click();
        w.step_until("prepare button", |w| w.shows(&t!("plugin.prepare")));
        w.harness.run_steps(3);
        w.harness.get_by_label(&t!("plugin.prepare")).click();
        if slow {
            w.step_until("waiting for preparation", |w| {
                w.shows(&t!("plugin.preparing"))
            });
            w.harness.key_press(egui::Key::Escape);
            w.step_until("source menu after cancel", |w| {
                w.harness.state().menu.is_open()
            });
            let app = w.harness.state_mut();
            assert!(app.session.is_serial());
            app.settings
                .plugin_settings
                .get_mut("echo")
                .unwrap()
                .general
                .clear();
            app.plugins[0].configure(&app.settings);
        }
    }
    w.step_until("live choices", |w| w.shows("Alpha") && w.shows("Beta"));
    w.harness.run_steps(3);
    w.harness.get_by_label("Beta").click();
    w.harness.run_steps(3);
    if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
        w.harness
            .render()
            .unwrap()
            .save(Path::new(&dir).join("plugin-live.png"))
            .unwrap();
    }
    w.harness.get_by_label(&t!("plugin.answer")).click();
    w.step_until("ready for confirmation", |w| w.shows(&t!("plugin.ready")));
    assert!(w.harness.state().session.is_serial());
    w.harness.run_steps(3);
    w.harness.get_by_label(&t!("ask.connect")).click();
    w.step_until("prepared worker opened", |w| {
        w.harness.state().session.source_shown() == Some(&name)
    });
    assert!(
        w.harness.state().settings.plugin_settings["echo"]
            .profiles
            .is_empty()
    );
}
