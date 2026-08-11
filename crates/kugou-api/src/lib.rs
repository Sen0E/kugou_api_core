//! `KuGou` protocol core.
//!
//! This crate deliberately contains no FFI, Flutter, or UI dependencies.

pub mod client;
pub mod config;
pub mod endpoints;
pub mod error;
pub mod protocol;
pub mod response;
pub mod session;
pub mod transport;

pub use client::Client;
pub use config::{ClientConfig, Platform};
pub use endpoints::{
    CaptchaSentRequest, EndpointId, LoginCellphoneRequest, LoginQrCheckRequest, LyricFormat,
    LyricRequest, SearchRequest, UserPlaylistRequest,
};
pub use error::Error;
pub use response::ApiResponse;
pub use session::Session;
pub use transport::{Method, PreparedRequest, Transport, TransportResponse};
