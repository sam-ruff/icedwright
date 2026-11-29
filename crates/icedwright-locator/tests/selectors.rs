//! Selector strings: printing, parsing, the round trip, Rust output and error text.

use icedwright_locator::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

fn seeded(name: &str) -> Config {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Config {
        rng_seed: RngSeed::Fixed(seed),
        cases: 512,
        ..Config::default()
    }
}

fn parse(selector: &str) -> Locator {
    match selector.parse::<Locator>() {
        Ok(locator) => locator,
        // Fails the caller's assertion with the error in the printed form.
        Err(error) => get_by_text(format!("parse error: {error}")),
    }
}

#[test]
fn the_plan_examples_parse_and_print_canonically() {
    for selector in [
        r#"role=button[name="Delete"]"#,
        r#"role=dialog[name="Delete Buy milk?"] >> role=button[name="Delete"]"#,
        r#"test-id="todo-list" >> role=listitem >> has-text="Buy milk"c >> nth=0"#,
        r#"role=textbox >> right-of=(text="Server") >> first"#,
        r#"role=treeitem[name="Roadmap"][expanded=false]"#,
        r#"text="Show completed" >> as-role=checkbox"#,
        r#"text=/^\d+ items left$/"#,
        r#"role=menuitem[name="copy"i][include-hidden]"#,
    ] {
        assert_eq!(parse(selector).to_string(), selector);
    }
}

#[test]
fn rust_built_locators_print_as_selectors() {
    let built = get_by_test_id("todo-list")
        .get_by_role(role::ListItem)
        .filter_has_text(TextMatch::contains("Buy milk"))
        .nth(0);
    assert_eq!(
        built.to_string(),
        r#"test-id="todo-list" >> role=listitem >> has-text="Buy milk"c >> nth=0"#
    );
    assert_eq!(
        built.to_string().parse::<Locator>().ok(),
        Some(built.any_role())
    );
    let states = get_by_role(role::TreeItem)
        .expanded(false)
        .name("Roadmap")
        .checked(Checked::Mixed)
        .disabled(true);
    assert_eq!(
        states.to_string(),
        r#"role=treeitem[name="Roadmap"][disabled][checked=mixed][expanded=false]"#
    );
}

#[test]
fn every_near_distance_prints_a_selector_that_parses_back() {
    for distance in [-5.0, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let built = get_by_role(role::Button).near_within("x", Logical(distance));
        let printed = built.to_string();
        assert_eq!(
            printed.parse::<Locator>().ok(),
            Some(built.any_role()),
            "{printed}"
        );
    }
}

#[test]
fn try_into_role_recovers_the_type() -> Result<(), Error> {
    let typed = get_by_role(role::Dialog)
        .name("Move")
        .get_by_role(role::Button)
        .name("Move");
    let back: Locator<role::Button> = typed.to_string().parse::<Locator>()?.try_into_role()?;
    assert_eq!(back, typed);
    let narrowed = get_by_text("Show completed").into_role::<role::CheckBox>();
    let back: Locator<role::CheckBox> = narrowed.to_string().parse::<Locator>()?.try_into_role()?;
    assert_eq!(back, narrowed);
    let wrong = parse("role=button").try_into_role::<role::CheckBox>();
    assert!(matches!(
        wrong,
        Err(Error::RoleMismatch {
            expected: Role::CheckBox,
            found: Role::Button,
            ..
        })
    ));
    Ok(())
}

#[test]
fn an_invalid_regex_never_round_trips_into_a_valid_one() {
    let bad = get_by_text(TextMatch::regex("(unclosed"));
    assert_eq!(bad.to_string(), "text=/(unclosed/");
    let Err(Error::Parse(error)) = bad.to_string().parse::<Locator>() else {
        panic!("parsed");
    };
    assert!(error.message.contains("invalid regex"), "{}", error.message);
}

