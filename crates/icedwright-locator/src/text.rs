//! Text matching. A bare `&str` is the whole text, exactly, after whitespace normalisation;
//! substrings and regular expressions are asked for by name.

use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};

use regex::{Regex, RegexBuilder};

use crate::error::Error;
use crate::selector::{AstText, AstTextKind};

/// How a [`TextMatch`] compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Whole,
    Contains,
    Regex,
}

/// Regex options beyond case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct RegexFlags {
    multi_line: bool,
    dot_all: bool,
    verbose: bool,
}

/// A text query: whole, substring or regex, with case and whitespace options.
#[derive(Clone)]
pub struct TextMatch {
    kind: Kind,
    text: String,
    regex: Option<Result<Regex, String>>,
    flags: RegexFlags,
    case_sensitive: bool,
    normalise_whitespace: bool,
}

/// [`normalise`], borrowing `text` when it is already normalised.
fn normalised(text: &str) -> Cow<'_, str> {
    let mut after_space = true;
    for c in text.chars() {
        let space = c.is_whitespace();
        if space && (c != ' ' || after_space) {
            return Cow::Owned(normalise(text));
        }
        after_space = space;
    }
    if after_space && !text.is_empty() {
        return Cow::Owned(normalise(text));
    }
    Cow::Borrowed(text)
}

/// Trims and collapses every run of Unicode whitespace to one space.
pub(crate) fn normalise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Removes the backslash from `\/` where the slash is not otherwise escaped, so a regex
/// source has one spelling.
fn canonical_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('/') => out.push('/'),
            Some(next) => {
                out.push('\\');
                out.push(next);
            }
            None => out.push('\\'),
        }
    }
    out
}

impl TextMatch {
    fn literal(kind: Kind, text: String) -> Self {
        Self {
            kind,
            text,
            regex: None,
            flags: RegexFlags::default(),
            case_sensitive: true,
            normalise_whitespace: true,
        }
    }

    /// The whole text, exactly, after whitespace normalisation. The same as `From<&str>`.
    #[must_use]
    pub fn exact(text: impl Into<String>) -> TextMatch {
        Self::literal(Kind::Whole, text.into())
    }

    /// A substring, case-sensitive, whitespace normalised.
    #[must_use]
    pub fn contains(text: impl Into<String>) -> TextMatch {
        Self::literal(Kind::Contains, text.into())
    }

    /// A regular expression from the `regex` crate, matching anywhere unless anchored. An
    /// invalid pattern makes resolution fail with [`Error::BadPattern`].
    #[must_use]
    pub fn regex(pattern: &str) -> TextMatch {
        let mut matcher = Self::literal(Kind::Regex, canonical_regex(pattern));
        matcher.compile();
        matcher
    }

    /// A regular expression, checked now.
    pub fn try_regex(pattern: &str) -> Result<TextMatch, Error> {
        let matcher = Self::regex(pattern);
        matcher.check()?;
        Ok(matcher)
    }

    fn compile(&mut self) {
        if self.kind != Kind::Regex {
            return;
        }
        let compiled = RegexBuilder::new(&self.text)
            .case_insensitive(!self.case_sensitive)
            .multi_line(self.flags.multi_line)
            .dot_matches_new_line(self.flags.dot_all)
            .ignore_whitespace(self.flags.verbose)
            .build()
            .map_err(|e| e.to_string());
        self.regex = Some(compiled);
    }

    /// Case-insensitive, by `str::to_lowercase` on both sides.
    #[must_use]
    pub fn ignore_case(mut self) -> Self {
        self.case_sensitive = false;
        self.compile();
        self
    }

    /// Compares whitespace as written instead of collapsing it.
    #[must_use]
    pub fn preserve_whitespace(mut self) -> Self {
        self.normalise_whitespace = false;
        self
    }

