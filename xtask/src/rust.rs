//! Shared helpers for the lints that read Rust source with `syn`.

use std::fmt;

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned;

use crate::error::{Error, Result};
use crate::tree::Tree;

/// One violation found by a source lint, printed as `file:line: message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

pub fn parse(file: &str, source: &str) -> Result<syn::File> {
    syn::parse_file(source).map_err(|error| {
        let start = error.span().start();
        Error::new(format!(
            "{file}:{}:{}: cannot parse: {error}",
            start.line,
            start.column + 1
        ))
    })
}

pub fn line_of(node: &impl Spanned) -> usize {
    node.span().start().line
}

/// The `.rs` files under the given roots, leaving out compile-fail cases (which are meant
/// not to build) and anything the filter rejects.
pub fn rust_files(
    tree: &dyn Tree,
    roots: &[&str],
    keep: impl Fn(&str) -> bool,
) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for root in roots {
        for path in tree.walk(root)? {
            if path.ends_with(".rs") && !path.contains("/tests/compile_fail/") && keep(&path) {
                files.push(path);
            }
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// True when the attribute's path ends in `name`, so `#[test]` and `#[icedwright::test]`
/// both match `test`.
pub fn attr_named(attr: &syn::Attribute, name: &str) -> bool {
    attr.path()
        .segments
        .last()
        .is_some_and(|segment| segment.ident == name)
}

pub fn has_attr(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| attr_named(attr, name))
}

pub fn is_doc_hidden(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let syn::Meta::List(list) = &attr.meta else {
            return false;
        };
        list.path.is_ident("doc") && contains_ident(&list.tokens, "hidden")
    })
}

/// Whether an identifier appears anywhere in a token stream, including nested groups.
pub fn contains_ident(tokens: &TokenStream, name: &str) -> bool {
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => contains_ident(&group.stream(), name),
        _ => false,
    })
}

/// An item's `///` comment as one line, with its line breaks turned into spaces.
pub fn doc_text(attrs: &[syn::Attribute]) -> String {
    let lines: Vec<String> = attrs
        .iter()
        .filter_map(|attr| {
            let syn::Meta::NameValue(pair) = &attr.meta else {
                return None;
            };
            if !pair.path.is_ident("doc") {
                return None;
            }
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            }) = &pair.value
            else {
                return None;
            };
            Some(text.value().trim().to_owned())
        })
        .filter(|line| !line.is_empty())
        .collect();
    strip_doc_links(&lines.join(" "))
}

/// Rustdoc links as plain text: `[`Error::other`]` and `[text](path)` keep only what is
/// between the brackets, since the paths mean nothing outside rustdoc.
fn strip_doc_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push_str(&rest[open..]);
            return out;
        };
        out.push_str(&after[..close]);
        rest = &after[close + 1..];
        if let Some(target) = rest.strip_prefix('(')
            && let Some(end) = target.find(')')
        {
            rest = &target[end + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// The last path segment of a type, which is how impl blocks are named in reports.
pub fn type_name(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => path
            .path
            .segments
            .last()
            .map_or_else(|| "_".to_owned(), |segment| segment.ident.to_string()),
        syn::Type::Reference(reference) => type_name(&reference.elem),
        _ => "_".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_errors_name_the_file_and_line() {
        let Err(error) = parse("src/lib.rs", "fn main( {") else {
            panic!("broken source parsed");
        };
        assert!(error.to_string().starts_with("src/lib.rs:1:"), "{error}");
    }

    #[test]
    fn doc_text_joins_comment_lines() {
        let file = parse(
            "x.rs",
            "/// One line\n/// and another.\n///\n#[inline]\nfn a() {}",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let Some(syn::Item::Fn(item)) = file.items.first() else {
            panic!("no function");
        };
        assert_eq!(doc_text(&item.attrs), "One line and another.");
    }

    #[test]
    fn doc_links_keep_only_their_text() {
        assert_eq!(
            strip_doc_links("From [`Error::other`], see [`detail`](NamedTask::detail) [x"),
            "From `Error::other`, see `detail` [x"
        );
    }

    #[test]
    fn doc_hidden_is_found_among_other_doc_arguments() {
        let file = parse(
            "x.rs",
            "#[doc(hidden)] pub fn a() {} #[doc = \"x\"] pub fn b() {}",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let attrs: Vec<_> = file
            .items
            .iter()
            .map(|item| match item {
                syn::Item::Fn(f) => is_doc_hidden(&f.attrs),
                _ => false,
            })
            .collect();
        assert_eq!(attrs, [true, false]);
    }
}
