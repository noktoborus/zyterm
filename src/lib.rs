//! Native terminal source plugins shared by the application and test runner.
#![deny(missing_docs)]

mod manifest;
pub use manifest::Manifest;
mod native;
pub use native::{Instance, Progress};

#[path = "../plugins/abi.rs"]
pub mod abi;

#[cfg(not(feature = "external-console"))]
#[path = "../plugins/console/source.rs"]
mod console;
