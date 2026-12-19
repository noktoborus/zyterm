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
    let compile = |source: &Path| {
        assert!(
            Command::new("rustc")
                .args(["--edition=2024", "--crate-type=cdylib", "--crate-name=echo"])
                .arg(source)
                .arg("-o")
                .arg(&library)
                .status()
                .unwrap()
                .success()
        );
    };
    assert!(run("inspect").0);
    assert!(!run("run").0);
    let fake = dir.join("fake.rs");
    fs::write(&fake, "pub fn unrelated() {}").unwrap();
    compile(&fake);
    assert!(!run("run").0);
    compile(Path::new("plugins/echo/lib.rs"));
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
