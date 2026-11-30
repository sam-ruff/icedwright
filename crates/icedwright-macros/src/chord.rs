//! `chord!` and `keystroke!`: the tokens are written back as text, parsed by the grammar in
//! `icedwright-types`, and emitted as a constant.

use std::ops::Range;

use icedwright_types::input::grammar::{parse_chord, parse_keystroke};
use icedwright_types::input::{Chord, ChordError, Keystroke};
use proc_macro2::{Delimiter, Ident, Literal, Span, TokenStream, TokenTree};
use quote::quote;

use crate::split;

/// The macro's tokens as the text the grammar reads, with the byte range each token took.
#[derive(Debug, Default)]
struct Written {
    text: String,
    spans: Vec<(Range<usize>, Span)>,
}

impl Written {
    fn of(tokens: TokenStream) -> syn::Result<Self> {
        let mut written = Self::default();
        written.push_all(tokens)?;
        Ok(written)
    }

    fn push_all(&mut self, tokens: TokenStream) -> syn::Result<()> {
        let mut previous_ident = false;
        for (index, token) in tokens.into_iter().enumerate() {
            let is_group =
                matches!(&token, TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis);
            if index > 0 && !(is_group && previous_ident) {
                self.text.push(' ');
            }
            previous_ident = matches!(token, TokenTree::Ident(_));
            let start = self.text.len();
            let span = token.span();
            match token {
                TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis => {
                    self.text.push('(');
                    self.push_all(group.stream())?;
                    self.text.push(')');
                }
                TokenTree::Literal(literal) => {
                    check_literal(&literal)?;
                    self.text.push_str(&literal.to_string());
                }
                other => self.text.push_str(&other.to_string()),
            }
            self.spans.push((start..self.text.len(), span));
        }
        Ok(())
    }

    /// The narrowest token covering the start of the error, or the whole call.
    fn span_of(&self, error: &ChordError) -> Span {
        let at = error.span().start;
        self.spans
            .iter()
            .filter(|(range, _)| range.contains(&at))
            .min_by_key(|(range, _)| range.len())
            .map_or_else(Span::call_site, |(_, span)| *span)
    }

    fn error(&self, error: &ChordError) -> syn::Error {
        syn::Error::new(self.span_of(error), error.to_string())
    }
}

/// Accepts the literals a chord can hold, an ordinary string such as `"é"` and a plain number
/// for a digit key, and says what to write instead of any other.
fn check_literal(literal: &Literal) -> syn::Result<()> {
    let text = literal.to_string();
    let wrong = |message: String| Err(syn::Error::new(literal.span(), message));
    match syn::Lit::new(literal.clone()) {
        syn::Lit::Str(raw) if text.starts_with('r') => wrong(format!(
            "a raw string is not accepted in a chord; write the character as an ordinary \
             string, such as `{:?}`",
            raw.value()
        )),
        syn::Lit::Str(_) => Ok(()),
        // A digit key such as `1` is an integer token; the grammar reads it.
        syn::Lit::Int(int) if int.suffix().is_empty() => Ok(()),
        syn::Lit::Float(float) if float.suffix().is_empty() => Ok(()),
        syn::Lit::Char(c) => wrong(format!(
            "a character key is written as a string, such as `{:?}`, not as the char \
             literal `{text}`",
            c.value().to_string()
        )),
        _ => wrong(format!(
            "`{text}` is not a key; write a character key as a string, such as `\"a\"`"
        )),
    }
}

fn ident(name: &str) -> Ident {
    Ident::new(name, Span::call_site())
}

