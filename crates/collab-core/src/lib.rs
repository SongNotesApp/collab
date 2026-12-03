//! The collab app's behaviour, with no UI: who you are, the projects you host or joined,
//! share links and join requests, joining over the network, QR codes and opening links.
//!
//! The permission model is [weirdnet_collab]; the SongNotes roles, links and consent
//! requests are [weirdnet_songnotes]. This crate keeps the app's own state and saves it.
#![forbid(unsafe_code)]

pub mod driver;
pub mod identity;
pub mod library;
pub mod local;
pub mod net;
pub mod paths;
pub mod qr;
pub mod shared;
pub mod social;
pub mod talk;
pub mod text;

pub use identity::Identity;
pub use library::{Entry, LibError, Library, Opened, Request, Standing};
pub use net::{Answer, JoinError, Net};
pub use qr::Qr;
pub use shared::Shared;
pub use social::{Directory, Online};
