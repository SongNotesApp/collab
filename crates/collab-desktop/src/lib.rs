//! The collab desktop shell's rules that need no window: the text fields and the keyboard. The
//! words the window shows and where files live are in collab-core (shared with the phone app) and
//! re-exported here. The window itself is `app.rs` in the binary.
#![forbid(unsafe_code)]

pub use collab_core::{paths, text};
pub mod ui;
pub mod version;
pub mod window;
