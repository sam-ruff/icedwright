//! The arguments of `#[icedwright::test(..)]`, `#[icedwright::suite(..)]` and the body of a
//! `matrix(..)`.

use proc_macro2::{Span, TokenStream};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, Path, Token, parenthesized};

use super::axis::{self, Axis, Value};

/// What a test or a suite asked for. Every field is optional so a suite's settings can fill
/// the gaps a test leaves.
#[derive(Debug, Clone, Default)]
pub struct Args {
    pub app: Option<Path>,
    /// The `config` key, kept for its span, and the function.
    pub config: Option<(Ident, Path)>,
    pub matrix: Option<MatrixSource>,
    pub krate: Option<Path>,
}

#[derive(Debug, Clone)]
pub enum MatrixSource {
    Inline(Matrix),
    /// A matrix defined with `icedwright::matrix!`.
    Named(Path),
}

/// A validated `matrix(..)` body.
#[derive(Debug, Clone)]
pub struct Matrix {
    /// The values of each axis that was listed, in axis order.
    pub axes: Vec<(Axis, Vec<Value>)>,
    pub excludes: Vec<Vec<Value>>,
    pub pairwise: bool,
    /// The tokens as written, which a named matrix hands back to the attribute.
    pub tokens: TokenStream,
    pub span: Span,
    /// Handed back by a named matrix, whose paths may not resolve where the test is.
    pub named: bool,
}

impl Matrix {
    pub fn values(&self, axis: Axis) -> Option<&[Value]> {
        self.axes
            .iter()
            .find(|(listed, _)| *listed == axis)
            .map(|(_, values)| values.as_slice())
    }
}

impl Args {
    /// This test's settings, with the suite's filling whatever the test left out.
    pub fn or(self, suite: &Args) -> Args {
        Args {
            app: self.app.or_else(|| suite.app.clone()),
            config: self.config.or_else(|| suite.config.clone()),
            matrix: self.matrix.or_else(|| suite.matrix.clone()),
            krate: self.krate.or_else(|| suite.krate.clone()),
        }
    }
}

const OPTIONS: &str = "expected `app`, `config`, `matrix` or `crate`";

impl Parse for Args {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut args = Args::default();
        while !input.is_empty() {
            let key = Ident::parse_any(input)?;
            let name = key.to_string();
            match name.as_str() {
                "app" => {
                    once(args.app.is_some(), &key)?;
                    input.parse::<Token![=]>()?;
                    args.app = Some(input.parse()?);
                }
                "config" => {
                    once(args.config.is_some(), &key)?;
                    input.parse::<Token![=]>()?;
                    args.config = Some((key, input.parse()?));
                }
                "crate" => {
                    once(args.krate.is_some(), &key)?;
                    input.parse::<Token![=]>()?;
                    args.krate = Some(input.parse()?);
                }
                "matrix" => {
                    once(args.matrix.is_some(), &key)?;
                    if input.peek(Token![=]) {
                        input.parse::<Token![=]>()?;
                        args.matrix = Some(MatrixSource::Named(input.parse()?));
                    } else {
                        let content;
                        parenthesized!(content in input);
                        args.matrix = Some(MatrixSource::Inline(content.parse()?));
                    }
                }
                "retries" => {
                    return Err(syn::Error::new(
                        key.span(),
                        "icedwright never retries a test: one that passes on a second attempt \
                         is flaky, and the race behind it needs fixing. See \"Running in CI\" \
                         in the icedwright docs",
                    ));
                }
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        format!("unknown option `{name}`; {OPTIONS}"),
                    ));
                }
            }
            if input.is_empty() {
                break;
            }
            input.parse::<Token![,]>()?;
        }
        Ok(args)
    }
}

fn once(given: bool, key: &Ident) -> syn::Result<()> {
    if given {
        return Err(syn::Error::new(
            key.span(),
            format!("`{key}` is given more than once"),
        ));
    }
    Ok(())
}

const AXES: &str = "expected `sizes`, `themes`, `scales`, `locales`, `exclude` or `pairwise`";

