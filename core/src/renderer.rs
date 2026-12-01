//! How the window draws its terminals, from `<ARGOS_HOME>/renderer` (plan 2026-11-21, slice 1.2):
//! `dom` draws them with xterm's DOM renderer, anything else (no file included) as today, with
//! WebGL for the last chosen. One switch for a measurement, read once by each page.

use std::path::Path;

/// The file's name inside `ARGOS_HOME`.
pub const FILE: &str = "renderer";

/// The renderer a page asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Webgl,
    Dom,
}

impl Renderer {
    /// What the page reads.
    pub fn name(self) -> &'static str {
        match self {
            Renderer::Webgl => "webgl",
            Renderer::Dom => "dom",
        }
    }
}

/// The renderer a file's text says.
pub fn from_text(text: &str) -> Renderer {
    if text.trim() == "dom" {
        Renderer::Dom
    } else {
        Renderer::Webgl
    }
}

/// The renderer the file in `home` says; no file, or one that does not read, is WebGL.
pub fn read(home: &Path) -> Renderer {
    std::fs::read_to_string(home.join(FILE)).map_or(Renderer::Webgl, |text| from_text(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_alone_draws_with_the_dom() {
        assert_eq!(from_text("dom"), Renderer::Dom);
        assert_eq!(from_text(" dom\n"), Renderer::Dom);
    }

    #[test]
    fn anything_else_draws_as_today() {
        for text in ["", "webgl", "DOM-x", "dom dom", "\u{0}", "gpu"] {
            assert_eq!(from_text(text), Renderer::Webgl, "{text:?}");
        }
    }

    #[test]
    fn the_names_are_what_the_page_reads() {
        assert_eq!(Renderer::Dom.name(), "dom");
        assert_eq!(Renderer::Webgl.name(), "webgl");
    }

    #[test]
    fn a_home_without_the_file_draws_as_today_and_one_with_it_as_it_says() {
        let home = std::env::temp_dir().join(format!("argos-renderer-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(read(&home), Renderer::Webgl);
        std::fs::write(home.join(FILE), "dom\n").unwrap();
        assert_eq!(read(&home), Renderer::Dom);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
