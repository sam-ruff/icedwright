//! The expansion of one `#[icedwright::test]` function: a private body and one `#[test]` per
//! combination, which call `$crate::__private::testing`.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Attribute, FnArg, Ident, ItemFn, Pat, Path, ReturnType, Type};

use super::args::{Args, MatrixSource};
use super::axis::Axis;
use super::plan::{Combination, plan};

/// How the body receives one parameter.
enum Param {
    Harness,
    /// `&T`.
    Shared(Type),
    /// `T`, cloned from the fixture.
    Cloned(Type),
}

impl Param {
    fn fixture(&self) -> Option<&Type> {
        match self {
            Param::Harness => None,
            Param::Shared(ty) | Param::Cloned(ty) => Some(ty),
        }
    }
}

/// The crate path the expansion names, `::icedwright` unless `crate = path` says otherwise.
pub fn krate(args: &Args) -> TokenStream {
    match &args.krate {
        Some(path) => path.to_token_stream(),
        None => quote!(::icedwright),
    }
}

/// Expands one test. `args` already holds the suite's settings.
pub fn test(args: Args, item: ItemFn) -> syn::Result<TokenStream> {
    if let Some(asyncness) = &item.sig.asyncness {
        return Err(syn::Error::new(
            asyncness.span(),
            "an icedwright test is a plain synchronous function: the harness blocks on its \
             own runtime, so remove `async` and call harness methods without `.await`",
        ));
    }
    if let Some(MatrixSource::Named(path)) = &args.matrix {
        return Ok(named_matrix_call(&args, path, &item));
    }
    check_output(&item)?;
    let params = params(&item)?;
    if args.app.is_none() {
        if let Some((key, _)) = &args.config {
            return Err(syn::Error::new(
                key.span(),
                "`config` changes the harness configuration, so it needs `app = ...` on the \
                 test or its suite",
            ));
        }
        let harness = item
            .sig
            .inputs
            .iter()
            .zip(&params)
            .find_map(|(arg, param)| matches!(param, Param::Harness).then_some(arg));
        if let Some(FnArg::Typed(typed)) = harness {
            return Err(syn::Error::new(
                type_span(&typed.ty),
                "a `&mut Harness<..>` parameter needs `app = ...` on the test or its suite, \
                 so the macro knows which program to boot",
            ));
        }
    }
    let k = krate(&args);
    let name = item.sig.ident.clone();
    let body_name = format_ident!("__icedwright_body_{}", name);
    let (copied, kept) = split_attrs(&item.attrs);
    let should_panic = copied
        .iter()
        .any(|attr| attr.path().is_ident("should_panic"));
    let cfgs: Vec<&Attribute> = kept
        .iter()
        .copied()
        .filter(|attr| attr.path().is_ident("cfg"))
        .collect();

    let mut body = item.clone();
    body.sig.ident = body_name.clone();
    body.vis = syn::Visibility::Inherited;
    body.attrs = kept.into_iter().cloned().collect();
    // Under `cfg(test)` the body is test code, which lints such as clippy's `unwrap_used`
    // recognise; outside it, nothing calls the body, which is still type-checked.
    let mut unused = body.clone();
    body.attrs.push(syn::parse_quote!(#[cfg(test)]));
    unused.attrs.push(syn::parse_quote!(#[cfg(not(test))]));
    unused.attrs.push(syn::parse_quote!(#[allow(dead_code)]));
    let checks = fixture_checks(&k, &params);
    let app_check = args.app.as_ref().map(|app| {
        let t = quote!(#k::__private::testing);
        quote! {
            // Outside the `#[test]`, so a bad `app` fails every build, not only test builds.
            const _: fn() = || #t::assert_app(#app);
        }
    });
    let inner = inner(&k, &args, &params, &body_name);

    let generated = match &args.matrix {
        Some(MatrixSource::Inline(matrix)) => {
            let plan = plan(matrix)?;
            // Each value as written, outside the `#[test]`s, so every build resolves it.
            let written = matrix
                .axes
                .iter()
                .flat_map(|(_, values)| values)
                .chain(matrix.excludes.iter().flatten())
                .filter(|_| !matrix.named)
                .map(|value| value.written(&k));
            let tests = plan.combinations.iter().map(|combination| {
                let ident = test_ident(&combination.name);
                let env = env_tokens(&k, Some(combination), !matrix.named);
                one_test(
                    &k,
                    &ident,
                    &combination.name,
                    &env,
                    &inner,
                    &copied,
                    should_panic,
                )
            });
            let doc = format!(
                "{} generated test{} of a {}{}.",
                plan.combinations.len(),
                if plan.combinations.len() == 1 {
                    ""
                } else {
                    "s"
                },
                plan.product,
                if matrix.pairwise {
                    "-combination matrix, chosen pairwise"
                } else {
                    "-combination matrix"
                }
            );
            quote! {
                const _: () = { #(let _ = #written;)* };
                #(#cfgs)*
                #[doc = #doc]
                mod #name {
                    #[allow(unused_imports)]
                    use super::*;
                    #(#tests)*
                }
            }
        }
        _ => {
            let env = env_tokens(&k, None, false);
            let label = name.to_string();
            let test = one_test(&k, &name, &label, &env, &inner, &copied, should_panic);
            quote!(#(#cfgs)* #test)
        }
    };
    Ok(quote! {
        #body
        #unused
        #checks
        #app_check
        #generated
    })
}

/// `matrix = name`: hand the test to the `macro_rules!` macro `icedwright::matrix!` defined,
/// which calls the attribute's expansion again with the axes written in.
fn named_matrix_call(args: &Args, path: &Path, item: &ItemFn) -> TokenStream {
    let mut forwarded = Vec::new();
    if let Some(app) = &args.app {
        forwarded.push(quote!(app = #app));
    }
    if let Some((_, config)) = &args.config {
        forwarded.push(quote!(config = #config));
    }
    if let Some(krate) = &args.krate {
        forwarded.push(quote!(crate = #krate));
    }
    quote!(#path! { [#(#forwarded),*] #item })
}

/// Attributes every generated test carries, and those that stay on the body.
fn split_attrs(attrs: &[Attribute]) -> (Vec<&Attribute>, Vec<&Attribute>) {
    attrs
        .iter()
        .partition(|attr| attr.path().is_ident("ignore") || attr.path().is_ident("should_panic"))
}

fn params(item: &ItemFn) -> syn::Result<Vec<Param>> {
    let mut seen = BTreeSet::new();
    let mut harness = false;
    let mut out = Vec::new();
    for arg in &item.sig.inputs {
        let FnArg::Typed(typed) = arg else {
            return Err(syn::Error::new(arg.span(), "a test takes no `self`"));
        };
        if !matches!(&*typed.pat, Pat::Ident(_) | Pat::Wild(_)) {
            return Err(syn::Error::new(
                typed.pat.span(),
                "name each test parameter, such as `dir: &TempDir`",
            ));
        }
        let span = type_span(&typed.ty);
        let param = match &*typed.ty {
            Type::Reference(reference) if is_harness(&reference.elem) => {
                if reference.mutability.is_none() {
                    return Err(syn::Error::new(
                        span,
                        "take the harness as `&mut Harness<..>`",
                    ));
                }
                if harness {
                    return Err(syn::Error::new(
                        span,
                        "a test boots one harness; take it once",
                    ));
                }
                harness = true;
                Param::Harness
            }
            Type::Reference(reference) if reference.mutability.is_some() => {
                return Err(syn::Error::new(
                    span,
                    "fixtures are shared between the program and the test; take `&T`",
                ));
            }
            Type::Reference(reference) => Param::Shared((*reference.elem).clone()),
            ty => Param::Cloned(ty.clone()),
        };
        if let Some(ty) = param.fixture() {
            let key = ty.to_token_stream().to_string();
            if !seen.insert(key) {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "`{}` is already a parameter of this test; each fixture is built once \
                         per test, so take it once",
                        ty.to_token_stream().to_string().replace(' ', "")
                    ),
                ));
            }
        }
        out.push(param);
    }
    Ok(out)
}

/// Where an error about a parameter's type points: the named type, past any `&` or `&mut`.
fn type_span(ty: &Type) -> Span {
    match ty {
        Type::Reference(reference) => reference.elem.span(),
        other => other.span(),
    }
}

fn is_harness(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };
    path.qself.is_none()
        && path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Harness")
}

/// One `assert_fixture` per fixture parameter, spanned on its type.
fn fixture_checks(k: &TokenStream, params: &[Param]) -> TokenStream {
    let checks = params
        .iter()
        .filter_map(Param::fixture)
        .map(|ty| quote_spanned!(ty.span()=> #k::__private::testing::assert_fixture::<#ty>();));
    quote!(const _: () = { #(#checks)* };)
}

fn inner(k: &TokenStream, args: &Args, params: &[Param], body: &Ident) -> TokenStream {
    let t = quote!(#k::__private::testing);
    let ctx = Ident::new("__icedwright_ctx", Span::call_site());
    let ui = Ident::new("__icedwright_ui", Span::call_site());
    let prepare = params
        .iter()
        .filter_map(Param::fixture)
        .map(|ty| quote_spanned!(ty.span()=> #ctx.prepare::<#ty>()?;));
    let call_args = params.iter().map(|param| match param {
        Param::Harness => quote!(&mut #ui),
        Param::Shared(ty) => quote_spanned!(ty.span()=> #ctx.get::<#ty>()?),
        Param::Cloned(ty) => {
            quote_spanned!(ty.span()=> ::core::clone::Clone::clone(#ctx.get::<#ty>()?))
        }
    });
    let call = quote! {
        let __icedwright_caught = #ctx.call(|#ctx| {
            #t::IntoResult::into_result(#body(#(#call_args),*))
        });
    };
    let Some(app) = &args.app else {
        return quote! {
            #(#prepare)*
            #ctx.start_bare()?;
            #call
            #ctx.finish_bare(__icedwright_caught)
        };
    };
    let config = args
        .config
        .as_ref()
        .map(|(_, config)| quote!(let __icedwright_config = #config(__icedwright_config);));
    quote! {
        #(#prepare)*
        let __icedwright_program = #t::launch(#app, #ctx)?;
        let __icedwright_config = #t::config_for(&__icedwright_program, #ctx);
        #config
        let mut #ui = #ctx.boot(__icedwright_program, __icedwright_config)?;
        #call
        let __icedwright_messages = {
            #[allow(unused_imports)]
            use #t::{KnownMessages as _, UnknownMessages as _};
            (&&#t::MessageProbe(&#ui)).known_messages()
        };
        #ctx.finish(#ui, __icedwright_messages, __icedwright_caught)
    }
}

/// The environment of one combination; axes the matrix leaves out take their defaults. With
/// `as_written`, values keep the user's paths, so the compiler resolves and type-checks them
/// again.
fn env_tokens(k: &TokenStream, combination: Option<&Combination>, as_written: bool) -> TokenStream {
    let t = quote!(#k::__private::testing);
    let value = |axis: Axis| {
        combination
            .and_then(|c| c.values.iter().find(|value| value.axis() == axis))
            .map(|value| {
                if as_written {
                    value.written(k)
                } else {
                    value.tokens(k)
                }
            })
    };
    let size = match value(Axis::Size) {
        Some(size) => quote!(::core::option::Option::Some(#size)),
        None => quote!(::core::option::Option::None),
    };
    let theme = value(Axis::Theme).unwrap_or_else(|| quote!(#k::matrix::Theme::Light));
    let scale = value(Axis::Scale).unwrap_or_else(|| quote!(#k::units::ScaleFactor::ONE));
    let locale = value(Axis::Locale).unwrap_or_else(|| quote!(#k::matrix::Locale::EN_GB));
    let varies = |axis: Axis| combination.is_some_and(|c| c.varied.contains(&axis));
    let (vary_size, vary_theme, vary_scale) =
        (varies(Axis::Size), varies(Axis::Theme), varies(Axis::Scale));
    quote! {
        #t::EnvConst {
            size: #size,
            theme: #theme,
            scale_factor: #scale,
            locale: #locale,
            varies: #t::Varies {
                size: #vary_size,
                theme: #vary_theme,
                scale: #vary_scale,
            },
        }
    }
}

/// A test name as an identifier, raw when it would be a keyword.
fn test_ident(name: &str) -> Ident {
    syn::parse_str::<Ident>(name).unwrap_or_else(|_| Ident::new_raw(name, Span::call_site()))
}

fn one_test(
    k: &TokenStream,
    ident: &Ident,
    label: &str,
    env: &TokenStream,
    inner: &TokenStream,
    copied: &[&Attribute],
    should_panic: bool,
) -> TokenStream {
    let t = quote!(#k::__private::testing);
    let run = quote! {
        const __ICEDWRIGHT_ENV: #t::EnvConst = #env;
        #t::run(
            #t::TestInfo {
                package: ::core::env!("CARGO_PKG_NAME"),
                module: ::core::module_path!(),
                name: #label,
            },
            __ICEDWRIGHT_ENV,
            |__icedwright_ctx| { #inner },
        )
    };
    if should_panic {
        quote! {
            #[::core::prelude::v1::test]
            #(#copied)*
            fn #ident() {
                if let ::core::result::Result::Err(error) = { #run } {
                    ::core::panic!("{error:?}");
                }
            }
        }
    } else {
        quote! {
            #[::core::prelude::v1::test]
            #(#copied)*
            fn #ident() -> #k::Result {
                #run
            }
        }
    }
}

/// A body returns `icedwright::Result` or nothing; an opaque type cannot be checked.
fn check_output(item: &ItemFn) -> syn::Result<()> {
    let ReturnType::Type(_, ty) = &item.sig.output else {
        return Ok(());
    };
    if matches!(&**ty, Type::ImplTrait(_)) {
        return Err(syn::Error::new(
            ty.span(),
            "a test returns `icedwright::Result` or nothing",
        ));
    }
    Ok(())
}