impl Parse for Matrix {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let tokens: TokenStream = input.fork().parse()?;
        let span = input.span();
        let mut matrix = Matrix {
            axes: Vec::new(),
            excludes: Vec::new(),
            pairwise: false,
            tokens,
            span,
            named: false,
        };
        let mut excludes: Vec<(Span, Vec<Value>)> = Vec::new();
        while !input.is_empty() {
            let key = Ident::parse_any(input)?;
            let name = key.to_string();
            if name == "pairwise" {
                once(matrix.pairwise, &key)?;
                matrix.pairwise = true;
            } else if name == "exclude" {
                let values = values(input)?;
                excludes.push((key.span(), values));
            } else if let Some(axis) = Axis::from_key(&name) {
                if matrix.values(axis).is_some() {
                    return Err(syn::Error::new(
                        key.span(),
                        format!("`{name}` is given more than once"),
                    ));
                }
                let values = values(input)?;
                if values.is_empty() {
                    return Err(syn::Error::new(
                        key.span(),
                        format!("`{name}()` needs at least one value"),
                    ));
                }
                listed(axis, &values)?;
                matrix.axes.push((axis, values));
            } else {
                return Err(syn::Error::new(
                    key.span(),
                    format!("unknown matrix axis `{name}`; {AXES}"),
                ));
            }
            if input.is_empty() {
                break;
            }
            input.parse::<Token![,]>()?;
        }
        if matrix.axes.is_empty() {
            return Err(syn::Error::new(
                span,
                "the matrix lists no axis; leave `matrix` out for a single test",
            ));
        }
        matrix.axes.sort_by_key(|(axis, _)| *axis);
        for (span, values) in excludes {
            matrix.excludes.push(excluded(&matrix, span, values)?);
        }
        Ok(matrix)
    }
}

fn values(input: ParseStream<'_>) -> syn::Result<Vec<Value>> {
    let content;
    parenthesized!(content in input);
    let exprs = Punctuated::<Expr, Token![,]>::parse_terminated(&content)?;
    exprs.iter().map(axis::parse).collect()
}

/// Every value belongs to the axis it is listed under, once.
fn listed(axis: Axis, values: &[Value]) -> syn::Result<()> {
    for (index, value) in values.iter().enumerate() {
        if value.axis() != axis {
            return Err(syn::Error::new(
                value.span,
                format!(
                    "this is a value of `{}`, not `{}`",
                    value.axis().key(),
                    axis.key()
                ),
            ));
        }
        if values[..index].iter().any(|earlier| earlier.same(value)) {
            return Err(syn::Error::new(
                value.span,
                format!(
                    "two values of `{}` would both name tests `{}`",
                    axis.key(),
                    value.name()
                ),
            ));
        }
    }
    Ok(())
}

/// An `exclude(..)` names at most one value per axis, each one the matrix lists.
fn excluded(matrix: &Matrix, span: Span, values: Vec<Value>) -> syn::Result<Vec<Value>> {
    if values.is_empty() {
        return Err(syn::Error::new(
            span,
            "`exclude()` needs at least one value",
        ));
    }
    for (index, value) in values.iter().enumerate() {
        let listed = matrix.values(value.axis()).unwrap_or_default();
        if !listed.iter().any(|known| known.same(value)) {
            return Err(syn::Error::new(
                value.span,
                format!(
                    "`exclude` names a value `{}` does not list",
                    value.axis().key()
                ),
            ));
        }
        if values[..index]
            .iter()
            .any(|earlier| earlier.axis() == value.axis())
        {
            return Err(syn::Error::new(
                value.span,
                "an `exclude` takes one value per axis; write two `exclude(..)` entries",
            ));
        }
    }
    Ok(values)
}

/// `pub name = sizes(..), themes(..)`, the input of `icedwright::matrix!`.
#[derive(Debug)]
pub struct NamedMatrix {
    pub krate: Option<Path>,
    pub public: bool,
    pub name: Ident,
    pub matrix: Matrix,
}

