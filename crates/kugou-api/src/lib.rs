//! `KuGou` protocol core.
//!
//! This crate deliberately contains no FFI, Flutter, or UI dependencies.

pub mod config;
pub mod error;
pub mod protocol;
pub mod session;

pub use config::{ClientConfig, Platform};
pub use error::Error;
pub use session::Session;
