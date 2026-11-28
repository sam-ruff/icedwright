//! Expansion tests on token streams: the generated items, their names and every error.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use syn::{File, Item};

use super::{matrix, suite, test, with_matrix};

fn file(tokens: TokenStream) -> File {
    syn::parse2(tokens).unwrap_or_else(|error| panic!("{error}"))
}

/// The `#[test]` functions in `items`, by path, descending into modules.
fn tests(items: &[Item], prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Fn(function)
                if function.attrs.iter().any(|attr| {
                    attr.path()
                        .segments
                        .last()
                        .is_some_and(|s| s.ident == "test")
                }) =>
            {
                out.push(format!("{prefix}{}", function.sig.ident));
            }
            Item::Mod(module) => {
                if let Some((_, inner)) = &module.content {
                    out.extend(tests(inner, &format!("{prefix}{}::", module.ident)));
                }
            }
            Item::Verbatim(tokens) => {
                out.extend(tests(&file(tokens.clone()).items, prefix));
            }
            _ => {}
        }
    }
    out
}

fn names(attr: TokenStream, item: TokenStream) -> Vec<String> {
    tests(&file(test(attr, item).unwrap()).items, "")
}

fn error(attr: TokenStream, item: TokenStream) -> String {
    test(attr, item).unwrap_err().to_string()
}

#[test]
fn a_plain_test_keeps_its_name_and_moves_the_body() {
    let out = file(
        test(
            quote!(),
            quote!(
                fn adds() -> icedwright::Result {
                    Ok(())
                }
            ),
        )
        .unwrap(),
    );
    let functions: Vec<String> = out
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Fn(function) => Some(function.sig.ident.to_string()),
            _ => None,
        })
        .collect();
    // The body twice, under `cfg(test)` and `cfg(not(test))`, then the test.
    assert_eq!(
        functions,
        vec!["__icedwright_body_adds", "__icedwright_body_adds", "adds"]
    );
    let text = out.to_token_stream().to_string();
    assert!(text.contains(":: icedwright :: __private :: testing :: run"));
    assert!(text.contains("start_bare"));
}

#[test]
fn a_matrix_makes_a_module_with_one_test_per_combination() {
    assert_eq!(
        names(
            quote!(
                app = launch,
                matrix(
                    sizes(Size::Phone, Size::Desktop),
                    themes(Theme::Light, Theme::Dark),
                )
            ),
            quote!(
                fn shows(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
                    Ok(())
                }
            )
        ),
        vec![
            "shows::phone_light",
            "shows::phone_dark",
            "shows::desktop_light",
            "shows::desktop_dark"
        ]
    );
}

#[test]
fn the_module_says_how_many_combinations_it_holds() {
    let text = test(
        quote!(matrix(
            sizes(Size::Phone, Size::Tablet),
            themes(Theme::Light, Theme::Dark),
            scales(ScaleFactor::ONE, ScaleFactor::TWO),
            pairwise
        )),
        quote!(
            fn t() {}
        ),
    )
    .unwrap()
    .to_string();
    assert!(
        text.contains("of a 8-combination matrix, chosen pairwise."),
        "{text}"
    );
}

#[test]
fn the_harness_comes_from_app_and_the_config_is_applied_before_boot() {
    let text = test(
        quote!(app = launch, config = hold),
        quote!(
            fn t(ui: &mut Harness<impl TestProgram>, dir: &TempDir, seed: Seed) {}
        ),
    )
    .unwrap()
    .to_string();
    let launch = text.find("testing :: launch (launch").unwrap();
    let config = text.find("hold (__icedwright_config)").unwrap();
    let boot = text.find(". boot (").unwrap();
    assert!(launch < config && config < boot, "{text}");
    assert!(text.contains("assert_fixture :: < TempDir >"));
    assert!(text.contains("assert_fixture :: < Seed >"));
    assert!(text.contains("prepare :: < TempDir >"));
    assert!(
        text.contains(":: core :: clone :: Clone :: clone (__icedwright_ctx . get :: < Seed >")
    );
    assert!(text.contains("& mut __icedwright_ui"));
    assert!(text.contains("known_messages"));
}

#[test]
fn ignore_and_should_panic_reach_every_generated_test() {
    let text = test(
        quote!(matrix(themes(Theme::Light, Theme::Dark))),
        quote!(
            #[ignore = "display: generated"]
            #[should_panic]
            fn t() {}
        ),
    )
    .unwrap()
    .to_string();
    assert_eq!(
        text.matches("# [ignore = \"display: generated\"]").count(),
        2
    );
    assert_eq!(text.matches("# [should_panic]").count(), 2);
    assert!(text.contains("fn light ()"));
    assert!(!text.contains("fn light () ->"));
}

