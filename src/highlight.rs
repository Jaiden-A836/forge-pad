//! Language detection and rich highlighting for the editor buffer.

use std::path::Path;

use edtui::Highlight;

pub mod markdown;

/// How a document is highlighted when rich mode is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Markdown,
    /// Syntect extension name (e.g. `"rs"`, `"py"`).
    Code(&'static str),
    Plain,
}

/// Detects highlighting language from a path (extension and a few extensionless names).
pub fn detect(path: Option<&Path>) -> Language {
    let Some(path) = path else {
        return Language::Plain;
    };
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match name.as_str() {
        "makefile" | "gnumakefile" => return Language::Code("makefile"),
        "dockerfile" => return Language::Code("dockerfile"),
        "cargo.lock" | "cargo.toml" => return Language::Code("toml"),
        "cmakelists.txt" => return Language::Code("cmake"),
        _ => {}
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdown" | "mkd" => Language::Markdown,
        "rs" => Language::Code("rs"),
        "py" | "pyw" | "pyi" => Language::Code("py"),
        "js" | "mjs" | "cjs" => Language::Code("js"),
        "ts" => Language::Code("ts"),
        "tsx" => Language::Code("tsx"),
        "jsx" => Language::Code("jsx"),
        "json" | "jsonc" => Language::Code("json"),
        "toml" => Language::Code("toml"),
        "yaml" | "yml" => Language::Code("yaml"),
        "html" | "htm" => Language::Code("html"),
        "css" => Language::Code("css"),
        "scss" | "sass" => Language::Code("scss"),
        "c" | "h" => Language::Code("c"),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Language::Code("cpp"),
        "go" => Language::Code("go"),
        "java" => Language::Code("java"),
        "sh" | "bash" | "zsh" | "ksh" => Language::Code("sh"),
        "rb" => Language::Code("rb"),
        "php" => Language::Code("php"),
        "sql" => Language::Code("sql"),
        "xml" | "svg" => Language::Code("xml"),
        "lua" => Language::Code("lua"),
        "swift" => Language::Code("swift"),
        "kt" | "kts" => Language::Code("kt"),
        "scala" => Language::Code("scala"),
        "r" => Language::Code("r"),
        "pl" | "pm" => Language::Code("pl"),
        "vim" => Language::Code("vim"),
        "cmake" => Language::Code("cmake"),
        "dockerfile" => Language::Code("dockerfile"),
        "makefile" | "mk" => Language::Code("makefile"),
        "mdx" => Language::Markdown,
        _ => Language::Plain,
    }
}

/// Builds markdown rich highlights, or clears them for non-markdown documents.
pub fn compute(
    language: Language,
    live: bool,
    lines: &edtui::Lines,
    cursor_row: usize,
) -> Vec<Highlight> {
    match language {
        Language::Markdown => {
            let focus = live.then_some(cursor_row);
            markdown::highlights(lines, &markdown::Scheme::active(), focus)
        }
        Language::Code(_) | Language::Plain => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn detects_markdown_and_code_extensions() {
        assert_eq!(detect(Some(Path::new("note.md"))), Language::Markdown);
        assert_eq!(detect(Some(Path::new("a.markdown"))), Language::Markdown);
        assert_eq!(detect(Some(Path::new("main.rs"))), Language::Code("rs"));
        assert_eq!(detect(Some(Path::new("x.py"))), Language::Code("py"));
        assert_eq!(detect(Some(Path::new("a.txt"))), Language::Plain);
        assert_eq!(detect(None), Language::Plain);
    }

    #[test]
    fn detects_extensionless_names() {
        assert_eq!(
            detect(Some(Path::new("Makefile"))),
            Language::Code("makefile")
        );
        assert_eq!(
            detect(Some(Path::new("Dockerfile"))),
            Language::Code("dockerfile")
        );
        let cargo = PathBuf::from("Cargo.toml");
        assert_eq!(detect(Some(&cargo)), Language::Code("toml"));
    }

    #[test]
    fn syntect_accepts_rust_extension() {
        let hl = edtui::SyntaxHighlighter::new("base16-ocean-dark", "rs");
        assert!(hl.is_ok());
    }
}
