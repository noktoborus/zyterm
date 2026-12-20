//! Native terminal source plugins shared by the application and test runner.
#![deny(missing_docs)]

mod manifest;
pub use manifest::{Field, Manifest, PluginSettings, Profile};
mod native;
pub use native::{Instance, Progress};

#[path = "../plugins/abi.rs"]
pub mod abi;

#[path = "../plugins/serial/serial-driver/src/model/mod.rs"]
pub mod line;
