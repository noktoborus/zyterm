//! Build a Rust test source with the active compiler.
use std::{path::Path, process::Command};

/// Build the library beside its temporary manifest.
pub fn compile(source: &Path, library: &Path) {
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