    /// Whether the match is the whole text, case-sensitive.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        self.kind == Kind::Whole && self.case_sensitive
    }

    /// The literal, or the regex source.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.text
    }

    /// The error for an invalid regex.
    pub fn check(&self) -> Result<(), Error> {
        match &self.regex {
            Some(Err(message)) => Err(Error::BadPattern {
                pattern: self.text.clone(),
                message: message.clone(),
            }),
            _ => Ok(()),
        }
    }

    /// Whether `haystack` matches. An invalid regex matches nothing.
    #[must_use]
    pub fn matches(&self, haystack: &str) -> bool {
        if self.normalise_whitespace {
            return self.matches_normalised(&normalised(haystack));
        }
        self.compare(haystack)
    }

    /// Like [`TextMatch::matches`] for a haystack already normalised.
    pub(crate) fn matches_normalised(&self, normalised: &str) -> bool {
        if !self.normalise_whitespace {
            return false;
        }
        self.compare(normalised)
    }

    pub(crate) fn normalises(&self) -> bool {
        self.normalise_whitespace
    }

    fn compare(&self, haystack: &str) -> bool {
        if self.kind == Kind::Regex {
            return matches!(&self.regex, Some(Ok(regex)) if regex.is_match(haystack));
        }
        let needle = if self.normalise_whitespace {
            normalised(&self.text)
        } else {
            Cow::Borrowed(self.text.as_str())
        };
        // `str::to_lowercase` rather than folding char by char, for its final sigma rule.
        let (haystack, needle) = if self.case_sensitive {
            (Cow::Borrowed(haystack), needle)
        } else {
            (
                Cow::Owned(haystack.to_lowercase()),
                Cow::Owned(needle.to_lowercase()),
            )
        };
        match self.kind {
            Kind::Whole => haystack == needle,
            Kind::Contains => haystack.contains(&*needle),
            Kind::Regex => false,
        }
    }

    pub(crate) fn is_contains_or_folded(&self) -> bool {
        self.kind == Kind::Contains || (self.kind == Kind::Whole && !self.case_sensitive)
    }

    pub(crate) fn to_ast(&self) -> AstText {
        AstText {
            kind: match self.kind {
                Kind::Whole => AstTextKind::Whole,
                Kind::Contains => AstTextKind::Contains,
                Kind::Regex => AstTextKind::Regex,
            },
            text: self.text.clone(),
            ignore_case: !self.case_sensitive,
            preserve_whitespace: !self.normalise_whitespace,
            multi_line: self.flags.multi_line,
            dot_all: self.flags.dot_all,
            verbose: self.flags.verbose,
        }
    }

    pub(crate) fn from_ast(ast: &AstText) -> Self {
        let kind = match ast.kind {
            AstTextKind::Whole => Kind::Whole,
            AstTextKind::Contains => Kind::Contains,
            AstTextKind::Regex => Kind::Regex,
        };
        let text = if kind == Kind::Regex {
            canonical_regex(&ast.text)
        } else {
            ast.text.clone()
        };
        let mut matcher = Self {
            kind,
            text,
            regex: None,
            flags: RegexFlags {
                multi_line: ast.multi_line,
                dot_all: ast.dot_all,
                verbose: ast.verbose,
            },
            case_sensitive: !ast.ignore_case,
            normalise_whitespace: !ast.preserve_whitespace,
        };
        matcher.compile();
        matcher
    }

    /// The Rust expression that builds this match.
    pub(crate) fn to_rust(&self) -> String {
        let base = match self.kind {
            Kind::Whole if self.case_sensitive && self.normalise_whitespace => {
                return format!("{:?}", self.text);
            }
            Kind::Whole => format!("TextMatch::exact({:?})", self.text),
            Kind::Contains => format!("TextMatch::contains({:?})", self.text),
            Kind::Regex => format!("TextMatch::regex({})", raw_string(&self.text)),
        };
        let mut out = base;
        if !self.case_sensitive {
            out.push_str(".ignore_case()");
        }
        if !self.normalise_whitespace {
            out.push_str(".preserve_whitespace()");
        }
        out
    }
}

fn raw_string(text: &str) -> String {
    let mut hashes = String::new();
    while text.contains(&format!("\"{hashes}")) {
        hashes.push('#');
    }
    format!("r{hashes}\"{text}\"{hashes}")
}

impl fmt::Debug for TextMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_ast().to_string())
    }
}

impl fmt::Display for TextMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.to_ast().fmt(f)
    }
}

impl PartialEq for TextMatch {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.text == other.text
            && self.flags == other.flags
            && self.case_sensitive == other.case_sensitive
            && self.normalise_whitespace == other.normalise_whitespace
    }
}

impl Eq for TextMatch {}

