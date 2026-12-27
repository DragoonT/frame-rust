//! Desktop widgets: a declarative format, the data they show, and on Windows the windows that draw
//! them on the desktop. See `docs/widgets/DESIGN.md`.

pub mod bind;
pub mod config;
pub mod format;
pub mod library;
pub mod value;
#[cfg(windows)]
pub mod win;

pub use format::{Element, Kind, Setting, SettingKind, Widget};
pub use value::{Clock, Names, Value, Values};
