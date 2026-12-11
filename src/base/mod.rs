//! Shared types exposed at the crate root.

mod gamepad;
mod keycode;
mod reference;

pub use anyhow::Result;
pub use gamepad::{GamepadAxis, GamepadButtonCode};
pub use keycode::{KeyCode, KeyLocation};
pub use reference::Ref;
