//! Every form of the selector grammar, written once with `sel!`, parsed once at run time and
//! built once with the builder methods, each pair agreeing and finding the same nodes in the
//! annotated build. The "Selectors" reference page includes the strings from here.

mod common;

use icedwright::prelude::*;
use icedwright_locator::{StateName, StateValue, has, has_not_text, visible};
use todo::Ids;

/// One selector three ways: the `sel!` literal, the same string, and the builder form.
struct Case {
    macro_form: Locator,
    string: &'static str,
    builder: Locator,
}

macro_rules! case {
    ($selector:literal, $builder:expr) => {
        Case {
            macro_form: sel!($selector).any_role(),
            string: $selector,
            builder: $builder.any_role(),
        }
    };
}

fn cases() -> Vec<Case> {
    vec![
        // --8<-- [start:selectors]
        case!(
            r#"role=button[name="Add"]"#,
            get_by_role(role::Button).name("Add")
        ),
        case!(
            r#"role=listitem[name="Buy milk"] >> role=button[name="Delete"]"#,
            get_by_role(role::ListItem)
                .name("Buy milk")
                .get_by_role(role::Button)
                .name("Delete")
        ),
        case!(
            r#"test-id="todo-list" >> role=listitem >> has-text="Buy milk"c >> nth=0"#,
            get_by_test_id(Ids::TodoList)
                .get_by_role(role::ListItem)
                .filter(has_text(TextMatch::contains("Buy milk")))
                .nth(0)
        ),
        case!(
            r#"role=textbox >> right-of=(text="New item") >> first"#,
            get_by_role(role::TextBox)
                .right_of(get_by_text("New item"))
                .first()
        ),
        case!(
            r#"role=checkbox[name="Water the beans"][checked=false]"#,
            get_by_role(role::CheckBox)
                .name("Water the beans")
                .checked(false)
        ),
        case!(
            r#"text="Show completed" >> as-role=checkbox"#,
            get_by_text("Show completed").into_role::<role::CheckBox>()
        ),
        case!(
            r#"text=/^Water the/"#,
            get_by_text(TextMatch::regex("^Water the"))
        ),
        case!(
            r#"role=togglebutton[name="all"i][pressed]"#,
            get_by_role(role::ToggleButton)
                .name(TextMatch::exact("all").ignore_case())
                .pressed(true)
        ),
        case!(
            r#"placeholder="What needs doing?""#,
            get_by_placeholder("What needs doing?")
        ),
        case!(r#"label="New item""#, get_by_label("New item")),
        case!(
            r#"role=listitem >> has=(role=checkbox[checked])"#,
            get_by_role(role::ListItem).filter(has(get_by_role(role::CheckBox).checked(true)))
        ),
        case!(
            r#"role=listitem >> has-not-text="Buy milk"c"#,
            get_by_role(role::ListItem).filter(has_not_text(TextMatch::contains("Buy milk")))
        ),
        case!(
            r#"role=list[name="Todos"] >> role=listitem >> last"#,
            get_by_role(role::List)
                .name("Todos")
                .get_by_role(role::ListItem)
                .last()
        ),
        case!(
            r#"role=button[name="Reload"][busy=false]"#,
            get_by_role(role::Button)
                .name("Reload")
                .has_state(StateName::Busy, StateValue::Bool(false))
        ),
        case!(
            r#"role=button[name="Add"] >> or=(role=button[name="Reload"])"#,
            get_by_role(role::Button)
                .name("Add")
                .or(get_by_role(role::Button).name("Reload"))
        ),
        case!(
            r#"role=listitem >> and=(role=listitem[name="Buy milk"])"#,
            get_by_role(role::ListItem).and(get_by_role(role::ListItem).name("Buy milk"))
        ),
        case!(
            r#"role=togglebutton >> below=(role=textbox[name="New item"])"#,
            get_by_role(role::ToggleButton).below(get_by_role(role::TextBox).name("New item"))
        ),
        case!(
            r#"role=button[name="Delete"] >> visible=true"#,
            get_by_role(role::Button)
                .name("Delete")
                .filter(visible(true))
        ),
        case!(
            r#"role=combobox[name="Sort"][include-hidden]"#,
            get_by_role(role::ComboBox)
                .name("Sort")
                .include_hidden(true)
        ),
        // --8<-- [end:selectors]
    ]
}

// milestone: Core
#[test]
fn every_selector_form_agrees_with_its_builder_and_finds_the_same_nodes() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans"])?;
    h.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let tree = h.tree()?;
    for case in cases() {
        let parsed: Locator = case.string.parse()?;
        assert_eq!(parsed, case.macro_form, "{}", case.string);
        assert_eq!(parsed, case.builder, "{}", case.string);
        let printed = parsed.to_string();
        assert_eq!(printed.parse::<Locator>()?, parsed, "{printed}");
        let found = parsed.count(&tree);
        assert!(found > 0, "{} matched nothing", case.string);
        assert_eq!(case.builder.count(&tree), found, "{}", case.string);
        expect(h.locate(&case.macro_form)).to_have_count(found)?;
    }
    Ok(())
}

// --8<-- [start:parsed]
// milestone: Core
#[test]
fn a_parsed_selector_drives_the_app_like_its_macro_form() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk"])?;
    let toggle = sel!(r#"text="Show completed" >> as-role=checkbox"#);
    h.locate(&toggle).uncheck()?;
    let parsed: Locator = r#"text="Show completed" >> as-role=checkbox"#.parse()?;
    let parsed = parsed.try_into_role::<role::CheckBox>()?;
    h.locate(&parsed).check()?;
    expect(h.locate(&toggle)).to_be_checked()?;
    let delete = sel!(
        r#"test-id="todo-list" >> role=listitem[name="Buy milk"] >> role=button[name="Delete"]"#
    );
    h.locate(&delete).click()?;
    expect(h.locate(sel!(r#"role=dialog[name="Delete Buy milk?"]"#))).to_be_visible()?;
    Ok(())
}
// --8<-- [end:parsed]
