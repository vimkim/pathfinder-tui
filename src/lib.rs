pub mod app;
pub mod copy;
pub mod i18n;
pub mod preview;
pub mod search;
pub mod terminal;
pub mod ui;
pub mod worker;

pub fn version_line() -> &'static str {
    concat!("pafi ", env!("CARGO_PKG_VERSION"))
}
