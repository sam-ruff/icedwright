//! The Expect reference's matcher tables, read from the `icedwright` crate's expect module
//! with `syn`: the `matchers!` table and `to_*` methods on `Expect`, and the `expect_*`
//! methods on `Harness` with the matchers of the type each returns.

use std::collections::BTreeMap;

use quote::ToTokens;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;

use super::{Generator, code, table};
use crate::error::{Error, Result};
use crate::rust;
use crate::tree::Tree;

const EXPECT_DIR: &str = "crates/icedwright/src/expect";
const PAGE: &str = "site/reference/expect.md";

/// One matcher: its call as written in a test, the capability it needs and what it checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matcher {
    pub call: String,
    pub capability: Option<String>,
    pub doc: String,
}

/// One `expect_*` method on `Harness` and the matchers of what it returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessExpectation {
    pub call: String,
    pub returns: String,
    pub matchers: Vec<Matcher>,
}

/// Everything the expect module offers, in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpectApi {
    pub widget: Vec<Matcher>,
    pub harness: Vec<HarnessExpectation>,
}

impl ExpectApi {
    pub fn load(tree: &dyn Tree) -> Result<Self> {
        let files = rust::rust_files(tree, &[EXPECT_DIR], |path| !path.ends_with("/tests.rs"))?;
        let mut sources = Vec::new();
        for path in &files {
            sources.push((path.clone(), tree.read(path)?));
        }
        let sources: Vec<(&str, &str)> = sources
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        Self::from_sources(&sources)
    }