impl Hash for TextMatch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.text.hash(state);
        self.flags.hash(state);
        self.case_sensitive.hash(state);
        self.normalise_whitespace.hash(state);
    }
}

impl From<&str> for TextMatch {
    fn from(text: &str) -> Self {
        TextMatch::exact(text)
    }
}

impl From<String> for TextMatch {
    fn from(text: String) -> Self {
        TextMatch::exact(text)
    }
}

impl From<&String> for TextMatch {
    fn from(text: &String) -> Self {
        TextMatch::exact(text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_str_is_the_whole_text_after_normalising() {
        let save = TextMatch::from("Save");
        assert!(save.matches("Save"));
        assert!(save.matches("  Save\n"));
        assert!(!save.matches("Save as template"));
        assert!(!save.matches("save"));
        assert_eq!(TextMatch::from("Save"), TextMatch::from("Save".to_owned()));
        assert!(TextMatch::from("a  b\tc").matches("a b\u{a0}\nc"));
    }

    #[test]
    fn contains_ignore_case_and_preserve_whitespace() {
        assert!(TextMatch::contains("ave").matches("Save as"));
        assert!(!TextMatch::contains("AVE").matches("Save as"));
        assert!(TextMatch::contains("AVE").ignore_case().matches("Save as"));
        assert!(TextMatch::from("ÉCOLE").ignore_case().matches("école"));
        let kept = TextMatch::contains("a  b").preserve_whitespace();
        assert!(kept.matches("xa  by"));
        assert!(!kept.matches("xa by"));
        assert!(!TextMatch::from("a b").preserve_whitespace().matches(" a b"));
    }

    #[test]
    fn normalised_text_is_borrowed_and_anything_else_normalised() {
        for text in ["", "Save", "Save as template"] {
            assert!(
                matches!(normalised(text), Cow::Borrowed(t) if t == text),
                "{text:?}"
            );
        }
        for text in [
            " Save",
            "Save ",
            "Save  as",
            "Save\tas",
            "Save\u{a0}as",
            " ",
        ] {
            let out = normalised(text);
            assert!(matches!(out, Cow::Owned(_)), "{text:?}");
            assert_eq!(out, normalise(text), "{text:?}");
        }
    }

    #[test]
    fn regexes_match_anywhere_unless_anchored() {
        assert!(TextMatch::regex(r"\d+ items").matches("You have 3 items left"));
        assert!(!TextMatch::regex(r"^\d+ items$").matches("You have 3 items left"));
        assert!(TextMatch::regex(r"^\d+ items left$").matches("  3   items left "));
        assert!(TextMatch::regex("SAVE").ignore_case().matches("save"));
        assert!(TextMatch::regex("a/b").matches("a/b"));
        assert_eq!(TextMatch::regex(r"a\/b"), TextMatch::regex("a/b"));
    }

    #[test]
    fn invalid_regexes_are_kept_and_reported() {
        let bad = TextMatch::regex("(unclosed");
        assert!(!bad.matches("(unclosed"));
        assert!(
            matches!(bad.check(), Err(Error::BadPattern { pattern, .. }) if pattern == "(unclosed")
        );
        assert!(TextMatch::try_regex("(unclosed").is_err());
        assert!(TextMatch::try_regex("ok").is_ok());
    }

    #[test]
    fn regex_equality_is_by_source_and_flags() {
        assert_eq!(TextMatch::regex("a+"), TextMatch::regex("a+"));
        assert_ne!(TextMatch::regex("a+"), TextMatch::regex("a+").ignore_case());
        assert_ne!(TextMatch::regex("a+"), TextMatch::contains("a+"));
        assert!(TextMatch::from("x").is_exact());
        assert!(!TextMatch::contains("x").is_exact());
        assert_eq!(TextMatch::regex("a+").source(), "a+");
    }

    #[test]
    fn rust_forms() {
        assert_eq!(TextMatch::from("Save").to_rust(), "\"Save\"");
        assert_eq!(
            TextMatch::contains("a").ignore_case().to_rust(),
            "TextMatch::contains(\"a\").ignore_case()"
        );
        assert_eq!(
            TextMatch::regex(r#"^"\d"$"#).to_rust(),
            r###"TextMatch::regex(r#"^"\d"$"#)"###
        );
    }
}
