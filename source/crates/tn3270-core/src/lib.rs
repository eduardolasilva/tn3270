//! Núcleo partilhado pelas versões terminal (`tn3270-tui`) e gráfica (`tn3270-gui`).
//!
//! * [`session`] – Telnet (RFC 854/1091/885), TN3270 (RFC 1576/1646), TN3270E (RFC 2355), TLS (rustls).
//! * [`datastream`] – comandos, ordens, WSF, Query Reply, Read Modified/Buffer.
//! * [`screen`] – buffer de apresentação, campos, edição e navegação do operador.

pub mod address;
pub mod art;
mod codepage_tables;
pub mod config;
pub mod consts;
pub mod datastream;
pub mod ebcdic;
pub mod ft;
pub mod hotspot;
pub mod i18n;
mod i18n_table;
pub mod macros;
pub mod platform;
pub mod screen;
pub mod session;
pub mod snapshot;
pub mod trace_log;
pub mod tracer;

pub use ebcdic::CodePage;
pub use screen::{InputResult, KeyboardLock, ScreenBuffer, ScreenModel};
pub use session::{Session, SessionEvent, SessionOptions, SessionState};
pub use snapshot::{DisplayCell, ScreenSnapshot};
