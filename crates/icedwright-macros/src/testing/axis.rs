//! Matrix axis values, resolved while the macro expands from its own copy of the variant and
//! constant names in `icedwright::matrix` and `icedwright::units::ScaleFactor`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Expr, ExprCall, ExprLit, ExprPath, Lit};

/// One axis of the run matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Axis {
    Size,
    Theme,
    Scale,
    Locale,
}

impl Axis {
    pub const ALL: [Axis; 4] = [Axis::Size, Axis::Theme, Axis::Scale, Axis::Locale];

    /// The key that lists this axis inside `matrix(..)`.
    pub fn key(self) -> &'static str {
        match self {
            Axis::Size => "sizes",
            Axis::Theme => "themes",
            Axis::Scale => "scales",
            Axis::Locale => "locales",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|axis| axis.key() == key)
    }

    fn noun(self) -> &'static str {
        match self {
            Axis::Size => "size",
            Axis::Theme => "theme",
            Axis::Scale => "scale",
            Axis::Locale => "locale",
        }
    }

    fn from_type(name: &str) -> Option<Self> {
        match name {
            "Size" => Some(Axis::Size),
            "Theme" => Some(Axis::Theme),
            "ScaleFactor" => Some(Axis::Scale),
            "Locale" => Some(Axis::Locale),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeValue {
    Phone,
    Tablet,
    Desktop,
    Custom(u16, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeValue {
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScaleValue {
    /// A `ScaleFactor` constant, by name.
    Named(&'static str),
    /// `ScaleFactor::new(..)` or a bare literal, with its value.
    Custom(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum LocaleValue {
    /// A `Locale` constant, by name.
    Named(&'static str),
    /// A tag written as a string.
    Tag(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Size(SizeValue),
    Theme(ThemeValue),
    Scale(ScaleValue),
    Locale(LocaleValue),
}

/// One value as written, with the span errors point at.
#[derive(Debug, Clone)]
pub struct Value {
    pub kind: Kind,
    pub span: Span,
    /// The expression as written, so the generated code can name it through the user's own
    /// imports and the compiler checks it again.
    pub written: TokenStream,
    pub form: Form,
}

/// How a value was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// `"pt-BR"` or `1.75`.
    Literal,
    /// `Theme::Dark` or `Size::Custom(1024, 700)`.
    Value,
    /// `ScaleFactor::new(1.75)` or `Locale::parse("pt-BR")`, which return a `Result`.
    Checked,
}

/// `ScaleFactor` constants, their factors and their name in a test.
const SCALES: &[(&str, f64, &str)] = &[
    ("ONE", 1.0, "x1"),
    ("X1_25", 1.25, "x1_25"),
    ("X1_5", 1.5, "x1_5"),
    ("TWO", 2.0, "x2"),
    ("THREE", 3.0, "x3"),
];

/// `Locale` constants and their tags.
const LOCALES: &[(&str, &str)] = &[
    ("EN_GB", "en-GB"),
    ("EN_US", "en-US"),
    ("DE", "de"),
    ("FR", "fr"),
    ("ES", "es"),
    ("AR", "ar"),
    ("HE", "he"),
    ("JA", "ja"),
];

const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 4.0;

impl Value {
    pub fn axis(&self) -> Axis {
        match self.kind {
            Kind::Size(_) => Axis::Size,
            Kind::Theme(_) => Axis::Theme,
            Kind::Scale(_) => Axis::Scale,
            Kind::Locale(_) => Axis::Locale,
        }
    }

    /// The part of a generated test name this value contributes.
    pub fn name(&self) -> String {
        match &self.kind {
            Kind::Size(SizeValue::Phone) => "phone".to_owned(),
            Kind::Size(SizeValue::Tablet) => "tablet".to_owned(),
            Kind::Size(SizeValue::Desktop) => "desktop".to_owned(),
            Kind::Size(SizeValue::Custom(w, h)) => format!("w{w}h{h}"),
            Kind::Theme(ThemeValue::Light) => "light".to_owned(),
            Kind::Theme(ThemeValue::Dark) => "dark".to_owned(),
            Kind::Scale(ScaleValue::Named(name)) => SCALES
                .iter()
                .find(|(constant, _, _)| constant == name)
                .map_or_else(|| name.to_lowercase(), |(_, _, short)| (*short).to_owned()),
            Kind::Scale(ScaleValue::Custom(factor)) => format!("x{factor}").replace('.', "_"),
            Kind::Locale(locale) => locale_tag(locale).to_lowercase().replace('-', "_"),
        }
    }

    /// The expression as written, which resolves through the user's imports, with a checked
    /// constructor unwrapped in `const` context. A literal has no path to resolve.
    pub fn written(&self, krate: &TokenStream) -> TokenStream {
        let written = &self.written;
        match self.form {
            Form::Literal => self.tokens(krate),
            Form::Value => written.clone(),
            Form::Checked => quote_spanned!(self.span=> match #written {
                ::core::result::Result::Ok(value) => value,
                ::core::result::Result::Err(_) => ::core::panic!("checked when the macro expanded"),
            }),
        }
    }

    /// The expression under `krate`, for axis values handed through a named matrix, whose
    /// paths may not resolve where the test is.
    pub fn tokens(&self, krate: &TokenStream) -> TokenStream {
        let matrix = quote!(#krate::matrix);
        match &self.kind {
            Kind::Size(SizeValue::Phone) => quote!(#matrix::Size::Phone),
            Kind::Size(SizeValue::Tablet) => quote!(#matrix::Size::Tablet),
            Kind::Size(SizeValue::Desktop) => quote!(#matrix::Size::Desktop),
            Kind::Size(SizeValue::Custom(w, h)) => quote!(#matrix::Size::Custom(#w, #h)),
            Kind::Theme(ThemeValue::Light) => quote!(#matrix::Theme::Light),
            Kind::Theme(ThemeValue::Dark) => quote!(#matrix::Theme::Dark),
            Kind::Scale(ScaleValue::Named(name)) => {
                let name = syn::Ident::new(name, self.span);
                quote!(#krate::units::ScaleFactor::#name)
            }
            Kind::Scale(ScaleValue::Custom(factor)) => {
                let factor = proc_macro2::Literal::f32_unsuffixed(*factor as f32);
                quote!(match #krate::units::ScaleFactor::new(#factor) {
                    ::core::result::Result::Ok(factor) => factor,
                    ::core::result::Result::Err(_) => {
                        ::core::panic!("the scale factor is outside 0.5 to 4.0")
                    }
                })
            }
            Kind::Locale(LocaleValue::Named(name)) => {
                let name = syn::Ident::new(name, self.span);
                quote!(#matrix::Locale::#name)
            }
            Kind::Locale(LocaleValue::Tag(tag)) => quote!(match #matrix::Locale::parse(#tag) {
                ::core::result::Result::Ok(locale) => locale,
                ::core::result::Result::Err(_) => ::core::panic!("the locale is not a BCP 47 tag"),
            }),
        }
    }

    /// Whether two values are the same matrix entry, as their names decide.
    pub fn same(&self, other: &Value) -> bool {
        self.axis() == other.axis() && self.name() == other.name()
    }
}

fn locale_tag(locale: &LocaleValue) -> &str {
    match locale {
        LocaleValue::Named(name) => LOCALES
            .iter()
            .find(|(constant, _)| constant == name)
            .map_or(*name, |(_, tag)| *tag),
        LocaleValue::Tag(tag) => tag,
    }
}

/// Reads one value written in an axis list or an `exclude(..)`.
pub fn parse(expr: &Expr) -> syn::Result<Value> {
    let span = expr.span();
    let kind = match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(tag), ..
        }) => Kind::Locale(locale(&tag.value(), tag.span())?),
        Expr::Lit(ExprLit {
            lit: Lit::Float(_) | Lit::Int(_),
            ..
        }) => Kind::Scale(ScaleValue::Custom(scale_literal(expr)?)),
        Expr::Path(path) => named(path)?,
        Expr::Call(call) => called(call)?,
        _ => return Err(syn::Error::new(span, EXPECTED_VALUE)),
    };
    let form = match expr {
        Expr::Lit(_) => Form::Literal,
        Expr::Call(call) if matches!(&*call.func, Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "new" || s.ident == "parse")) => {
            Form::Checked
        }
        _ => Form::Value,
    };
    Ok(Value {
        kind,
        span,
        written: quote!(#expr),
        form,
    })
}

const EXPECTED_VALUE: &str = "expected a matrix value such as `Size::Phone`, `Theme::Dark`, \
                              `ScaleFactor::TWO` or `Locale::EN_GB`";

/// The axis type and name in `Theme::Dark` or `icedwright::matrix::Theme::Dark`.
fn type_and_name(path: &syn::Path) -> Option<(Axis, &syn::Ident, &syn::Ident)> {
    let mut segments = path.segments.iter().rev();
    let name = &segments.next()?.ident;
    let ty = &segments.next()?.ident;
    Some((Axis::from_type(&ty.to_string())?, ty, name))
}

fn not_a_value(span: Span, written: &str) -> syn::Error {
    syn::Error::new(
        span,
        format!(
            "`{written}` is not a matrix value; expected a `Size`, `Theme`, `ScaleFactor` or \
             `Locale`"
        ),
    )
}

fn named(path: &ExprPath) -> syn::Result<Kind> {
    let written = quote!(#path).to_string().replace(' ', "");
    let Some((axis, _, name)) = type_and_name(&path.path) else {
        return Err(not_a_value(path.span(), &written));
    };
    let text = name.to_string();
    let span = name.span();
    match axis {
        Axis::Size => match text.as_str() {
            "Phone" => Ok(Kind::Size(SizeValue::Phone)),
            "Tablet" => Ok(Kind::Size(SizeValue::Tablet)),
            "Desktop" => Ok(Kind::Size(SizeValue::Desktop)),
            "Custom" => Err(syn::Error::new(
                span,
                "`Size::Custom` takes a width and a height in logical pixels, such as \
                 `Size::Custom(1024, 700)`",
            )),
            _ => Err(unknown(axis, &text, span)),
        },
        Axis::Theme => match text.as_str() {
            "Light" => Ok(Kind::Theme(ThemeValue::Light)),
            "Dark" => Ok(Kind::Theme(ThemeValue::Dark)),
            _ => Err(unknown(axis, &text, span)),
        },
        Axis::Scale => SCALES
            .iter()
            .find(|(constant, _, _)| *constant == text)
            .map(|(constant, _, _)| Kind::Scale(ScaleValue::Named(constant)))
            .ok_or_else(|| unknown(axis, &text, span)),
        Axis::Locale => LOCALES
            .iter()
            .find(|(constant, _)| *constant == text)
            .map(|(constant, _)| Kind::Locale(LocaleValue::Named(constant)))
            .ok_or_else(|| unknown(axis, &text, span)),
    }
}

fn unknown(axis: Axis, name: &str, span: Span) -> syn::Error {
    let expected = match axis {
        Axis::Size => "`Size::Phone`, `Size::Tablet`, `Size::Desktop` or `Size::Custom(width, \
                       height)`"
            .to_owned(),
        Axis::Theme => "`Theme::Light` or `Theme::Dark`".to_owned(),
        Axis::Scale => {
            let names: Vec<String> = SCALES
                .iter()
                .map(|(constant, _, _)| format!("`ScaleFactor::{constant}`"))
                .collect();
            format!("{} or `ScaleFactor::new(factor)`", names.join(", "))
        }
        Axis::Locale => {
            let names: Vec<String> = LOCALES
                .iter()
                .map(|(constant, _)| format!("`Locale::{constant}`"))
                .collect();
            format!("{} or a tag such as \"pt-BR\"", names.join(", "))
        }
    };
    syn::Error::new(
        span,
        format!("unknown {} `{name}`, expected {expected}", axis.noun()),
    )
}

fn called(call: &ExprCall) -> syn::Result<Kind> {
    let Expr::Path(func) = &*call.func else {
        return Err(syn::Error::new(call.span(), EXPECTED_VALUE));
    };
    let written = quote!(#func).to_string().replace(' ', "");
    let Some((axis, _, name)) = type_and_name(&func.path) else {
        return Err(not_a_value(func.span(), &written));
    };
    let args: Vec<&Expr> = call.args.iter().collect();
    match (axis, name.to_string().as_str(), args.as_slice()) {
        (Axis::Size, "Custom", [width, height]) => {
            let w = dimension(width, "width")?;
            let h = dimension(height, "height")?;
            Ok(Kind::Size(SizeValue::Custom(w, h)))
        }
        (Axis::Size, "Custom", _) => Err(syn::Error::new(
            call.span(),
            "`Size::Custom` takes a width and a height, such as `Size::Custom(1024, 700)`",
        )),
        (Axis::Scale, "new", [factor]) => {
            Ok(Kind::Scale(ScaleValue::Custom(scale_literal(factor)?)))
        }
        (
            Axis::Locale,
            "parse",
            [
                Expr::Lit(ExprLit {
                    lit: Lit::Str(tag), ..
                }),
            ],
        ) => Ok(Kind::Locale(locale(&tag.value(), tag.span())?)),
        (Axis::Locale, "parse", _) => Err(syn::Error::new(
            call.span(),
            "`Locale::parse` in a matrix takes a string literal, such as `Locale::parse(\"pt-BR\")`",
        )),
        _ => Err(syn::Error::new(call.span(), EXPECTED_VALUE)),
    }
}

fn dimension(expr: &Expr, what: &str) -> syn::Result<u16> {
    let Expr::Lit(ExprLit {
        lit: Lit::Int(int), ..
    }) = expr
    else {
        return Err(syn::Error::new(
            expr.span(),
            format!("the {what} must be an integer literal in logical pixels"),
        ));
    };
    let value: u16 = int.base10_parse().map_err(|_| {
        syn::Error::new(
            int.span(),
            format!("the {what} must fit in a u16, at most 65535"),
        )
    })?;
    if value == 0 {
        return Err(syn::Error::new(
            int.span(),
            format!("Size::Custom: {what} must be at least 1"),
        ));
    }
    Ok(value)
}

fn scale_literal(expr: &Expr) -> syn::Result<f64> {
    let factor = match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Float(float),
            ..
        }) => float.base10_parse::<f64>()?,
        Expr::Lit(ExprLit {
            lit: Lit::Int(int), ..
        }) => int.base10_parse::<u32>()?.into(),
        _ => {
            return Err(syn::Error::new(
                expr.span(),
                "a scale factor must be a number literal, such as `ScaleFactor::new(1.75)`",
            ));
        }
    };
    if !(MIN_SCALE..=MAX_SCALE).contains(&factor) {
        return Err(syn::Error::new(
            expr.span(),
            format!("scale {factor} is outside {MIN_SCALE} to {MAX_SCALE:.1}"),
        ));
    }
    Ok(factor)
}

fn locale(tag: &str, span: Span) -> syn::Result<LocaleValue> {
    if let Some((constant, _)) = LOCALES.iter().find(|(_, known)| *known == tag) {
        return Ok(LocaleValue::Named(constant));
    }
    check_locale(tag).map_err(|message| syn::Error::new(span, message))?;
    Ok(LocaleValue::Tag(tag.to_owned()))
}

/// The same BCP 47 syntax check `Locale::parse` makes: subtags of one to eight letters or
/// digits joined by `-`, the first two, three or five to eight letters.
pub fn check_locale(tag: &str) -> Result<(), String> {
    let bad = || {
        let fixed = tag.replace('_', "-");
        let hint = if fixed != tag && check_locale(&fixed).is_ok() {
            format!("; did you mean \"{fixed}\"?")
        } else {
            String::new()
        };
        format!("locale \"{tag}\" is not a BCP 47 tag{hint}")
    };
    let mut subtags = tag.split('-');
    let language = subtags.next().unwrap_or_default();
    let language_ok = matches!(language.len(), 2 | 3 | 5..=8)
        && language.bytes().all(|b| b.is_ascii_alphabetic());
    let rest_ok = subtags.all(|subtag| {
        (1..=8).contains(&subtag.len()) && subtag.bytes().all(|b| b.is_ascii_alphanumeric())
    });
    if language_ok && rest_ok {
        Ok(())
    } else {
        Err(bad())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    fn value(expr: Expr) -> syn::Result<Value> {
        parse(&expr)
    }

    #[test]
    fn every_axis_value_has_a_name() {
        let cases: Vec<(Expr, &str)> = vec![
            (parse_quote!(Size::Phone), "phone"),
            (parse_quote!(Size::Tablet), "tablet"),
            (parse_quote!(icedwright::matrix::Size::Desktop), "desktop"),
            (parse_quote!(Size::Custom(1024, 700)), "w1024h700"),
            (parse_quote!(Theme::Light), "light"),
            (parse_quote!(Theme::Dark), "dark"),
            (parse_quote!(ScaleFactor::ONE), "x1"),
            (parse_quote!(ScaleFactor::X1_25), "x1_25"),
            (parse_quote!(ScaleFactor::X1_5), "x1_5"),
            (parse_quote!(ScaleFactor::TWO), "x2"),
            (parse_quote!(ScaleFactor::THREE), "x3"),
            (parse_quote!(ScaleFactor::new(1.75)), "x1_75"),
            (parse_quote!(ScaleFactor::new(2.0)), "x2"),
            (parse_quote!(Locale::EN_GB), "en_gb"),
            (parse_quote!(Locale::AR), "ar"),
            (parse_quote!("pt-BR"), "pt_br"),
            (parse_quote!(Locale::parse("zh-Hant-TW")), "zh_hant_tw"),
        ];
        for (expr, name) in cases {
            let parsed = value(expr).unwrap();
            assert_eq!(parsed.name(), name);
        }
    }

    #[test]
    fn a_known_tag_resolves_to_its_constant() {
        let parsed = value(parse_quote!("en-GB")).unwrap();
        assert_eq!(parsed.kind, Kind::Locale(LocaleValue::Named("EN_GB")));
    }

    fn error(expr: Expr) -> String {
        value(expr).unwrap_err().to_string()
    }

    #[test]
    fn each_bad_value_says_what_was_expected() {
        assert_eq!(
            error(parse_quote!(Theme::Dim)),
            "unknown theme `Dim`, expected `Theme::Light` or `Theme::Dark`"
        );
        assert_eq!(
            error(parse_quote!(Size::Custom(0, 780))),
            "Size::Custom: width must be at least 1"
        );
        assert_eq!(
            error(parse_quote!(ScaleFactor::new(0.2))),
            "scale 0.2 is outside 0.5 to 4.0"
        );
        assert_eq!(
            error(parse_quote!("en_GB")),
            "locale \"en_GB\" is not a BCP 47 tag; did you mean \"en-GB\"?"
        );
        assert!(
            error(parse_quote!(Colour::Red)).starts_with("`Colour::Red` is not a matrix value")
        );
        assert!(error(parse_quote!(ScaleFactor::HALF)).starts_with("unknown scale `HALF`"));
        assert!(error(parse_quote!(Locale::KLINGON)).starts_with("unknown locale `KLINGON`"));
        assert!(error(parse_quote!(Size::Huge)).starts_with("unknown size `Huge`"));
        assert!(error(parse_quote!(Size::Custom(70000, 1))).contains("u16"));
        assert!(error(parse_quote!(1 + 2)).starts_with("expected a matrix value"));
    }

    #[test]
    fn the_span_is_the_offending_token() {
        let expr: Expr = parse_quote!(Size::Custom(1024, 0));
        let Expr::Call(call) = &expr else {
            panic!("a call")
        };
        let error = value(expr.clone()).unwrap_err();
        let height = call.args.iter().nth(1).unwrap();
        assert_eq!(
            format!("{:?}", error.span()),
            format!("{:?}", height.span())
        );
    }

    #[test]
    fn locales_follow_bcp_47_syntax() {
        for good in ["en", "en-GB", "zh-Hant-TW", "sgn-BE-FR", "de-1996", "haw"] {
            assert!(check_locale(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "e",
            "languages-GB",
            "en-",
            "en--GB",
            "en_GB",
            "1en",
            "en-toolongsubtag",
        ] {
            assert!(check_locale(bad).is_err(), "{bad}");
        }
    }
}
