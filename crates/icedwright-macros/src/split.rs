//! Splitting the wrapper's `$crate` from the macro's own arguments.

use proc_macro2::{Span, TokenStream, TokenTree};

/// The tokens before the first top-level comma, which name the wrapper's crate, and the
/// tokens after it.
pub fn krate(input: TokenStream) -> syn::Result<(TokenStream, TokenStream)> {
    let mut path = TokenStream::new();
    let mut tokens = input.into_iter();
    for token in tokens.by_ref() {
        if let TokenTree::Punct(punct) = &token
            && punct.as_char() == ','
        {
            return Ok((path, tokens.collect()));
        }
        path.extend([token]);
    }
    Err(syn::Error::new(
        Span::call_site(),
        "expected `$crate, ..`; call this through icedwright's `sel!`, `chord!` or `keystroke!`",
    ))
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::krate;

    #[test]
    fn splits_at_the_first_comma() {
        let (path, rest) = krate(quote!(::icedwright, Ctrl + K)).unwrap();
        assert_eq!(path.to_string(), ":: icedwright");
        assert_eq!(rest.to_string(), "Ctrl + K");
        let (path, rest) = krate(quote!(krate,)).unwrap();
        assert_eq!(path.to_string(), "krate");
        assert!(rest.is_empty());
    }

    #[test]
    fn needs_a_comma() {
        assert!(krate(quote!(Ctrl + K)).is_err());
    }
}
