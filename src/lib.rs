pub fn version_line() -> &'static str {
    concat!("pafi ", env!("CARGO_PKG_VERSION"))
}