#[test]
fn rust_strings() {
    let cases: [(Locator, &str); 6] = [
        (
            get_by_role(role::Button).name("Delete").any_role(),
            r#"ui.get_by_role(role::Button).name("Delete")"#,
        ),
        (
            get_by_test_id("todo-list")
                .get_by_role(role::ListItem)
                .filter_has_text("Buy milk")
                .nth(2)
                .any_role(),
            r#"ui.get_by_test_id("todo-list").get_by_role(role::ListItem).filter_has_text("Buy milk").nth(2)"#,
        ),
        (
            get_by_text("Show completed")
                .into_role::<role::CheckBox>()
                .checked(true)
                .any_role(),
            r#"ui.get_by_text("Show completed").into_role::<role::CheckBox>().checked(true)"#,
        ),
        (
            get_by_role(role::TextBox)
                .right_of(get_by_text(TextMatch::contains("Server").ignore_case()))
                .first()
                .any_role(),
            r#"ui.get_by_role(role::TextBox).right_of(get_by_text(TextMatch::contains("Server").ignore_case())).first()"#,
        ),
        (
            parse(r#"role=button[checked=true] >> near=(role=link),80"#),
            r#"ui.get_by_role(role::Button).has_state(StateName::Checked, StateValue::Bool(true)).near_within(get_by_role(role::Link), Logical(80.0))"#,
        ),
        (
            parse(r#"role=list >> as-role=checkbox"#),
            r#"ui.get_by_role(role::List).any_role().into_role::<role::CheckBox>()"#,
        ),
    ];
    for (locator, rust) in cases {
        assert_eq!(locator.to_rust_string("ui"), rust);
    }
    assert_eq!(
        get_by_role(role::Link).to_rust_string(""),
        "get_by_role(role::Link)"
    );
}

#[test]
fn page_prints_parses_and_writes_rust() -> Result<(), Error> {
    let scoped = page().name("Todo").get_by_role(role::Button);
    let text = r#"page[name="Todo"] >> role=button"#;
    assert_eq!(scoped.to_string(), text);
    assert_eq!(
        text.parse::<Locator>().ok(),
        Some(scoped.clone().any_role())
    );
    assert_eq!(
        scoped.to_rust_string("ui"),
        r#"ui.page().name("Todo").get_by_role(role::Button)"#
    );
    assert_eq!(page().to_rust_string(""), "page()");
    let typed: Locator<role::Window> = "page".parse::<Locator>()?.try_into_role()?;
    assert_eq!(typed, page());
    assert_eq!(
        parse("page >> as-role=checkbox").to_rust_string("ui"),
        "ui.page().any_role().into_role::<role::CheckBox>()"
    );
    Ok(())
}

#[cfg(feature = "codegen")]
#[test]
fn to_rust_gives_an_expression() -> Result<(), syn::Error> {
    let locator = get_by_role(role::Dialog)
        .name("Move")
        .get_by_role(role::Button)
        .name("Move");
    let expr = locator.to_rust("ui")?;
    let file: syn::File = syn::parse_quote! { fn f() { #expr; } };
    insta::assert_snapshot!(prettyplease::unparse(&file));
    Ok(())
}

#[test]
fn parse_error_messages() {
    let message = |s: &str| match s.parse::<Locator>() {
        Err(error) => error.to_string(),
        Ok(locator) => panic!("{s} parsed as {locator}"),
    };
    insta::assert_snapshot!("unknown_role", message(r#"role=buton[name="Delete"]"#));
    insta::assert_snapshot!("s_flag", message(r#"text="x"s"#));
    insta::assert_snapshot!("unknown_attribute", message(r#"role=button[nmae="x"]"#));
    insta::assert_snapshot!("must_start_with_a_scope", message("first"));
}

#[test]
fn resolution_error_messages() {
    use icedwright_semantics::TreeBuilder;
    let tree = TreeBuilder::window("Todo")
        .child(role::List, "", |l| {
            l.test_id("todo-list")
                .child(role::ListItem, "Buy milk", |i| {
                    i.child(role::Button, "Delete", |b| b)
                        .child(role::Button, "Delete all", |b| b)
                })
        })
        .text("Submit")
        .build();
    let text = |result: Result<_, Error>| match result {
        Err(error) => error.to_string(),
        Ok(id) => panic!("resolved {id:?}"),
    };
    insta::assert_snapshot!(
        "ambiguous",
        text(resolve(
            &tree,
            &get_by_role(role::Button).name(TextMatch::contains("Delete"))
        ))
    );
    insta::assert_snapshot!(
        "not_found",
        text(resolve(&tree, &get_by_role(role::Button).name("Submit")))
    );
    insta::assert_snapshot!(
        "role_mismatch",
        text(resolve(
            &tree,
            &get_by_test_id("todo-list").into_role::<role::CheckBox>()
        ))
    );
}

/// A Scope implementer that counts `map_locator` calls, proving each provided method changes
/// only the locator.
#[derive(Debug)]
struct Counted<R: RoleKind> {
    locator: Locator<R>,
    calls: usize,
}

impl<R: RoleKind> Scope for Counted<R> {
    type Role = R;
    type With<R2: RoleKind> = Counted<R2>;

    fn map_locator<R2: RoleKind>(self, f: impl FnOnce(Locator<R>) -> Locator<R2>) -> Counted<R2> {
        Counted {
            locator: f(self.locator),
            calls: self.calls + 1,
        }
    }

    fn as_locator(&self) -> &Locator<R> {
        &self.locator
    }
}

#[test]
fn every_scope_method_maps_the_locator_once() {
    let start = || Counted {
        locator: get_by_role(role::TreeItem),
        calls: 0,
    };
    let check = |counted: Counted<role::TreeItem>, plain: Locator<role::TreeItem>| {
        assert_eq!(counted.calls, 1, "{plain}");
        assert_eq!(counted.locator, plain);
    };
    let base = get_by_role(role::TreeItem);
    check(start().name("a"), base.clone().name("a"));
    check(start().description("a"), base.clone().description("a"));
    check(start().disabled(true), base.clone().disabled(true));
    check(start().focused(true), base.clone().focused(true));
    check(start().current(true), base.clone().current(true));
    check(
        start().include_hidden(true),
        base.clone().include_hidden(true),
    );
    check(start().checked(true), base.clone().checked(true));
    check(start().expanded(true), base.clone().expanded(true));
    check(start().selected(true), base.clone().selected(true));
    check(start().level(2), base.clone().level(2));
    check(
        start().filter(visible(true)),
        base.clone().filter(visible(true)),
    );
    check(
        start().filter_has_text("x"),
        base.clone().filter_has_text("x"),
    );
    check(
        start().and(get_by_text("x")),
        base.clone().and(get_by_text("x")),
    );
    check(
        start().or(get_by_role(role::TreeItem)),
        base.clone().or(get_by_role(role::TreeItem)),
    );
    check(start().right_of("x"), base.clone().right_of("x"));
    check(start().left_of("x"), base.clone().left_of("x"));
    check(start().above("x"), base.clone().above("x"));
    check(start().below("x"), base.clone().below("x"));
    check(start().near("x"), base.clone().near("x"));
    check(
        start().near_within("x", Logical(9.0)),
        base.clone().near_within("x", Logical(9.0)),
    );
    check(start().first(), base.clone().first());
    check(start().last(), base.clone().last());
    check(start().nth(3), base.clone().nth(3));

    let button: Counted<role::Button> = start().get_by_role(role::Button);
    assert_eq!(button.calls, 1);
    let any: Counted<AnyRole> = start().get_by_text("x");
    assert_eq!(any.calls, 1);
    let any: Counted<AnyRole> = start()
        .get_by_test_id("x")
        .get_by_label("y")
        .get_by_placeholder("z");
    assert_eq!(any.calls, 3);
    let narrowed: Counted<role::CheckBox> = any.into_role::<role::CheckBox>();
    assert_eq!(narrowed.calls, 4);
    let erased: Counted<AnyRole> = narrowed.any_role().of_type("app").get_by_tooltip("t");
    assert_eq!(erased.calls, 7);
    let link: Counted<role::Link> = erased.locator(get_by_role(role::Link));
    assert_eq!(link.calls, 8);
    assert_eq!(link.as_locator().to_string(), link.locator.to_string());
}

fn text_strategy() -> impl Strategy<Value = TextMatch> {
    let literal = prop_oneof![
        "[a-zA-Z0-9 ]{0,10}",
        any::<String>(),
        Just("quote \" back \\ >> ) [ /".to_owned()),
    ];
    let pattern = proptest::sample::select(
        &[
            r"^\d+$", "a/b", r"a\\/b", "x|y", "(?:ab)+", r"\[", "[a-z]{2}",
        ][..],
    );
    prop_oneof![
        (literal.clone(), any::<bool>(), any::<bool>()).prop_map(|(t, i, w)| {
            let m = TextMatch::exact(t);
            let m = if i { m.ignore_case() } else { m };
            if w { m.preserve_whitespace() } else { m }
        }),
        (literal, any::<bool>()).prop_map(|(t, i)| {
            let m = TextMatch::contains(t);
            if i { m.ignore_case() } else { m }
        }),
        (pattern, any::<bool>()).prop_map(|(p, i)| {
            let m = TextMatch::regex(p);
            if i { m.ignore_case() } else { m }
        }),
    ]
}

fn start_strategy() -> impl Strategy<Value = Locator> {
    prop_oneof![
        Just(page().any_role()),
        proptest::sample::select(Role::ALL).prop_map(get_by_role_dyn),
        text_strategy().prop_map(get_by_text),
        text_strategy().prop_map(get_by_label),
        text_strategy().prop_map(get_by_placeholder),
        text_strategy().prop_map(get_by_tooltip),
        "[a-z-]{1,8}|[A-Z \"]{1,4}".prop_map(|id: String| get_by_test_id(id)),
        "[a-z]{1,6}".prop_map(get_by_widget_id),
        "[a-z_:]{1,10}".prop_map(of_type),
    ]
}

#[derive(Debug, Clone)]
enum Op {
    Name(TextMatch),
    Description(TextMatch),
    State(StateName, StateValue),
    Hidden(bool),
    Scope(Locator),
    HasText(TextMatch),
    NotText(TextMatch),
    Has(Locator),
    And(Locator),
    Or(Locator),
    Right(Locator),
    Near(Locator, Option<u16>),
    Visible(bool),
    AsRole(Role),
    First,
    Last,
    Nth(usize),
}

fn op_strategy() -> impl Strategy<Value = Op> {
    let state_value = prop_oneof![
        any::<bool>().prop_map(StateValue::Bool),
        Just(StateValue::Mixed)
    ];
    prop_oneof![
        text_strategy().prop_map(Op::Name),
        text_strategy().prop_map(Op::Description),
        (proptest::sample::select(StateName::ALL), state_value).prop_map(|(s, v)| Op::State(s, v)),
        any::<bool>().prop_map(Op::Hidden),
        start_strategy().prop_map(Op::Scope),
        text_strategy().prop_map(Op::HasText),
        text_strategy().prop_map(Op::NotText),
        start_strategy().prop_map(Op::Has),
        start_strategy().prop_map(Op::And),
        start_strategy().prop_map(Op::Or),
        start_strategy().prop_map(Op::Right),
        (start_strategy(), proptest::option::of(0u16..4000)).prop_map(|(l, d)| Op::Near(l, d)),
        any::<bool>().prop_map(Op::Visible),
        proptest::sample::select(Role::ALL).prop_map(Op::AsRole),
        Just(Op::First),
        Just(Op::Last),
        (0usize..50).prop_map(Op::Nth),
    ]
}

fn apply(locator: Locator, op: Op) -> Locator {
    match op {
        Op::Name(m) => locator.name(m),
        Op::Description(m) => locator.description(m),
        Op::State(s, v) => locator.has_state(s, v),
        Op::Hidden(on) => locator.include_hidden(on),
        Op::Scope(inner) => locator.locator(inner),
        Op::HasText(m) => locator.filter_has_text(m),
        Op::NotText(m) => locator.filter(has_not_text(m)),
        Op::Has(inner) => locator.filter(has(inner)),
        Op::And(inner) => locator.and(inner),
        Op::Or(inner) => locator.or(inner),
        Op::Right(inner) => locator.right_of(inner),
        Op::Near(inner, None) => locator.near(inner),
        Op::Near(inner, Some(d)) => locator.near_within(inner, Logical(f32::from(d) / 4.0)),
        Op::Visible(on) => locator.filter(visible(on)),
        Op::AsRole(role) => {
            let steps = format!("{locator} >> as-role={role}");
            steps.parse().unwrap_or(locator)
        }
        Op::First => locator.first(),
        Op::Last => locator.last(),
        Op::Nth(n) => locator.nth(n),
    }
}

fn locator_strategy() -> impl Strategy<Value = Locator> {
    (
        start_strategy(),
        proptest::collection::vec(op_strategy(), 0..6),
    )
        .prop_map(|(start, ops)| ops.into_iter().fold(start, apply))
}

proptest! {
    #![proptest_config(seeded("display_and_from_str_round_trip"))]
    #[test]
    fn display_and_from_str_round_trip(locator in locator_strategy()) {
        let text = locator.to_string();
        let parsed = text.parse::<Locator>();
        prop_assert!(parsed.is_ok(), "{}: {:?}", text, parsed);
        let parsed = parsed.unwrap_or_else(|_| locator.clone());
        prop_assert_eq!(&parsed, &locator, "{}", text);
        prop_assert_eq!(parsed.to_string(), text);
    }
}

proptest! {
    #![proptest_config(seeded("typed_locators_recover_their_role"))]
    #[test]
    fn typed_locators_recover_their_role(start in locator_strategy(), name in "[a-z ]{0,6}") {
        let typed = start.get_by_role(role::Button).name(name.as_str());
        let back = typed.to_string().parse::<Locator>().map(|l| l.try_into_role::<role::Button>());
        prop_assert!(matches!(&back, Ok(Ok(l)) if *l == typed), "{}", typed);
    }
}

proptest! {
    #![proptest_config(seeded("the_parser_never_panics"))]
    #[test]
    fn the_parser_never_panics(input in "\\PC{0,40}|(role|text|has|near|nth)=[\\[\\]\"()/>a-z0-9 ,.\\\\]{0,20}") {
        let _ = input.parse::<Locator>();
    }
}
