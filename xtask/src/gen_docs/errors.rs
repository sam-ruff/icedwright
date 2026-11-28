//! The variant tables on the Errors reference, read with `syn` from the `#[error(..)]`
//! attributes and doc comments of the error enums in `crates/icedwright/src/error.rs`.

use proc_macro2::TokenTree;
use quote::ToTokens;

use super::{Generator, code, table};
use crate::error::{Error, Result};
use crate::rust;
use crate::tree::Tree;

pub const SOURCE: &str = "crates/icedwright/src/error.rs";
const PAGE: &str = "site/reference/errors.md";

/// What a variant prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// `#[error("...")]`, with `{{` and `}}` unescaped.
    Format(String),
    /// `#[error(transparent)]`: the message of the error it holds, by type name.
    Transparent(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub message: Message,
    pub doc: String,
}

/// The variants of the enum `name` in `source`.
pub fn variants(source: &str, name: &str) -> Result<Vec<Variant>> {
    let file = rust::parse(SOURCE, source)?;
    let item = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == name => Some(item),
            _ => None,
        })
        .ok_or_else(|| Error::new(format!("{SOURCE}: no enum `{name}`")))?;
    item.variants
        .iter()
        .map(|variant| {
            let message = message(variant).ok_or_else(|| {
                Error::new(format!(
                    "{SOURCE}: `{name}::{}` has no #[error(..)] message",
                    variant.ident
                ))
            })?;
            Ok(Variant {
                name: variant.ident.to_string(),
                message,
                doc: rust::doc_text(&variant.attrs),
            })
        })
        .collect()
}

fn message(variant: &syn::Variant) -> Option<Message> {
    let attr = variant
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("error"))?;
    let syn::Meta::List(list) = &attr.meta else {
        return None;
    };
    if rust::contains_ident(&list.tokens, "transparent") {
        let held = variant.fields.iter().next()?;
        let path = held.ty.to_token_stream().to_string().replace(' ', "");
        let path = match path.strip_prefix("crate::") {
            Some(rest) => format!("icedwright::{rest}"),
            None => path,
        };
        return Some(Message::Transparent(path));
    }
    list.tokens.clone().into_iter().find_map(|token| {
        let TokenTree::Literal(literal) = token else {
            return None;
        };
        let text: syn::LitStr = syn::parse_str(&literal.to_string()).ok()?;
        Some(Message::Format(
            text.value().replace("{{", "{").replace("}}", "}"),
        ))
    })
}

/// One error enum's variants with their messages.
#[derive(Debug)]
pub struct ErrorsGenerator {
    name: &'static str,
    variants: Vec<Variant>,
}

impl ErrorsGenerator {
    /// `name` is the marker on the page; `variants` one enum's.
    pub fn new(name: &'static str, variants: Vec<Variant>) -> Self {
        Self { name, variants }
    }

    pub fn load(tree: &dyn Tree, name: &'static str, enum_name: &str) -> Result<Self> {
        Ok(Self::new(name, variants(&tree.read(SOURCE)?, enum_name)?))
    }
}

impl Generator for ErrorsGenerator {
    fn name(&self) -> &'static str {
        self.name
    }

    fn page(&self) -> &str {
        PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .variants
            .iter()
            .map(|variant| {
                let message = match &variant.message {
                    Message::Format(text) => text.clone(),
                    Message::Transparent(held) => format!("that of the {} it holds", code(held)),
                };
                vec![code(&variant.name), variant.doc.clone(), message]
            })
            .collect();
        table(&["Variant", "Means", "Message"], &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE_TEXT: &str = r#"
pub enum Error {
    /// The harness itself.
    #[error(transparent)]
    Harness(#[from] HarnessError),
    /// An action.
    #[error(transparent)]
    Action(#[from] crate::actions::ActionError),
    /// Anything else.
    #[error("{0}")]
    Other(Box<dyn std::error::Error>),
}

pub enum HarnessError {
    /// iced was built with another backend.
    #[error(
        "the backend is {executor}; add `iced = {{ version = \"0.14\" }}`"
    )]
    NonTokio { executor: &'static str },
    #[error("the app has exited")]
    Exited,
}

pub enum Broken {
    NoMessage,
}
"#;

    #[test]
    fn variants_render_with_their_messages() {
        let variants = variants(SOURCE_TEXT, "Error").unwrap();
        assert_eq!(
            ErrorsGenerator::new("errors", variants).render(),
            "| Variant | Means | Message |\n|---|---|---|\n\
             | `Harness` | The harness itself. | that of the `HarnessError` it holds |\n\
             | `Action` | An action. | that of the `icedwright::actions::ActionError` it holds |\n\
             | `Other` | Anything else. | {0} |\n"
        );
        let variants = super::variants(SOURCE_TEXT, "HarnessError").unwrap();
        assert_eq!(
            ErrorsGenerator::new("harness-errors", variants).render(),
            "| Variant | Means | Message |\n|---|---|---|\n\
             | `NonTokio` | iced was built with another backend. | the backend is {executor}; add `iced = { version = \"0.14\" }` |\n\
             | `Exited` | | the app has exited |\n"
        );
    }

    #[test]
    fn a_variant_without_a_message_or_a_missing_enum_is_an_error() {
        let Err(error) = variants(SOURCE_TEXT, "Broken") else {
            panic!("a variant with no message loaded");
        };
        assert!(error.to_string().contains("Broken::NoMessage"), "{error}");
        let Err(error) = variants(SOURCE_TEXT, "Missing") else {
            panic!("a missing enum loaded");
        };
        assert!(error.to_string().contains("`Missing`"), "{error}");
    }
}
