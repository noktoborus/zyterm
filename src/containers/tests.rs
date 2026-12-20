//! Local engines with real HTTP upgrades and no daemon.
use super::*;
use crate::screen::Wire;
use crate::ui::window_tests::window;
use std::time::Duration;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    thread,
    time::Instant,
};

struct Server {
    _dir: tempfile::TempDir,
    listener: UnixListener,
    path: String,
}

fn wait(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(2));
    }
}

impl Server {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("api").to_str().unwrap().to_string();
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        Self {
            _dir: dir,
            path,
            listener,
        }
    }

    fn request(&self, expected: &str) -> (UnixStream, String) {
        let mut connection = None;
        wait(|| {
            connection = self.listener.accept().ok();
            connection.is_some()
        });
        let socket = connection.unwrap().0;
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut reader = BufReader::new(&socket);
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut header).unwrap() > 0)
        }
        assert!(header.starts_with(expected), "{header}");
        let len = header
            .to_lowercase()
            .lines()
            .find_map(|s| {
                s.strip_prefix("content-length: ")
                    .map(|s| s.parse().unwrap())
            })
            .unwrap_or(0);
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        (
            socket,
            format!("{header}{}", String::from_utf8(body).unwrap()),
        )
    }

    fn reply(&self, expected: &str, body: &str) -> String {
        let (mut socket, request) = self.request(expected);
        write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len()).unwrap();
        for part in body.as_bytes().chunks(7) {
            socket.write_all(part).unwrap()
        }
        request
    }

    fn version(&self) {
        self.reply("GET /version", r#"{"ApiVersion":"1.44"}"#);
    }
    fn list(&self) {
        let req=self.reply("GET /v1.44/containers/json",r#"[{"Id":"abc","Names":["/shared"],"State":"running"},{"Id":"bad","Names":["/hidden"],"State":"paused","Status":"running"},{"Id":"old","State":"restarting"},{"Id":"gone","State":"exited"},{"Id":"missing"},{"Id":"unknown","State":"future"}]"#);
        assert!(req.contains("running") && req.contains("status"));
    }

    fn stream(&self) -> UnixStream {
        let req = self.reply("POST /v1.44/containers/abc/exec", r#"{"Id":"job"}"#);
        for key in ["Tty", "AttachStdin", "AttachStdout", "AttachStderr"] {
            assert!(req.contains(&format!("\"{key}\":true")), "{req}")
        }
        let (mut socket, req) = self.request("POST /v1.44/exec/job/start");
        assert!(req.contains("\"Tty\":true"));
        socket
            .write_all(
                b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n",
            )
            .unwrap();
        socket
    }

    fn session(&self) -> Arc<Connection> {
        let mut discovery = Discovery(vec![Engine::new("Docker", self.path.clone())]);
        discovery.refresh(&egui::Context::default());
        self.version();
        self.list();
        wait(|| discovery.update());
        let target = discovery.entries().next().unwrap();
        discovery.close();
        target
            .worker
            .open(
                Some(serde_json::json!({"target":target.id,"cmd":["sh"],"columns":80,"rows":24})),
                4,
                Arc::new(|| {}),
            )
            .unwrap();
        target.worker
    }
}

#[test]
fn hold_is_local_and_resize_keeps_the_last_grid() {
    let a = Server::new();
    let b = Server::new();
    let one = a.session();
    let two = b.session();
    one.hold(true);
    let mut first = a.stream();
    let mut second = b.stream();
    let (mut resize, request) = a.request("POST /v1.44/exec/job/resize");
    assert!(request.contains("w=80") && request.contains("h=24"));
    one.resize(103, 37, (0, 0), None).unwrap();
    resize
        .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
        .unwrap();
    let request = a.reply("POST /v1.44/exec/job/resize", "");
    assert!(request.contains("w=103") && request.contains("h=37"));
    b.reply("POST /v1.44/exec/job/resize", "");
    first.write_all(b"abcdlast").unwrap();
    second.write_all(b"live").unwrap();
    wait(|| two.waiting() == 4);
    assert_eq!(one.waiting(), 0);
    one.hold(false);
    wait(|| one.buffer() == (4, true));

    two.write(&[26, 81]);
    let mut bytes = [0; 2];
    second.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, [26, 81]);
    let mut data = Vec::new();
    one.read_into(&mut data);
    assert_eq!(data, b"abcd");
    drop(first);
    wait(|| one.waiting() == 4);
    one.limit(8);
    a.reply(
        "GET /v1.44/exec/job/json",
        r#"{"ExitCode":42,"Running":false}"#,
    );
    assert!(one.end().is_none());
    one.read_into(&mut data);
    assert_eq!(data, b"last");
    wait(|| one.end().is_some_and(|r| r.is_ok()));
    assert_eq!(one.exit_code(), Some(42));
    two.read_into(&mut data);
    assert_eq!(data, b"live");
    drop(second);
    b.reply(
        "GET /v1.44/exec/job/json",
        r#"{"Running":true,"ExitCode":0}"#,
    );
    wait(|| two.end().is_some_and(|r| r.is_ok()));
    assert_eq!(two.exit_code(), None);
}

#[test]
fn keyboard_selects_the_engine_and_asks_for_command() {
    for selected in ["Docker", "Podman"] {
        let mut w = window();
        let a = Server::new();
        let b = Server::new();
        let app = w.harness.state_mut();
        app.containers = Discovery(vec![
            Engine::new("Docker", a.path.clone()),
            Engine::new("Podman", b.path.clone()),
        ]);
        app.open_source_menu();
        w.harness.run_steps(2);
        a.version();
        a.list();
        w.step_until("fast engine", |w| w.shows("shared"));
        b.version();
        b.list();
        w.step_until("both engines", |w| {
            w.harness.state().containers.entries().count() == 2
        });
        let app = w.harness.state_mut();
        let items = crate::ui::connect::items(app);
        if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
            w.harness
                .render()
                .unwrap()
                .save(std::path::Path::new(&dir).join("container-menu.png"))
                .unwrap();
        }
        let steps = items.len() - usize::from(selected == "Docker");
        for _ in 0..steps {
            w.harness.key_press(egui::Key::ArrowDown);
            w.harness.run_steps(2);
        }
        w.harness.key_press(egui::Key::Enter);
        w.harness.run_steps(3);
        if let Ok(dir) = std::env::var("ZYTERM_SHOT_DIR") {
            w.harness
                .render()
                .unwrap()
                .save(std::path::Path::new(&dir).join("container-form.png"))
                .unwrap();
        }
        assert_eq!(
            w.harness.state().ui.ask.as_ref().unwrap().values,
            [("command".to_string(), String::new())]
        );
        w.harness
            .event(egui::Event::Text("echo 'two words'".into()));
        w.harness.run_steps(2);
        for _ in 0..2 {
            w.harness.key_press(egui::Key::Enter);
            w.harness.run_steps(2);
        }
        let server = if selected == "Docker" { &a } else { &b };
        let (mut socket, req) = server.request("POST /v1.44/containers/abc/exec");
        assert!(req.contains(r#""Cmd":["echo","two words"]"#), "{req}");
        socket
            .write_all(b"HTTP/1.1 409 Conflict\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        w.step_until("refreshed menu", |w| w.harness.state().menu.is_open());
        w.harness.run_steps(2);
        server.version();
        server.reply(
            "GET /v1.44/containers/json",
            r#"[{"Id":"xyz","Names":["/new"],"State":"running"}]"#,
        );
        w.step_until("new container", |w| w.shows("new"));
        assert!(!w.shows("shared"));
    }
}

#[test]
fn refused_connection_and_lost_start_are_not_retried() {
    let server = Server::new();
    let exec = server.session();
    server.reply("POST /v1.44/containers/abc/exec", r#"{"Id":"job"}"#);
    drop(server.request("POST /v1.44/exec/job/start"));
    wait(|| exec.end().is_some_and(|result| result.is_err()));
    assert!(server.listener.accept().is_err());
    drop(server.listener);
    let path = server.path;
    let mut discovery = Discovery(vec![Engine::new("Docker", path)]);
    discovery.refresh(&egui::Context::default());
    wait(|| discovery.update());
    assert_eq!(discovery.entries().count(), 0);
}

#[test]
fn late_podman_reply_keeps_docker_selected_and_both_names_open() {
    use egui_kittest::kittest::Queryable;
    for engine in ["Docker", "Podman"] {
        let mut w = window();
        let docker = Server::new();
        let podman = Server::new();
        let app = w.harness.state_mut();
        app.containers = Discovery(vec![
            Engine::new("Docker", docker.path.clone()),
            Engine::new("Podman", podman.path.clone()),
        ]);
        app.open_source_menu();
        w.harness.run_steps(2);
        docker.version();
        docker.list();
        w.step_until("Docker entry", |w| w.shows("shared"));
        w.harness.key_press(egui::Key::End);
        w.harness.run_steps(2);
        podman.version();
        let mut rows = vec![serde_json::json!({"Id":"abc","Names":["/shared"],"State":"running"})];
        rows.extend((0..16).map(|i| serde_json::json!({"Id":format!("z{i}"),"State":"running"})));
        podman.reply(
            "GET /v1.44/containers/json",
            &serde_json::to_string(&rows).unwrap(),
        );
        w.step_until("Docker submenu", |w| {
            w.harness.state().menu.level() == ["sources.Docker"]
        });
        if engine == "Podman" {
            w.harness.key_press(egui::Key::Escape);
            w.harness.run_steps(3);
            w.harness.get_by_label("Podman").click();
            w.harness.run_steps(3);
            w.harness.get_by_label("shared").click();
        } else {
            w.harness.key_press(egui::Key::Enter);
        }
        w.harness.run_steps(3);
        let ask = w.harness.state().ui.ask.as_ref().unwrap();
        let crate::app::AskSource::Container(target) = &ask.source else {
            panic!("expected a container");
        };
        assert_eq!(target.engine, engine);
        assert_eq!(target.id, "abc");
    }
}
