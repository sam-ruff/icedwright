//! `#[icedwright::test]`, `#[icedwright::suite]` and `icedwright::matrix!`, each a pure
//! function from tokens to tokens so the expansion can be tested without a compiler.

mod args;
mod axis;
mod expand;
mod plan;

use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Item, ItemFn, ItemMod, parenthesized};

use args::{Args, Matrix, MatrixSource, NamedMatrix};

/// `test`, or its error followed by the function unchanged, so a mistake in the attribute is
/// the only error and the function's imports still count as used.
pub fn test_or_error(attr: TokenStream, item: TokenStream) -> TokenStream {
    match test(attr, item.clone()) {
        Ok(tokens) => tokens,
        Err(error) => {
            let mut out = error.into_compile_error();
            if let Ok(mut function) = syn::parse2::<ItemFn>(item) {
                function.sig.asyncness = None;
                out.extend(quote!(#[allow(dead_code)] #function));
            }
            out
        }
    }
}

/// `#[icedwright::test(attr)] item`.
pub fn test(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let args: Args = syn::parse2(attr)?;
    let item: ItemFn = syn::parse2(item)?;
    expand::test(args, item)
}

/// `#[icedwright::suite(attr)] mod name { .. }`: every `#[icedwright::test]` inside takes the
/// suite's settings wherever it gives none of its own.
pub fn suite(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let args: Args = syn::parse2(attr)?;
    let module: ItemMod = syn::parse2(item)?;
    let module = suite_module(&args, module)?;
    Ok(quote!(#module))
}

fn suite_module(suite: &Args, mut module: ItemMod) -> syn::Result<ItemMod> {
    let Some((brace, items)) = module.content.take() else {
        return Err(syn::Error::new_spanned(
            &module,
            "`#[icedwright::suite]` works on inline modules only, `mod name { .. }`, because \
             attributes on file modules are unstable",
        ));
    };
    let krate = expand::krate(suite);
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(match item {
            Item::Fn(mut function) => match take_attr(&mut function.attrs, &krate, "test")? {
                Some(own) => {
                    let tokens = expand::test(own.or(suite), function)?;
                    Item::Verbatim(tokens)
                }
                None => Item::Fn(function),
            },
            Item::Mod(mut inner) if inner.content.is_some() => {
                let nested = match take_attr(&mut inner.attrs, &krate, "suite")? {
                    Some(own) => own.or(suite),
                    None => suite.clone(),
                };
                Item::Mod(suite_module(&nested, inner)?)
            }
            other => other,
        });
    }
    module.content = Some((brace, out));
    Ok(module)
}

/// Removes `#[icedwright::<name>(..)]` from `attrs` and returns its arguments.
fn take_attr(
    attrs: &mut Vec<Attribute>,
    krate: &TokenStream,
    name: &str,
) -> syn::Result<Option<Args>> {
    let krate = krate.to_string().replace(' ', "");
    let krate = krate.trim_start_matches("::");
    let Some(index) = attrs.iter().position(|attr| {
        let path = attr.path();
        let Some(last) = path.segments.last() else {
            return false;
        };
        let prefix: Vec<String> = path
            .segments
            .iter()
            .take(path.segments.len() - 1)
            .map(|segment| segment.ident.to_string())
            .collect();
        last.ident == name && !prefix.is_empty() && prefix.join("::") == krate
    }) else {
        return Ok(None);
    };
    let attr = attrs.remove(index);
    match &attr.meta {
        syn::Meta::Path(_) => Ok(Some(Args::default())),
        _ => attr.parse_args().map(Some),
    }
}

/// `icedwright::matrix! { pub name = sizes(..), themes(..) }`: checks the axes now and
/// defines a `macro_rules!` macro that hands them to the attribute's expansion.
pub fn matrix(input: TokenStream) -> syn::Result<TokenStream> {
    let named: NamedMatrix = syn::parse2(input)?;
    plan::plan(&named.matrix)?;
    let krate = match &named.krate {
        Some(path) => quote!(#path),
        None => quote!(::icedwright),
    };
    let name = &named.name;
    let tokens = &named.matrix.tokens;
    // Each value as written, so its paths resolve, and count as used, where it is defined.
    let checks = named
        .matrix
        .axes
        .iter()
        .flat_map(|(_, values)| values)
        .map(|value| value.written(&krate));
    let export = if named.public {
        quote!(#[allow(unused_imports)] pub(crate) use #name;)
    } else {
        quote!(#[allow(unused_imports)] use #name;)
    };
    Ok(quote! {
        macro_rules! #name {
            ([$($args:tt)*] $($item:tt)*) => {
                #krate::__private::testing::test_with_matrix! { ($($args)*) (#tokens) $($item)* }
            };
        }
        #export
        const _: () = { #(let _ = #checks;)* };
    })
}

/// What a named matrix's macro passes back: the test's own options, the axes, the function.
struct WithMatrix {
    args: Args,
    matrix: Matrix,
    item: ItemFn,
}

impl Parse for WithMatrix {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let args;
        parenthesized!(args in input);
        let args: Args = args.parse()?;
        let matrix;
        parenthesized!(matrix in input);
        let matrix: Matrix = matrix.parse()?;
        let item = input.parse()?;
        Ok(Self { args, matrix, item })
    }
}

/// `test_with_matrix! { (options) (axes) fn .. }`.
pub fn with_matrix(input: TokenStream) -> syn::Result<TokenStream> {
    let WithMatrix {
        mut args,
        mut matrix,
        item,
    } = syn::parse2(input)?;
    matrix.named = true;
    args.matrix = Some(MatrixSource::Inline(matrix));
    expand::test(args, item)
}

#[cfg(test)]
mod tests;