#[test]
fn the_crate_path_can_be_renamed() {
    let text = test(
        quote!(crate = ::renamed),
        quote!(
            fn t() {}
        ),
    )
    .unwrap()
    .to_string();
    assert!(text.contains(":: renamed :: __private :: testing :: run"));
    assert!(!text.contains(":: icedwright ::"));
}

#[test]
fn an_async_body_is_refused() {
    assert!(
        error(
            quote!(),
            quote!(
                async fn t() {}
            )
        )
        .starts_with("an icedwright test is a plain synchronous function")
    );
}

#[test]
fn retries_are_refused() {
    assert!(
        error(
            quote!(retries = 2),
            quote!(
                fn t() {}
            )
        )
        .starts_with("icedwright never retries")
    );
}

#[test]
fn a_harness_or_config_needs_an_app() {
    assert!(
        error(
            quote!(),
            quote!(
                fn t(ui: &mut Harness<impl TestProgram>) {}
            )
        )
        .starts_with("a `&mut Harness<..>` parameter needs `app = ...`")
    );
    assert!(
        error(
            quote!(config = hold),
            quote!(
                fn t() {}
            )
        )
        .starts_with("`config` changes the harness configuration")
    );
}

#[test]
fn a_fixture_is_taken_once_and_never_mutably() {
    assert!(
        error(
            quote!(),
            quote!(
                fn t(a: &TempDir, b: TempDir) {}
            )
        )
        .starts_with("`TempDir` is already a parameter of this test")
    );
    assert!(
        error(
            quote!(),
            quote!(
                fn t(a: &mut TempDir) {}
            )
        )
        .starts_with("fixtures are shared")
    );
}

#[test]
fn an_unknown_axis_value_is_refused() {
    assert_eq!(
        error(
            quote!(matrix(themes(Theme::Dim))),
            quote!(
                fn t() {}
            )
        ),
        "unknown theme `Dim`, expected `Theme::Light` or `Theme::Dark`"
    );
}

#[test]
fn a_suite_lends_its_settings_to_the_tests_inside() {
    let out = suite(
        quote!(app = launch, matrix(themes(Theme::Light, Theme::Dark))),
        quote!(
            mod ui {
                #[icedwright::test]
                fn one(ui: &mut Harness<impl TestProgram>) {}

                #[icedwright::test(matrix(sizes(Size::Phone)))]
                fn two(ui: &mut Harness<impl TestProgram>) {}

                #[test]
                fn plain() {}

                mod deeper {
                    #[icedwright::test]
                    fn three() {}
                }
            }
        ),
    )
    .unwrap();
    let parsed = file(out);
    let names = tests(&parsed.items, "");
    assert_eq!(
        names,
        vec![
            "ui::one::light",
            "ui::one::dark",
            "ui::two::phone",
            "ui::plain",
            "ui::deeper::three::light",
            "ui::deeper::three::dark",
        ]
    );
}

#[test]
fn a_suite_needs_an_inline_module() {
    let error = suite(
        quote!(),
        quote!(
            mod ui;
        ),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("inline modules only"), "{error}");
}

#[test]
fn a_named_matrix_is_a_macro_that_hands_its_axes_back() {
    let defined = matrix(quote!(pub phones = sizes(Size::Phone, Size::Tablet)))
        .unwrap()
        .to_string();
    assert!(defined.starts_with("macro_rules ! phones"), "{defined}");
    assert!(defined.contains("test_with_matrix !"));
    assert!(defined.contains("pub (crate) use phones"));

    let call = test(
        quote!(app = launch, matrix = common::phones),
        quote!(
            fn t() {}
        ),
    )
    .unwrap()
    .to_string();
    assert_eq!(call, "common :: phones ! { [app = launch] fn t () { } }");

    let expanded = with_matrix(quote!(
        (app = launch) (sizes(Size::Phone, Size::Tablet)) fn t(ui: &mut Harness<impl TestProgram>) {}
    ))
    .unwrap();
    assert_eq!(
        tests(&file(expanded).items, ""),
        vec!["t::phone", "t::tablet"]
    );
}

#[test]
fn a_named_matrix_is_checked_where_it_is_defined() {
    let error = matrix(quote!(phones = sizes(Size::Pocket)))
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("unknown size `Pocket`"), "{error}");
}
