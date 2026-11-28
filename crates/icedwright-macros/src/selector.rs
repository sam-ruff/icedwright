//! `sel!`: the literal is parsed by the locator crate's selector parser, which also compiles
//! its regexes, and the AST is emitted as constructor calls, so nothing is parsed at run time.

use icedwright_locator::__private::{
    AstAttribute, AstEngine, AstRelation, AstStep, AstText, AstTextKind, SelectorAst, parse,
};
use icedwright_types::{Role, StateName, StateValue};
use proc_macro2::{Ident, Literal, Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::LitStr;

use crate::split;

/// `sel_impl!($crate, "..")`.
pub fn expand(tokens: TokenStream) -> syn::Result<TokenStream> {
    let (krate, rest) = split::krate(tokens)?;
    let literal: LitStr = syn::parse2(rest).map_err(|e| {
        syn::Error::new(
            e.span(),
            "sel! takes one string literal, such as sel!(\"role=button\")",
        )
    })?;
    // The parser also compiles every regex, so an invalid one fails here too.
    let ast =
        parse(&literal.value()).map_err(|e| syn::Error::new(literal.span(), e.to_string()))?;
    let p = quote!(#krate::__private::locator);
    let role = match ast.result_role() {
        Some(role) => {
            let ty = ident(role.type_name());
            quote!(#p::role::#ty)
        }
        None => quote!(#p::role::AnyRole),
    };
    let ast = Emit { p: &p }.selector(&ast)?;
    // Spanned on the literal, so a role mismatch points at the selector.
    let value = quote_spanned!(literal.span()=> value);
    Ok(quote!({
        let #value = #p::build::<#role>(&#ast);
        #value
    }))
}

fn ident(name: &str) -> Ident {
    Ident::new(name, Span::call_site())
}

/// The variant of a state, from the name selectors and YAML use.
fn state_variant(state: StateName) -> Ident {
    let name = state.name();
    let mut chars = name.chars();
    let variant: String = chars
        .next()
        .map(|first| first.to_ascii_uppercase())
        .into_iter()
        .chain(chars)
        .collect();
    ident(&variant)
}

struct Emit<'a> {
    p: &'a TokenStream,
}

impl Emit<'_> {
    fn selector(&self, ast: &SelectorAst) -> syn::Result<TokenStream> {
        let p = self.p;
        let steps = ast
            .steps
            .iter()
            .map(|step| self.step(step))
            .collect::<syn::Result<Vec<_>>>()?;
        Ok(quote!(#p::SelectorAst { steps: ::std::vec![#(#steps),*] }))
    }

    fn step(&self, step: &AstStep) -> syn::Result<TokenStream> {
        let p = self.p;
        Ok(match step {
            AstStep::Scope { engine, attributes } => {
                let engine = self.engine(engine);
                let attributes = self.attributes(attributes);
                quote!(#p::AstStep::Scope { engine: #engine, attributes: #attributes })
            }
            AstStep::HasText { negate, text } => {
                let text = self.text(text);
                quote!(#p::AstStep::HasText { negate: #negate, text: #text })
            }
            AstStep::Has { negate, inner } => {
                let inner = self.selector(inner)?;
                quote!(#p::AstStep::Has { negate: #negate, inner: #inner })
            }
            AstStep::And(inner) => {
                let inner = self.selector(inner)?;
                quote!(#p::AstStep::And(#inner))
            }
            AstStep::Or(inner) => {
                let inner = self.selector(inner)?;
                quote!(#p::AstStep::Or(#inner))
            }
            AstStep::Layout {
                relation,
                anchor,
                distance,
            } => {
                let relation = ident(match relation {
                    AstRelation::RightOf => "RightOf",
                    AstRelation::LeftOf => "LeftOf",
                    AstRelation::Above => "Above",
                    AstRelation::Below => "Below",
                    AstRelation::Near => "Near",
                });
                let anchor = self.selector(anchor)?;
                let distance = match distance {
                    Some(d) if d.is_finite() => {
                        let d = Literal::f32_suffixed(*d);
                        quote!(::core::option::Option::Some(#d))
                    }
                    Some(_) => {
                        return Err(syn::Error::new(
                            Span::call_site(),
                            "a `near` distance must be a finite number",
                        ));
                    }
                    None => quote!(::core::option::Option::None),
                };
                quote!(#p::AstStep::Layout {
                    relation: #p::AstRelation::#relation,
                    anchor: #anchor,
                    distance: #distance,
                })
            }
            AstStep::Visible(on) => quote!(#p::AstStep::Visible(#on)),
            AstStep::AsRole { role, attributes } => {
                let role = self.role(*role);
                let attributes = self.attributes(attributes);
                quote!(#p::AstStep::AsRole { role: #role, attributes: #attributes })
            }
            AstStep::First => quote!(#p::AstStep::First),
            AstStep::Last => quote!(#p::AstStep::Last),
            AstStep::Nth(n) => {
                let n = Literal::usize_suffixed(*n);
                quote!(#p::AstStep::Nth(#n))
            }
        })
    }

    fn role(&self, role: Role) -> TokenStream {
        let p = self.p;
        let variant = ident(role.type_name());
        quote!(#p::Role::#variant)
    }

    fn string(text: &str) -> TokenStream {
        quote!(::std::string::String::from(#text))
    }

    fn engine(&self, engine: &AstEngine) -> TokenStream {
        let p = self.p;
        match engine {
            AstEngine::Page => quote!(#p::AstEngine::Page),
            AstEngine::Role(role) => {
                let role = self.role(*role);
                quote!(#p::AstEngine::Role(#role))
            }
            AstEngine::Text(text) => {
                let text = self.text(text);
                quote!(#p::AstEngine::Text(#text))
            }
            AstEngine::Label(text) => {
                let text = self.text(text);
                quote!(#p::AstEngine::Label(#text))
            }
            AstEngine::Placeholder(text) => {
                let text = self.text(text);
                quote!(#p::AstEngine::Placeholder(#text))
            }
            AstEngine::Tooltip(text) => {
                let text = self.text(text);
                quote!(#p::AstEngine::Tooltip(#text))
            }
            AstEngine::TestId(id) => {
                let id = Self::string(id);
                quote!(#p::AstEngine::TestId(#id))
            }
            AstEngine::WidgetId(id) => {
                let id = Self::string(id);
                quote!(#p::AstEngine::WidgetId(#id))
            }
            AstEngine::Type(kind) => {
                let kind = Self::string(kind);
                quote!(#p::AstEngine::Type(#kind))
            }
        }
    }

    fn attributes(&self, attributes: &[AstAttribute]) -> TokenStream {
        let p = self.p;
        let each = attributes.iter().map(|attribute| match attribute {
            AstAttribute::Name(text) => {
                let text = self.text(text);
                quote!(#p::AstAttribute::Name(#text))
            }
            AstAttribute::Description(text) => {
                let text = self.text(text);
                quote!(#p::AstAttribute::Description(#text))
            }
            AstAttribute::Level(level) => {
                let level = Literal::u16_suffixed(*level);
                quote!(#p::AstAttribute::Level(#level))
            }
            AstAttribute::IncludeHidden(on) => quote!(#p::AstAttribute::IncludeHidden(#on)),
            AstAttribute::State(state, value) => {
                let state = state_variant(*state);
                let value = match value {
                    StateValue::Bool(on) => quote!(#p::StateValue::Bool(#on)),
                    StateValue::Mixed => quote!(#p::StateValue::Mixed),
                };
                quote!(#p::AstAttribute::State(#p::StateName::#state, #value))
            }
        });
        quote!(::std::vec![#(#each),*])
    }

    fn text(&self, text: &AstText) -> TokenStream {
        let p = self.p;
        let kind = ident(match text.kind {
            AstTextKind::Whole => "Whole",
            AstTextKind::Contains => "Contains",
            AstTextKind::Regex => "Regex",
        });
        let literal = Self::string(&text.text);
        let AstText {
            ignore_case,
            preserve_whitespace,
            multi_line,
            dot_all,
            verbose,
            ..
        } = text;
        quote!(#p::AstText {
            kind: #p::AstTextKind::#kind,
            text: #literal,
            ignore_case: #ignore_case,
            preserve_whitespace: #preserve_whitespace,
            multi_line: #multi_line,
            dot_all: #dot_all,
            verbose: #verbose,
        })
    }
}

#[cfg(test)]
mod tests {
    use icedwright_types::StateName;
    use quote::quote;

    use super::{expand, state_variant};

    #[test]
    fn every_state_name_maps_to_its_variant() {
        for state in StateName::ALL {
            assert_eq!(state_variant(*state).to_string(), format!("{state:?}"));
        }
    }

    #[test]
    fn the_result_type_comes_from_the_last_role() {
        let typed = expand(quote!(krate, "role=button[name=\"Save\"]"))
            .unwrap()
            .to_string();
        assert!(
            typed.contains("build :: < krate :: __private :: locator :: role :: Button >"),
            "{typed}"
        );
        let narrowed = expand(quote!(krate, "text=\"Show\" >> as-role=checkbox"))
            .unwrap()
            .to_string();
        assert!(narrowed.contains("role :: CheckBox >"), "{narrowed}");
        let untyped = expand(quote!(krate, "role=list >> text=\"x\""))
            .unwrap()
            .to_string();
        assert!(untyped.contains("role :: AnyRole >"), "{untyped}");
        let page = expand(quote!(krate, "page[name=\"Todo\"]"))
            .unwrap()
            .to_string();
        assert!(page.contains("AstEngine :: Page"), "{page}");
        assert!(page.contains("role :: Window >"), "{page}");
    }

    #[test]
    fn every_step_kind_expands() {
        let all = r#"test-id="list" >> role=listitem[name=/Buy/i][checked=mixed][level=2] >> has-text="milk" >> has=(role=button) >> right-of=(text="x") >> near=(text="y"),40 >> visible=true >> nth=1"#;
        let out = expand(quote!(krate, #all)).unwrap().to_string();
        for part in [
            "TestId",
            "AstTextKind :: Regex",
            "StateValue :: Mixed",
            "Level (2u16)",
            "HasText",
            "Has {",
            "RightOf",
            "Some (40f32)",
            "Visible (true)",
            "Nth (1usize)",
        ] {
            assert!(out.contains(part), "missing {part} in {out}");
        }
    }

    #[test]
    fn mistakes_carry_the_parser_message() {
        let unknown = expand(quote!(krate, "role=buton")).unwrap_err().to_string();
        assert!(unknown.contains("unknown role"), "{unknown}");
        let regex = expand(quote!(krate, "text=/(/")).unwrap_err().to_string();
        assert!(regex.contains("invalid regex"), "{regex}");
        let not_literal = expand(quote!(krate, selector)).unwrap_err().to_string();
        assert!(not_literal.contains("one string literal"), "{not_literal}");
    }
}
