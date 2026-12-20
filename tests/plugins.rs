//! Exercise the real plugin loader in the runner process.

#[path = "data/build_plugin.rs"]
mod build_plugin;
use build_plugin::compile;
use std::{fs, path::Path, process::Command};

#[test]
fn echo_and_failures() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let manifest = dir.join("plugin.json");
    let case = dir.join("case.json");
    let library = dir.join(libloading::library_filename("echo"));
    fs::copy("plugins/echo/plugin.json", &manifest).unwrap();
    fs::copy("plugins/echo/scenario.json", &case).unwrap();
    let run = |op: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_zyt-plugin-test"));
        cmd.arg(op).arg(&manifest);
        if op == "run" {
            cmd.arg(&case);
        }
        let out = cmd.output().unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    assert!(run("inspect").0);
    assert!(!run("run").0);
    let fake = dir.join("fake.rs");
    fs::write(&fake, "pub fn unrelated() {}").unwrap();
    compile(&fake, &library);
    assert!(!run("run").0);
    compile(Path::new("plugins/echo/lib.rs"), &library);
    for op in ["run", "bench"] {
        let (ok, err) = run(op);
        assert!(ok, "{err}");
    }
    let bytes: Vec<_> = (0..=255).collect();
    let mut scenario = serde_json::json!({"source":"echo","steps":[
        {"command":{"op":"open","expect":"ok"}},
        {"limit":13},
        {"transfer":{"tx":bytes,"rx":bytes}}
    ]});
    fs::write(&case, scenario.to_string()).unwrap();
    assert!(run("run").0);
    scenario["steps"][2]["transfer"]["rx"][0] = serde_json::json!(1);
    fs::write(&case, scenario.to_string()).unwrap();
    assert!(run("run").1.contains("RX mismatch"));
}

#[test]
fn wake_discard_close_and_stop_with_pending_io() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("plugin.json");
    fs::copy("plugins/echo/plugin.json", &manifest).unwrap();
    compile(
        Path::new("tests/data/worker.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let case = dir.path().join("case.json");
    let scenario = serde_json::json!({"source":"echo","steps":[
        {"command":{"op":"open","expect":"ok"}},
        {"hold":true},
        {"transfer":{"tx":[1],"rx":[]}},
        {"command":{"op":"discard_tx","expect":"ok"}},
        {"hold":false},
        {"transfer":{"tx":[2],"rx":[2]}},
        {"hold":true},
        {"transfer":{"tx":[3],"rx":[]}},
        {"command":{"op":"close","expect":"ok"}},
        {"command":{"op":"open","expect":"ok"}},
        {"hold":false},
        {"transfer":{"tx":[4],"rx":[4]}},
        {"hold":true},
        {"transfer":{"tx":[5],"rx":[]}}
    ]});
    fs::write(&case, scenario.to_string()).unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_zyt-plugin-test"))
            .arg("run")
            .arg(manifest)
            .arg(case)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn prepare_answer_and_open() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("plugin.json");
    fs::copy("tests/data/prepare.json", &manifest).unwrap();
    compile(
        Path::new("tests/data/prepare.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let case = dir.path().join("case.json");
    let mut scenario = serde_json::json!({"source":"echo","steps":[
        {"command":{"op":"prepare","expect":[{"event":"form","body":{"fields":[
            {"key":"service","choices":[{"id":"a","label":"Alpha"},{"id":"b","label":"Beta"}]}
        ]}}]}},
        {"command":{"op":"answer","args":{"request":1,"values":{"service":"b"}},"expect":[
            {"event":"ok"},
            {"event":"ok","id":1,"body":{"prepared":"p-7"}}
        ]}},
        {"command":{"op":"open","args":{"prepared":"p-7"},"expect":"ok"}},
        {"transfer":{"tx":[1],"rx":[1]}},
        {"command":{"op":"close","expect":[{"event":"ok","body":{}}]}},
        {"command":{"op":"prepare","expect":"form"}},
        {"command":{"op":"cancel","args":{"request":5},"expect":[
            {"event":"ok","id":5,"body":{"prepared":"p-7"}},
            {"event":"ok"}
        ]}}
    ]});
    let run = |scenario: &serde_json::Value| {
        fs::write(&case, scenario.to_string()).unwrap();
        Command::new(env!("CARGO_BIN_EXE_zyt-plugin-test"))
            .arg("run")
            .arg(&manifest)
            .arg(&case)
            .output()
            .unwrap()
    };
    let out = run(&scenario);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let expected = scenario["steps"][1]["command"]["expect"]
        .as_array_mut()
        .unwrap();
    expected.swap(0, 1);
    let out = run(&scenario);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("expected event ok for request 1, got ok for request 2")
    );

    let expected = scenario["steps"][1]["command"]["expect"]
        .as_array_mut()
        .unwrap();
    expected.swap(0, 1);
    expected[1]["body"] = serde_json::Value::Null;
    let out = run(&scenario);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unexpected body for event ok"));
}