impl Parse for NamedMatrix {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut krate = None;
        if input.peek(Token![crate]) && input.peek2(Token![=]) {
            input.parse::<Token![crate]>()?;
            input.parse::<Token![=]>()?;
            krate = Some(input.parse()?);
            input.parse::<Token![;]>()?;
        }
        let public = input.peek(Token![pub]);
        if public {
            input.parse::<Token![pub]>()?;
        }
        let name: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        let matrix = input.parse()?;
        Ok(NamedMatrix {
            krate,
            public,
            name,
            matrix,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    fn args(tokens: TokenStream) -> syn::Result<Args> {
        syn::parse2(tokens)
    }

    fn error(tokens: TokenStream) -> String {
        args(tokens).unwrap_err().to_string()
    }

    #[test]
    fn reads_every_option() {
        let parsed = args(quote!(
            app = launch,
            config = configure,
            crate = ::renamed,
            matrix(
                themes(Theme::Light, Theme::Dark),
                sizes(Size::Phone),
                pairwise
            )
        ))
        .unwrap();
        assert!(parsed.app.is_some());
        assert!(parsed.config.is_some());
        assert!(parsed.krate.is_some());
        let Some(MatrixSource::Inline(matrix)) = parsed.matrix else {
            panic!("an inline matrix")
        };
        assert!(matrix.pairwise);
        let axes: Vec<Axis> = matrix.axes.iter().map(|(axis, _)| *axis).collect();
        assert_eq!(axes, vec![Axis::Size, Axis::Theme]);
    }

    #[test]
    fn a_named_matrix_is_a_path() {
        let parsed = args(quote!(matrix = common::phones)).unwrap();
        assert!(matches!(parsed.matrix, Some(MatrixSource::Named(_))));
    }

    #[test]
    fn retries_are_refused() {
        assert!(error(quote!(retries = 2)).starts_with("icedwright never retries"));
    }

    #[test]
    fn unknown_keys_and_axes_are_errors() {
        assert_eq!(
            error(quote!(timeout = 5)),
            "unknown option `timeout`; expected `app`, `config`, `matrix` or `crate`"
        );
        assert_eq!(
            error(quote!(matrix(colours(Theme::Dark)))),
            "unknown matrix axis `colours`; expected `sizes`, `themes`, `scales`, `locales`, \
             `exclude` or `pairwise`"
        );
        assert_eq!(
            error(quote!(app = a, app = b)),
            "`app` is given more than once"
        );
        assert_eq!(
            error(quote!(matrix(themes(Theme::Dark), themes(Theme::Light)))),
            "`themes` is given more than once"
        );
        assert_eq!(
            error(quote!(matrix())),
            "the matrix lists no axis; leave `matrix` out for a single test"
        );
    }

    #[test]
    fn a_value_in_the_wrong_axis_is_an_error() {
        assert_eq!(
            error(quote!(matrix(themes(Size::Phone)))),
            "this is a value of `sizes`, not `themes`"
        );
    }

    #[test]
    fn duplicate_values_are_an_error() {
        assert_eq!(
            error(quote!(matrix(scales(
                ScaleFactor::X1_25,
                ScaleFactor::new(1.25)
            )))),
            "two values of `scales` would both name tests `x1_25`"
        );
        assert_eq!(
            error(quote!(matrix(locales("en-gb", Locale::EN_GB)))),
            "two values of `locales` would both name tests `en_gb`"
        );
    }

    #[test]
    fn excludes_name_listed_values_once_per_axis() {
        let parsed = args(quote!(matrix(
            sizes(Size::Phone, Size::Desktop),
            scales(ScaleFactor::ONE, ScaleFactor::TWO),
            exclude(Size::Phone, ScaleFactor::TWO)
        )))
        .unwrap();
        let Some(MatrixSource::Inline(matrix)) = parsed.matrix else {
            panic!("an inline matrix")
        };
        assert_eq!(matrix.excludes.len(), 1);
        assert_eq!(
            error(quote!(matrix(sizes(Size::Phone), exclude(Size::Tablet)))),
            "`exclude` names a value `sizes` does not list"
        );
        assert_eq!(
            error(quote!(matrix(
                sizes(Size::Phone, Size::Tablet),
                exclude(Size::Phone, Size::Tablet)
            ))),
            "an `exclude` takes one value per axis; write two `exclude(..)` entries"
        );
    }

    #[test]
    fn a_suite_fills_what_a_test_leaves_out() {
        let suite = args(quote!(app = suite_app, config = suite_config)).unwrap();
        let test = args(quote!(app = test_app)).unwrap().or(&suite);
        let app = test.app.unwrap();
        assert_eq!(quote!(#app).to_string(), "test_app");
        let (_, config) = test.config.unwrap();
        assert_eq!(quote!(#config).to_string(), "suite_config");
    }

    #[test]
    fn a_named_matrix_reads_its_visibility_and_name() {
        let named: NamedMatrix =
            syn::parse2(quote!(pub phones = sizes(Size::Phone, Size::Tablet))).unwrap();
        assert!(named.public);
        assert_eq!(named.name.to_string(), "phones");
        assert_eq!(named.matrix.values(Axis::Size).unwrap().len(), 2);
    }
}
