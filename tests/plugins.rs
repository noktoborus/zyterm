//! Exercise the real plugin loader in the runner process.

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

fn compile(source: &Path, library: &Path) {
    assert!(
        Command::new("rustc")
            .args(["--edition=2024", "--crate-type=cdylib", "--crate-name=echo"])
            .arg(source)
            .arg("-o")
            .arg(library)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn wake_during_open_survives_until_wait() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("plugin.json");
    fs::copy("plugins/echo/plugin.json", &manifest).unwrap();
    compile(
        Path::new("tests/data/worker.rs"),
        &dir.path().join(libloading::library_filename("echo")),
    );
    let case = dir.path().join("case.json");
    fs::write(
        &case,
        r#"{"source":"echo","steps":[{"command":{"op":"open","expect":"ok"}}]}"#,
    )
    .unwrap();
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
