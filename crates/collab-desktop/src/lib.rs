//! The collab desktop shell's rules that need no window: the text fields, the keyboard, the
//! words the window shows and where files live. The window itself is `app.rs` in the binary.
#![forbid(unsafe_code)]

pub mod paths;
pub mod text;
pub mod ui;
pub mod window;