fn keystroke_tokens(input: &TokenStream, key: Keystroke) -> TokenStream {
    match key {
        Keystroke::Named(named) => {
            let variant = ident(named.name());
            quote!(#input::Keystroke::Named(#input::NamedKey::#variant))
        }
        Keystroke::Code(code) => {
            let variant = ident(code.name());
            quote!(#input::Keystroke::Code(#input::KeyCode::#variant))
        }
        Keystroke::Character(c) => {
            let c = Literal::character(c);
            quote!(#input::Keystroke::Character(#c))
        }
    }
}

fn chord_tokens(input: &TokenStream, chord: Chord) -> TokenStream {
    let modifiers = chord.modifiers().iter().map(|modifier| {
        let variant = ident(modifier.name());
        quote!(.with(#input::Modifier::#variant))
    });
    let key = keystroke_tokens(input, chord.key());
    quote!(#input::Chord::new(#input::ModifierSet::NONE #(#modifiers)*, #key))
}

fn input_path(krate: &TokenStream) -> TokenStream {
    quote!(#krate::__private::types::input)
}

/// `chord_impl!($crate, Ctrl + Shift + K)`.
pub fn expand_chord(tokens: TokenStream) -> syn::Result<TokenStream> {
    let (krate, rest) = split::krate(tokens)?;
    let written = Written::of(rest)?;
    let chord = parse_chord(&written.text).map_err(|e| written.error(&e))?;
    let input = input_path(&krate);
    let value = chord_tokens(&input, chord);
    Ok(quote!({
        const CHORD: #input::Chord = #value;
        CHORD
    }))
}

/// `keystroke_impl!($crate, Shift)`.
pub fn expand_keystroke(tokens: TokenStream) -> syn::Result<TokenStream> {
    let (krate, rest) = split::krate(tokens)?;
    let written = Written::of(rest)?;
    let key = parse_keystroke(&written.text).map_err(|e| written.error(&e))?;
    let input = input_path(&krate);
    let value = keystroke_tokens(&input, key);
    Ok(quote!({
        const KEYSTROKE: #input::Keystroke = #value;
        KEYSTROKE
    }))
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::{Written, expand_chord, expand_keystroke};

    #[test]
    fn tokens_are_written_back_as_the_grammar_reads_them() {
        let written = Written::of(quote!(Ctrl + Shift + Code(KeyK))).unwrap();
        assert_eq!(written.text, "Ctrl + Shift + Code(KeyK)");
        assert_eq!(
            Written::of(quote!(Shift + "é")).unwrap().text,
            "Shift + \"é\""
        );
        assert_eq!(Written::of(quote!(Key(Shift))).unwrap().text, "Key(Shift)");
    }

    #[test]
    fn literals_other_than_a_string_say_what_to_write() {
        for (tokens, message) in [
            (quote!(Ctrl + 'é'), "written as a string, such as `\"é\"`"),
            (quote!(Ctrl + r"é"), "a raw string is not accepted"),
            (quote!(Ctrl + b"a"), "`b\"a\"` is not a key"),
            (quote!(Ctrl + 1u8), "`1u8` is not a key"),
        ] {
            let error = Written::of(tokens).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn a_chord_expands_to_a_constant() {
        let out = expand_chord(quote!(krate, Ctrl + Shift + K))
            .unwrap()
            .to_string();
        assert!(
            out.contains("const CHORD : krate :: __private :: types :: input :: Chord"),
            "{out}"
        );
        assert!(
            out.contains(". with (krate :: __private :: types :: input :: Modifier :: Control)"),
            "{out}"
        );
        assert!(out.contains("Keystroke :: Character ('k')"), "{out}");
        let named = expand_chord(quote!(krate, ControlOrMeta + F5))
            .unwrap()
            .to_string();
        assert!(named.contains("Modifier :: ControlOrMeta"), "{named}");
        assert!(named.contains("NamedKey :: F5"), "{named}");
        let code = expand_keystroke(quote!(krate, Code(Digit1)))
            .unwrap()
            .to_string();
        assert!(code.contains("KeyCode :: Digit1"), "{code}");
    }

    #[test]
    fn mistakes_are_errors_with_the_grammar_message() {
        for (tokens, message) in [
            (
                quote!(krate, Ctrl + Shfit + K),
                "unknown key or modifier `Shfit`",
            ),
            (quote!(krate, Ctrl + Shift), "`Shift` is a modifier"),
            (quote!(krate, Ctrl + A + B), "a chord has one key"),
            (quote!(krate,), "empty chord"),
        ] {
            let error = expand_chord(tokens).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
        assert!(expand_keystroke(quote!(krate, Ctrl + K)).is_err());
    }
}
