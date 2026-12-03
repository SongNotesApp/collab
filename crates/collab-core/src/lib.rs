//! The collab app's behaviour, with no UI: who you are, the projects you host or joined,
//! share links and join requests, and opening links.
//!
//! The permission model is [weirdnet_collab]; the SongNotes roles, links and consent
//! requests are [weirdnet_songnotes]. This crate keeps the app's own state and saves it.
#![forbid(unsafe_code)]

pub mod identity;
pub mod library;

pub use identity::Identity;
pub use library::{Entry, LibError, Library, Opened};
