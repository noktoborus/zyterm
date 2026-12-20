//! A program can exit while ConPTY still owns the output pipe.

#![cfg(windows)]

use ptry_driver::{PtyConfig, PtySession};
use std::time::{Duration, Instant};

fn cmd(line: &str) -> PtySession {
    let config = PtyConfig {
        program: Some("cmd.exe".into()),
        args: vec!["/d".into(), "/c".into(), line.into()],
        ..PtyConfig::default()
    };
    PtySession::spawn(&config, None).expect("start cmd")
}

#[test]
fn exit_closes_the_console_and_keeps_the_last_line() {
    let session = cmd("echo FINAL>CON & exit 42");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut buffer = Vec::new();
    let mut output = Vec::new();
    while session.is_running() {
        session.read_into(&mut buffer);
        let start = output.len().saturating_sub(3);
        output.extend_from_slice(&buffer);
        if output[start..].windows(4).any(|s| s == b"\x1b[6n") {
            session.write(b"\x1b[1;1R");
        }
        assert!(
            Instant::now() < deadline,
            "the console ends after cmd exits"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(session.exit_code(), Some(42));
    assert!(output.windows(5).any(|s| s == b"FINAL"), "{output:?}");
}

#[test]
fn shutdown_can_stop_a_child_while_the_worker_waits() {
    let session = cmd("pause <CON >CON");
    session.set_read_hold(true);
    let started = Instant::now();
    session.shutdown().expect("stop cmd");
    assert!(started.elapsed() < Duration::from_secs(1));
    while session.exit_code().is_none() {
        assert!(started.elapsed() < Duration::from_secs(5), "cmd exits");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(session.exit_code(), Some(1));
}
