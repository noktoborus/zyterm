//! Exercise a trusted source in a separate process with a hard time limit.
use clap::Parser;
use serde::Deserialize;
use std::{
    ffi::CString,
    io::{self, Error},
    path::{Path, PathBuf},
    process, thread,
    time::{Duration, Instant},
};
use zyt_bytes::ByteSwap;
use zyterm::{Instance, Manifest};

#[derive(Parser)]
enum Command {
    /// Check a manifest without loading code.
    Inspect { manifest: PathBuf },
    /// Run a JSON scenario against a trusted library.
    Run {
        manifest: PathBuf,
        scenario: PathBuf,
    },
    /// Time binary round trips on the echo source.
    Bench { manifest: PathBuf },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    source: String,
    steps: Vec<Action>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Command {
        op: String,
        args: Option<serde_json::Value>,
        expect: Expected,
    },
    Transfer {
        tx: Vec<u8>,
        rx: Vec<u8>,
    },
    Limit(usize),
    Hold(bool),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Expected {
    Name(String),
    Events(Vec<ExpectedEvent>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedEvent {
    event: String,
    id: Option<u64>,
    #[serde(default, deserialize_with = "expected_body")]
    body: Option<serde_json::Value>,
}

fn expected_body<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(deserializer).map(Some)
}

struct Runner {
    plugin: Instance,
    rx: std::sync::Arc<ByteSwap>,
    spare: Vec<u8>,
    held: bool,
    id: u64,
    session: u64,
}

impl Runner {
    fn new(path: &Path, source: &str) -> io::Result<Self> {
        let rx = ByteSwap::with_size(65536);
        let plugin = unsafe { Instance::load(&Manifest::read(path)?, source, rx.clone())? };
        Ok(Self {
            plugin,
            rx,
            spare: Vec::new(),
            held: false,
            id: 0,
            session: 0,
        })
    }

    fn command(
        &mut self,
        op: &str,
        args: Option<serde_json::Value>,
        expected: &[ExpectedEvent],
    ) -> io::Result<()> {
        if op == "stop" {
            return Err(Error::other("stop belongs to the runner"));
        }
        if expected.is_empty() {
            return Err(Error::other("empty event expectation"));
        }
        let name = CString::new(op)?;
        let args = args.map(|v| CString::new(v.to_string())).transpose()?;
        self.id += 1;
        let mut result = self
            .plugin
            .step(self.id, Some((&name, args.as_deref())), &[], true)?;
        let until = Instant::now() + Duration::from_secs(5);
        let mut events = expected.iter();
        loop {
            for (id, name, body) in result.events {
                let event = events
                    .next()
                    .ok_or_else(|| Error::other(format!("extra event {name} for request {id}")))?;
                let expected_id = event.id.unwrap_or(self.id);
                if id != expected_id || name != event.event {
                    return Err(Error::other(format!(
                        "expected event {} for request {expected_id}, got {name} for request {id}",
                        event.event
                    )));
                }
                if let Some(expected_body) = &event.body
                    && body != *expected_body
                {
                    return Err(Error::other(format!(
                        "unexpected body for event {name} on request {id}"
                    )));
                }
                if id == self.id && name == "ok" {
                    match op {
                        "open" => self.session = self.id,
                        "close" => self.session = 0,
                        _ => (),
                    }
                }
            }
            if events.len() == 0 {
                return Ok(());
            }
            if Instant::now() >= until || !self.plugin.wait(Some(until)) {
                return Err(Error::other("command timeout"));
            }
            result = self.plugin.step(self.session, None, &[], true)?;
        }
    }

    fn transfer(&mut self, mut tx: &[u8], mut expected: &[u8]) -> io::Result<()> {
        if self.session == 0 {
            return Err(Error::other("no open session"));
        }
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let result = self.plugin.step(self.session, None, tx, self.held)?;
            if !result.events.is_empty() {
                return Err(Error::other("unexpected event during transfer"));
            }
            tx = &tx[result.sent..];
            self.rx.take_into(&mut self.spare);
            expected = expected
                .strip_prefix(self.spare.as_slice())
                .ok_or_else(|| Error::other("RX mismatch"))?;
            if tx.is_empty() && expected.is_empty() {
                return Ok(());
            }
            if Instant::now() >= until
                || (result.sent + result.received == 0 && !self.plugin.wait(Some(until)))
            {
                return Err(Error::other("transfer timeout"));
            }
        }
    }

    fn run(&mut self, action: Action) -> io::Result<()> {
        match action {
            Action::Command { op, args, expect } => {
                let events = match expect {
                    Expected::Name(event) => vec![ExpectedEvent {
                        event,
                        id: None,
                        body: None,
                    }],
                    Expected::Events(events) => events,
                };
                self.command(&op, args, &events)?;
            }
            Action::Transfer { tx, rx } => self.transfer(&tx, &rx)?,
            Action::Limit(n) => self.rx.set_size(n),
            Action::Hold(held) => {
                self.held = held;
                self.transfer(&[], &[])?;
            }
        }
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let command = Command::parse();
    if let Command::Inspect { manifest } = command {
        Manifest::read(&manifest)?.inspect();
        return Ok(());
    }
    if std::env::var_os("ZYT_PLUGIN_TEST_CHILD").is_none() {
        let mut child = process::Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .env("ZYT_PLUGIN_TEST_CHILD", "1")
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(Error::other(format!("runner exited with {status}")))
                };
            }
            if Instant::now() >= deadline {
                child.kill()?;
                child.wait()?;
                return Err(Error::other("runner timeout"));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    match command {
        Command::Inspect { .. } => unreachable!(),
        Command::Run { manifest, scenario } => {
            let case: Scenario = serde_json::from_slice(&std::fs::read(scenario)?)?;
            if case.steps.is_empty() {
                return Err(Error::other("empty scenario"));
            }
            let mut runner = Runner::new(&manifest, &case.source)?;
            for (i, action) in case.steps.into_iter().enumerate() {
                runner
                    .run(action)
                    .map_err(|e| Error::other(format!("step {} failed: {e}", i + 1)))?;
            }
        }
        Command::Bench { manifest } => {
            let mut runner = Runner::new(&manifest, "echo")?;
            let ok = [ExpectedEvent {
                event: "ok".to_owned(),
                id: None,
                body: None,
            }];
            runner.command("open", None, &ok)?;
            for size in [1, 64, 4096, 65536] {
                let data: Vec<_> = (0..size).map(|i| i as u8).collect();
                runner.transfer(&data, &data)?;
                let start = Instant::now();
                let count = 4096;
                for _ in 0..count {
                    runner.transfer(&data, &data)?;
                }
                let seconds = start.elapsed().as_secs_f64() / count as f64;
                println!(
                    "{size} B: {:.0} ns/echo, {:.1} MiB/s",
                    seconds * 1e9,
                    size as f64 / seconds / 1048576.
                );
            }
            runner.command("close", None, &ok)?;
        }
    }
    Ok(())
}
