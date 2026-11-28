//! The procedural halves of `sel!`, `chord!` and `keystroke!`, and the test attributes
//! `#[icedwright::test]`, `#[icedwright::suite]` and `icedwright::matrix!`.
//!
//! The attributes cannot receive a `$crate`, so their expansion names `::icedwright` unless
//! given `crate = path`.
//!
//! These are not called directly. `icedwright` and `icedwright-remote` each export a
//! declarative wrapper that passes its own `$crate` as the first argument, and the expansion
//! names only paths under `$crate::__private`, so it resolves in a crate that depends on the
//! wrapper's crate alone. Each macro runs the same parser that run-time strings go through,
//! so a literal that compiles is one `FromStr` would accept.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use proc_macro::TokenStream;

mod chord;
mod selector;
mod split;
mod testing;

/// `#[icedwright::test]`: one function becomes one `#[test]`, or a module holding one per
/// combination of its run matrix. Re-exported as `icedwright::test`, where it is documented.
#[proc_macro_attribute]
pub fn test(attr: TokenStream, item: TokenStream) -> TokenStream {
    testing::test_or_error(attr.into(), item.into()).into()
}

/// `#[icedwright::suite]`: settings every `#[icedwright::test]` in an inline module inherits.
#[proc_macro_attribute]
pub fn suite(attr: TokenStream, item: TokenStream) -> TokenStream {
    testing::suite(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `icedwright::matrix! { pub name = sizes(..), themes(..) }`: a run matrix reused by name.
#[proc_macro]
pub fn matrix(input: TokenStream) -> TokenStream {
    testing::matrix(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// What a named matrix's macro expands to; not called directly.
#[doc(hidden)]
#[proc_macro]
pub fn test_with_matrix(input: TokenStream) -> TokenStream {
    testing::with_matrix(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `sel_impl!($crate, "role=button[name=\"Save\"]")`: a `Locator` checked at compile time.
#[proc_macro]
pub fn sel_impl(input: TokenStream) -> TokenStream {
    selector::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `chord_impl!($crate, Ctrl + Shift + K)`: a `Chord` constant checked at compile time.
#[proc_macro]
pub fn chord_impl(input: TokenStream) -> TokenStream {
    chord::expand_chord(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `keystroke_impl!($crate, Shift)`: a `Keystroke` constant checked at compile time.
#[proc_macro]
pub fn keystroke_impl(input: TokenStream) -> TokenStream {
    chord::expand_keystroke(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
