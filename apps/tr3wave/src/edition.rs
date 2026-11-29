//! The name of the program, as the About box and `/VERSION` show it.

/// The package, and the first word of `tr3wave /VERSION`.
pub const PACKAGE: &str = "tr3wave";
/// The name the user sees.
pub const NAME: &str = "tr3wave";

/// What `/VERSION` prints.
pub fn version_line() -> String {
    format!("{PACKAGE} {}", env!("CARGO_PKG_VERSION"))
}

/// The name and version, as the About box and the title display show it.
pub fn title() -> String {
    format!("{NAME} {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_line_is_the_name_and_the_version() {
        assert_eq!(version_line(), format!("tr3wave {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(title(), version_line());
    }
}
