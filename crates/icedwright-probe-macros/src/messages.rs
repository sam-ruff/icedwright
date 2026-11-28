//! `#[derive(Messages)]`.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, Type, Variant, parse_quote};

use crate::attrs::{crate_path, not_enum_span};

enum Kind<'a> {
    Leaf,
    Nested(&'a Type),
}

pub(crate) fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            not_enum_span(&input.data),
            "`Messages` can only be derived for an enum of messages",
        ));
    };
    let krate = crate_path(&input.attrs)?;
    let private = quote!(#krate::__private);
    let name = &input.ident;

    let mut kinds = Vec::with_capacity(data.variants.len());
    for variant in &data.variants {
        kinds.push(kind(variant)?);
    }
    let any_nested = kinds.iter().any(|k| matches!(k, Kind::Nested(_)));

    // Each variant's offset in the table: the leaves before it plus every nested table before it.
    let mut offset = quote!(0usize);
    let mut index_arms = Vec::new();
    let mut variant_arms = Vec::new();
    let mut table = Vec::new();
    for (variant, kind) in data.variants.iter().zip(&kinds) {
        let ident = &variant.ident;
        let label = ident.to_string();
        match kind {
            Kind::Leaf => {
                index_arms.push(quote!(Self::#ident { .. } => #offset,));
                variant_arms
                    .push(quote!(Self::#ident { .. } => #private::VariantPath::new(#label),));
                table.push(quote!(__all.push(#private::VariantPath::new(#label));));
                offset = quote!(#offset + 1usize);
            }
            Kind::Nested(ty) => {
                let inner = quote_spanned!(ty.span()=> <#ty as #krate::Messages>);
                let pattern = match &variant.fields {
                    Fields::Named(named) => {
                        let field = named.named.iter().filter_map(|f| f.ident.as_ref());
                        quote!(Self::#ident { #(#field: ref __icedwright_inner),* })
                    }
                    _ => quote!(Self::#ident(ref __icedwright_inner)),
                };
                index_arms.push(quote! {
                    #pattern => #offset + #inner::variant_index(__icedwright_inner),
                });
                variant_arms.push(quote! {
                    #pattern => #private::VariantPath::nested(
                        #label,
                        &#inner::variant(__icedwright_inner),
                    ),
                });
                table.push(quote! {
                    __all.extend(
                        #inner::variants()
                            .iter()
                            .map(|__inner| #private::VariantPath::nested(#label, __inner)),
                    );
                });
                offset = quote!(#offset + #inner::variants().len());
            }
        }
    }

    let count = data.variants.len();
    let generic = input.generics.type_params().next().is_some()
        || input.generics.const_params().next().is_some()
        || input.generics.lifetimes().next().is_some();
    let mut generics = input.generics.clone();
    let variants_body = if !any_nested {
        let names = data.variants.iter().map(|v| v.ident.to_string());
        quote! {
            static VARIANTS: [#private::VariantPath; #count] = [
                #(#private::VariantPath::new(#names)),*
            ];
            &VARIANTS
        }
    } else if generic {
        generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(Self: 'static));
        quote! {
            #private::variants_for::<Self>(|| {
                let mut __all = ::std::vec::Vec::new();
                #(#table)*
                __all
            })
        }
    } else {
        quote! {
            static VARIANTS: #private::LazyLock<::std::vec::Vec<#private::VariantPath>> =
                #private::LazyLock::new(|| {
                    let mut __all = ::std::vec::Vec::new();
                    #(#table)*
                    __all
                });
            &VARIANTS
        }
    };

    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics #krate::Messages for #name #ty_generics #where_clause {
            fn variants() -> &'static [#private::VariantPath] {
                #variants_body
            }

            fn variant(&self) -> #private::VariantPath {
                match *self {
                    #(#variant_arms)*
                }
            }

            fn variant_index(&self) -> usize {
                match *self {
                    #(#index_arms)*
                }
            }
        }
    })
}

fn kind(variant: &Variant) -> syn::Result<Kind<'_>> {
    let mut nested = false;
    for attr in variant
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("messages"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("nested") {
                nested = true;
                return Ok(());
            }
            Err(meta.error("unknown `messages` option; expected `nested`"))
        })?;
    }
    if !nested {
        return Ok(Kind::Leaf);
    }
    let mut fields = variant.fields.iter();
    let (Some(field), None) = (fields.next(), fields.next()) else {
        return Err(syn::Error::new_spanned(
            &variant.ident,
            "`#[messages(nested)]` needs a variant with exactly one field, whose type derives \
             `Messages`",
        ));
    };
    Ok(Kind::Nested(&field.ty))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expanded(input: DeriveInput) -> String {
        match expand(&input) {
            Ok(tokens) => tokens.to_string(),
            Err(error) => format!("error: {error}"),
        }
    }

    #[test]
    fn a_flat_enum_gets_a_static_table() {
        let out = expanded(parse_quote! {
            enum Message { Save, Open(u32), Rename { to: String } }
        });
        assert!(
            out.contains(
                "static VARIANTS : [:: icedwright_probe :: __private :: VariantPath ; 3usize]"
            ),
            "{out}"
        );
        assert!(
            out.contains("Self :: Open { .. } => 0usize + 1usize ,"),
            "{out}"
        );
        assert!(!out.contains("LazyLock"), "{out}");
    }

    #[test]
    fn a_nested_variant_uses_a_lazy_table_and_offsets() {
        let out = expanded(parse_quote! {
            enum Message { Save, #[messages(nested)] Editor(editor::Message), Saved }
        });
        assert!(out.contains("LazyLock"), "{out}");
        assert!(
            out.contains("VariantPath :: nested (\"Editor\" , __inner)"),
            "{out}"
        );
        assert!(out.contains(
            "Self :: Saved { .. } => 0usize + 1usize + < editor :: Message as :: icedwright_probe :: Messages > :: variants () . len () ,"
        ), "{out}");
    }

    #[test]
    fn a_generic_nested_enum_caches_by_type() {
        let out = expanded(parse_quote! {
            enum Message<T> { #[messages(nested)] Inner(T) }
        });
        assert!(out.contains("variants_for :: < Self >"), "{out}");
        assert!(out.contains("where Self : 'static"), "{out}");
    }

    #[test]
    fn the_crate_attribute_changes_every_path() {
        let out = expanded(parse_quote! {
            #[icedwright_probe(crate = shim)]
            enum Message { Save }
        });
        assert!(out.contains("shim :: Messages"), "{out}");
        assert!(!out.contains("icedwright_probe"), "{out}");
    }

    #[test]
    fn rejects_unsupported_input() {
        let cases: Vec<(DeriveInput, &str)> = vec![
            (
                parse_quote!(
                    struct S;
                ),
                "only be derived for an enum",
            ),
            (
                parse_quote!(union U { a: u8 }),
                "only be derived for an enum",
            ),
            (
                parse_quote!(
                    enum M {
                        #[messages(nested)]
                        A,
                    }
                ),
                "exactly one field",
            ),
            (
                parse_quote!(
                    enum M {
                        #[messages(nested)]
                        A(u8, u8),
                    }
                ),
                "exactly one field",
            ),
            (
                parse_quote!(
                    enum M {
                        #[messages(flat)]
                        A,
                    }
                ),
                "unknown `messages` option",
            ),
        ];
        for (input, wanted) in cases {
            let out = expanded(input);
            assert!(
                out.starts_with("error:") && out.contains(wanted),
                "{wanted}: {out}"
            );
        }
    }
}
