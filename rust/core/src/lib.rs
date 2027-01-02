//! Motor de antTerm, sin interfaz: emulador, PTY, configuración y Git.
mod branches;
pub mod card_view;
pub mod cards;
pub mod catalog;
pub mod cell;
pub mod config;
pub mod editor;
pub mod git;
pub mod groups;
pub mod history;
pub mod input;
pub mod lang;
pub mod layout;
pub mod notify;
pub mod palette;
mod parser;
pub mod places;
pub mod search;
pub mod selection;
pub mod session;
pub mod shell;
pub mod snapshot;
pub mod split;
pub mod tabs;
pub mod tasks;
pub mod terminal;
pub mod updates;
mod unicode_tables;

#[cfg(test)]
mod tests;

pub use card_view::{duration_text, Button, CardAction, Header};
pub use cards::{Card, CardState};
pub use cell::{Cell, Line};
pub use config::{Config, KeyTrigger, Theme};
pub use input::{Key, KeyAction, KeyInput, MouseKind};
pub use layout::{Frame, Hit, Layout, Metrics, RowSpot};
pub use parser::{luminance, parse_color};
pub use places::FilePlace;
pub use selection::{GridPoint, SearchMatch, Selection};
pub use session::{Session, SessionHandler, SessionOptions};
pub use tabs::{SavedTab, TabColor};
pub use terminal::{ColorScheme, CursorShape, Event, MouseFormat, MouseMode, Terminal};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
