//! The session's name, read from the title Claude Code writes in the terminal (OSC 0).

use crate::name::validate_name;

/// Claude Code 2.1.312 writes `✳ <name>` at rest and `◐ <name>` working (measured on 28/10 with
/// `claude -n argos-titulo-teste`). A first character that is not ASCII alphanumeric followed by
/// a space is the status mark; the rest is the name if it follows the name rule.
pub fn name_from_title(title: &str) -> Option<String> {
    let mut chars = title.chars();
    let rest = match (chars.next(), chars.next()) {
        (Some(mark), Some(' ')) if !mark.is_ascii_alphanumeric() => chars.as_str(),
        _ => title,
    };
    validate_name(rest).ok().map(|()| rest.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_read_from_the_title() {
        assert_eq!(
            name_from_title("✳ argos-titulo-teste"),
            Some("argos-titulo-teste".into())
        );
        assert_eq!(name_from_title("◐ forja-x"), Some("forja-x".into()));
        assert_eq!(name_from_title("forja-x"), Some("forja-x".into()));
        assert_eq!(name_from_title(""), None);
        assert_eq!(name_from_title("✳ Algo Maiúsculo"), None);
    }
}
