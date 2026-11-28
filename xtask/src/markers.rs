//! The markers around generated text. Generators write only between them, so the prose
//! around a generated table stays hand-written.

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// `<!-- generated:<name>:start -->` in Markdown.
    Html,
    /// `# generated:<name>:start` in TOML.
    Hash,
}

impl Style {
    pub fn for_page(page: &str) -> Self {
        if page.ends_with(".toml") {
            Self::Hash
        } else {
            Self::Html
        }
    }

    pub fn start(self, name: &str) -> String {
        match self {
            Self::Html => format!("<!-- generated:{name}:start -->"),
            Self::Hash => format!("# generated:{name}:start"),
        }
    }

    pub fn end(self, name: &str) -> String {
        match self {
            Self::Html => format!("<!-- generated:{name}:end -->"),
            Self::Hash => format!("# generated:{name}:end"),
        }
    }
}

/// Byte offsets of the generated body: after the start marker's line, up to the end marker.
fn body_range(text: &str, name: &str, style: Style, page: &str) -> Result<(usize, usize)> {
    let start = style.start(name);
    let end = style.end(name);
    let problem = |what: &str| {
        Error::new(format!(
            "{page}: {what} for generator `{name}`; expected one `{start}` line followed by one `{end}` line"
        ))
    };
    if text.matches(&start).count() != 1 || text.matches(&end).count() != 1 {
        return Err(problem("missing or repeated markers"));
    }
    let (Some(start_at), Some(end_at)) = (text.find(&start), text.find(&end)) else {
        return Err(problem("missing markers"));
    };
    let body_start = text[start_at..]
        .find('\n')
        .map(|offset| start_at + offset + 1)
        .ok_or_else(|| problem("no line break after the start marker"))?;
    let end_line = text[..end_at].rfind('\n').map_or(0, |offset| offset + 1);
    if end_line < body_start {
        return Err(problem("the end marker comes before the start marker"));
    }
    Ok((body_start, end_line))
}

pub fn extract<'a>(text: &'a str, name: &str, style: Style, page: &str) -> Result<&'a str> {
    let (start, end) = body_range(text, name, style, page)?;
    Ok(&text[start..end])
}

/// Replaces the body between the markers, leaving every other byte as it was.
pub fn replace(text: &str, name: &str, style: Style, page: &str, body: &str) -> Result<String> {
    let (start, end) = body_range(text, name, style, page)?;
    Ok(format!("{}{}{}", &text[..start], body, &text[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "intro\n<!-- generated:t:start -->\nold\n<!-- generated:t:end -->\noutro\n";

    #[test]
    fn replace_rewrites_only_the_body() {
        let out = replace(PAGE, "t", Style::Html, "p.md", "new\nlines\n").unwrap();
        assert_eq!(
            out,
            "intro\n<!-- generated:t:start -->\nnew\nlines\n<!-- generated:t:end -->\noutro\n"
        );
        assert_eq!(
            extract(&out, "t", Style::Html, "p.md").unwrap(),
            "new\nlines\n"
        );
    }

    #[test]
    fn missing_or_doubled_markers_name_the_generator() {
        let missing = extract("no markers", "nav", Style::Html, "p.md").unwrap_err();
        assert!(missing.to_string().contains("`nav`"), "{missing}");
        let doubled = format!("{PAGE}<!-- generated:t:start -->\n");
        assert!(extract(&doubled, "t", Style::Html, "p.md").is_err());
    }

    #[test]
    fn toml_pages_use_hash_markers() {
        let text = "a = 1\n# generated:nav:start\nnav = []\n# generated:nav:end\n";
        assert_eq!(Style::for_page("zensical.toml"), Style::Hash);
        assert_eq!(
            extract(text, "nav", Style::Hash, "zensical.toml").unwrap(),
            "nav = []\n"
        );
    }
}