    pub fn from_sources(sources: &[(&str, &str)]) -> Result<Self> {
        let mut widget = Vec::new();
        let mut methods: BTreeMap<String, Vec<Matcher>> = BTreeMap::new();
        let mut entries: Vec<(String, String)> = Vec::new();
        for (path, source) in sources {
            let file = rust::parse(path, source)?;
            for item in &file.items {
                match item {
                    syn::Item::Macro(item) if item.mac.path.is_ident("matchers") => {
                        let parsed: MatcherEntries = item.mac.parse_body().map_err(|e| {
                            Error::new(format!("{path}: cannot read `matchers!`: {e}"))
                        })?;
                        widget.extend(parsed.0);
                    }
                    syn::Item::Impl(item) if item.trait_.is_none() => {
                        let owner = rust::type_name(&item.self_ty);
                        for method in public_methods(item) {
                            let name = method.sig.ident.to_string();
                            if owner == "Harness" && name.starts_with("expect_") {
                                let syn::ReturnType::Type(_, ty) = &method.sig.output else {
                                    continue;
                                };
                                entries.push((
                                    format!("h.{}", call(&method.sig)),
                                    rust::type_name(ty),
                                ));
                            } else if name.starts_with("to_") {
                                methods.entry(owner.clone()).or_default().push(Matcher {
                                    call: call(&method.sig),
                                    capability: None,
                                    doc: rust::doc_text(&method.attrs),
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if widget.is_empty() {
            return Err(Error::new(format!(
                "{EXPECT_DIR}: no `matchers!` table found"
            )));
        }
        widget.extend(methods.remove("Expect").unwrap_or_default());
        let harness = entries
            .into_iter()
            .map(|(call, returns)| HarnessExpectation {
                matchers: methods.get(&returns).cloned().unwrap_or_default(),
                call,
                returns,
            })
            .collect();
        Ok(Self { widget, harness })
    }
}

fn public_methods(item: &syn::ItemImpl) -> impl Iterator<Item = &syn::ImplItemFn> {
    item.items.iter().filter_map(|item| match item {
        syn::ImplItem::Fn(method) if matches!(method.vis, syn::Visibility::Public(_)) => {
            Some(method)
        }
        _ => None,
    })
}

/// `name(arg, arg)`, leaving out `self`, with a turbofish for type parameters the caller
/// has to name because no argument or bound mentions them, as in `to_have_pending::<T>()`.
fn call(sig: &syn::Signature) -> String {
    let typed: Vec<&syn::PatType> = sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            syn::FnArg::Typed(arg) => Some(arg),
            syn::FnArg::Receiver(_) => None,
        })
        .collect();
    let args: Vec<String> = typed
        .iter()
        .map(|arg| match arg.pat.as_ref() {
            syn::Pat::Ident(ident) => ident.ident.to_string(),
            _ => "_".to_owned(),
        })
        .collect();
    let mut mentioned = proc_macro2::TokenStream::new();
    for arg in &typed {
        arg.ty.to_tokens(&mut mentioned);
    }
    if let Some(clause) = &sig.generics.where_clause {
        clause.to_tokens(&mut mentioned);
    }
    let named: Vec<String> = sig
        .generics
        .type_params()
        .map(|param| param.ident.to_string())
        .filter(|name| !rust::contains_ident(&mentioned, name))
        .collect();
    let turbofish = if named.is_empty() {
        String::new()
    } else {
        format!("::<{}>", named.join(", "))
    };
    format!("{}{turbofish}({})", sig.ident, args.join(", "))
}

/// The body of `matchers!`: `/// doc` `fn name(arg: Type) where R: Capability => expr;`.
struct MatcherEntries(Vec<Matcher>);

struct Arg {
    name: syn::Ident,
}

impl Parse for Arg {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        input.parse::<syn::Token![:]>()?;
        input.parse::<syn::Type>()?;
        Ok(Self { name })
    }
}

impl Parse for MatcherEntries {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut entries = Vec::new();
        while !input.is_empty() {
            let attrs = syn::Attribute::parse_outer(input)?;
            input.parse::<syn::Token![fn]>()?;
            let name: syn::Ident = input.parse()?;
            let content;
            syn::parenthesized!(content in input);
            let args = Punctuated::<Arg, syn::Token![,]>::parse_terminated(&content)?;
            let mut capability = None;
            if input.peek(syn::Token![where]) {
                input.parse::<syn::Token![where]>()?;
                input.parse::<syn::Ident>()?;
                input.parse::<syn::Token![:]>()?;
                let bound: syn::Path = input.parse()?;
                capability = bound.segments.last().map(|s| s.ident.to_string());
            }
            input.parse::<syn::Token![=>]>()?;
            input.parse::<syn::Expr>()?;
            input.parse::<syn::Token![;]>()?;
            let args: Vec<String> = args.iter().map(|arg| arg.name.to_string()).collect();
            entries.push(Matcher {
                call: format!("{name}({})", args.join(", ")),
                capability,
                doc: rust::doc_text(&attrs),
            });
        }
        Ok(Self(entries))
    }
}

/// The widget matchers on `Expect`.
#[derive(Debug)]
pub struct MatchersGenerator {
    matchers: Vec<Matcher>,
}

impl MatchersGenerator {
    pub fn new(matchers: Vec<Matcher>) -> Self {
        Self { matchers }
    }
}

impl Generator for MatchersGenerator {
    fn name(&self) -> &'static str {
        "matchers"
    }

    fn page(&self) -> &str {
        PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .matchers
            .iter()
            .map(|matcher| {
                vec![
                    code(&matcher.call),
                    matcher
                        .capability
                        .as_deref()
                        .map_or_else(|| "any".to_owned(), code),
                    matcher.doc.clone(),
                ]
            })
            .collect();
        table(&["Matcher", "Capability", "Passes when"], &rows)
    }
}

/// The `expect_*` methods on `Harness` and their matchers.
#[derive(Debug)]
pub struct HarnessMatchersGenerator {
    expectations: Vec<HarnessExpectation>,
}

impl HarnessMatchersGenerator {
    pub fn new(expectations: Vec<HarnessExpectation>) -> Self {
        Self { expectations }
    }
}

impl Generator for HarnessMatchersGenerator {
    fn name(&self) -> &'static str {
        "harness-matchers"
    }

    fn page(&self) -> &str {
        PAGE
    }

    fn render(&self) -> String {
        let mut rows = Vec::new();
        for expectation in &self.expectations {
            for (index, matcher) in expectation.matchers.iter().enumerate() {
                let (call, returns) = if index == 0 {
                    (code(&expectation.call), code(&expectation.returns))
                } else {
                    (String::new(), String::new())
                };
                rows.push(vec![
                    call,
                    returns,
                    code(&matcher.call),
                    matcher.doc.clone(),
                ]);
            }
        }
        table(&["Method", "Returns", "Matcher", "Passes when"], &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOD_RS: &str = r#"
impl<'h, P: TestProgram, R: RoleKind> Expect<'h, P, R> {
    /// Waits this long.
    pub fn timeout(self, timeout: VirtualDuration) -> Self { self }
    /// Passes when a custom matcher holds for the node.
    pub fn to_satisfy(self, matcher: impl NodeMatcher) -> Result { todo() }
    fn assert(self, assertion: Assertion) -> Result { todo() }
}

matchers! {
    /// The node is visible.
    fn to_be_visible() => Assertion::Visible;
    /// The node's checked state
    /// is this one.
    fn to_be_checked_with(state: Checked) where R: Checkable => Assertion::Checked(state);
}
"#;

    const OTHERS_RS: &str = r#"
impl<P: TestProgram> Harness<P> {
    /// A mark.
    pub fn mark(&self) -> Mark { todo() }
    /// Expectations about tasks.
    pub fn expect_tasks(&mut self) -> TasksExpect<'_, P> { todo() }
    pub fn expect_state<T, F>(&mut self, project: F) -> StateExpect<'_, P, T, F>
    where
        F: Fn(&P::State) -> T,
    { todo() }
}

impl<P: TestProgram> TasksExpect<'_, P> {
    /// No task is running.
    pub fn to_be_idle(self) -> Result { todo() }
    /// A task with this name is held.
    pub fn to_have_held<T: TaskName>(self) -> Result { todo() }
    /// This many tasks are in flight.
    pub fn to_have_pending_count(self, count: usize) -> Result { todo() }
}

impl<P: TestProgram> SoftTasks<'_, P> {
    /// Not listed.
    pub fn to_be_idle(self) -> Result { todo() }
}

impl<P, T, F> StateExpect<'_, P, T, F> {
    /// The projection equals this.
    pub fn to_equal(self, expected: T) -> Result { todo() }
}
"#;

    fn api() -> ExpectApi {
        ExpectApi::from_sources(&[("mod.rs", MOD_RS), ("others.rs", OTHERS_RS)]).unwrap()
    }

    #[test]
    fn widget_matchers_come_from_the_table_then_the_methods() {
        assert_eq!(
            MatchersGenerator::new(api().widget).render(),
            "| Matcher | Capability | Passes when |\n|---|---|---|\n\
             | `to_be_visible()` | any | The node is visible. |\n\
             | `to_be_checked_with(state)` | `Checkable` | The node's checked state is this one. |\n\
             | `to_satisfy(matcher)` | any | Passes when a custom matcher holds for the node. |\n"
        );
    }

    #[test]
    fn harness_expectations_list_the_matchers_of_what_they_return() {
        assert_eq!(
            HarnessMatchersGenerator::new(api().harness).render(),
            "| Method | Returns | Matcher | Passes when |\n|---|---|---|---|\n\
             | `h.expect_tasks()` | `TasksExpect` | `to_be_idle()` | No task is running. |\n\
             | | | `to_have_held::<T>()` | A task with this name is held. |\n\
             | | | `to_have_pending_count(count)` | This many tasks are in flight. |\n\
             | `h.expect_state(project)` | `StateExpect` | `to_equal(expected)` | The projection equals this. |\n"
        );
    }

    #[test]
    fn no_matchers_table_is_an_error() {
        let Err(error) = ExpectApi::from_sources(&[("others.rs", OTHERS_RS)]) else {
            panic!("an expect module with no table loaded");
        };
        assert!(error.to_string().contains("matchers!"), "{error}");
    }
}
