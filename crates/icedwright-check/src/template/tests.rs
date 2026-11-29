use icedwright_semantics::yaml::{self, YamlOptions};
use icedwright_semantics::{NodeId, SemanticTree, TreeBuilder};
use icedwright_types::{Checked, Role, StateName, StateValue, role};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

use super::*;

fn seeded(name: &str) -> Config {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Config {
        rng_seed: RngSeed::Fixed(seed),
        cases: 128,
        failure_persistence: None,
        ..Config::default()
    }
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn todo_tree() -> SemanticTree {
    TreeBuilder::window("Todo")
        .child(role::Heading, "Todo", |h| h.level(1))
        .child(role::List, "Items", |l| {
            l.child(role::ListItem, "", |i| {
                i.child(role::CheckBox, "Water the beans", |c| c.checked(false))
                    .child(role::Button, "Delete", |b| b)
            })
            .child(role::ListItem, "", |i| {
                i.child(role::CheckBox, "Sow the leeks", |c| c.checked(true))
                    .child(role::Button, "Delete", |b| b.disabled(true))
            })
        })
        .child(role::TextBox, "New item", |t| {
            t.value("Plant garlic").placeholder("What needs doing?")
        })
        .child(role::Slider, "Volume", |s| s.range(0.5, 0.0..=1.0))
        .build()
}

fn window(tree: &SemanticTree) -> NodeId {
    tree.roots()
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no window"))
}

fn node(tree: &SemanticTree, role: Role) -> NodeId {
    tree.iter()
        .find(|n| n.role == role)
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no {role:?}"))
}

fn check(template: &str, tree: &SemanticTree, root: NodeId) -> Result<MatchReport, TemplateError> {
    Ok(Template::parse(template)?.matches(tree, root))
}

fn mismatch(report: &MatchReport) -> &Mismatch {
    report
        .mismatch
        .as_ref()
        .unwrap_or_else(|| panic!("expected a mismatch:\n{}", report.actual))
}

#[test]
fn the_writer_output_is_what_the_matcher_sees() {
    let tree = todo_tree();
    let actual = yaml::write(&tree, window(&tree), &YamlOptions::default());
    assert!(
        actual.contains("- checkbox \"Water the beans\" [checked=false]"),
        "{actual}"
    );
}

#[test]
fn a_partial_template_matches() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"
        - list "Items":
          - listitem:
            - checkbox "Water the beans" [checked=false]
          - listitem:
            - button "Delete" [disabled]
        - textbox "New item": Plant garlic
        "#,
        &tree,
        window(&tree),
    )?;
    assert!(report.is_match(), "{report}");
    assert_eq!(report.to_string(), "the template matches");
    Ok(())
}

#[test]
fn entries_match_deep_below_the_top_level() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"- checkbox "Sow the leeks" [checked]"#,
        &tree,
        window(&tree),
    )?;
    assert!(report.is_match(), "{report}");
    Ok(())
}

#[test]
fn the_subject_itself_can_match() -> TestResult {
    let tree = todo_tree();
    let list = node(&tree, Role::List);
    assert!(check(r#"- list "Items""#, &tree, list)?.is_match());
    assert!(check(r#"- listitem: Sow the leeks Delete"#, &tree, list)?.is_match());
    let report = check(r#"- textbox "New item""#, &tree, list)?;
    assert_eq!(mismatch(&report).reason, Reason::Missing);
    Ok(())
}

#[test]
fn a_missing_node_is_reported_with_its_line() -> TestResult {
    let tree = todo_tree();
    let report = check(
        "\n- list \"Items\":\n  - listitem:\n    - checkbox \"Weed the onions\"\n",
        &tree,
        window(&tree),
    )?;
    let found = mismatch(&report);
    assert_eq!(found.line, 4);
    assert_eq!(found.template_index, 3);
    assert_eq!(found.expected, "checkbox \"Weed the onions\"");
    assert!(matches!(found.reason, Reason::Name { .. }), "{found:?}");
    let text = report.to_string();
    assert!(
        text.starts_with(
            "template line 4: expected checkbox \"Weed the onions\", found checkbox \"Water the beans\" [checked=false]: name is \"Water the beans\""
        ),
        "{text}"
    );
    assert!(
        text.contains(">     - checkbox \"Weed the onions\""),
        "{text}"
    );
    assert!(text.contains("actual, where it was looked for:"), "{text}");
    Ok(())
}

#[test]
fn a_node_of_a_role_not_there_is_missing() -> TestResult {
    let tree = todo_tree();
    let report = check("- dialog \"Delete item?\"", &tree, window(&tree))?;
    let found = mismatch(&report);
    assert_eq!(found.reason, Reason::Missing);
    assert_eq!(found.found, None);
    assert!(
        report
            .to_string()
            .starts_with("template line 1: expected dialog \"Delete item?\", found no match")
    );
    Ok(())
}

#[test]
fn extra_nodes_are_allowed_by_default() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"
        - list:
          - listitem:
            - button "Delete"
        "#,
        &tree,
        window(&tree),
    )?;
    assert!(report.is_match(), "{report}");
    Ok(())
}

#[test]
fn a_wrong_state_says_which() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"- checkbox "Sow the leeks" [checked=false]"#,
        &tree,
        window(&tree),
    )?;
    let found = mismatch(&report);
    assert_eq!(
        found.reason,
        Reason::State {
            state: StateName::Checked,
            expected: StateValue::Bool(false),
            found: Some(StateValue::Bool(true)),
        }
    );
    assert!(
        report.to_string().starts_with(
            "template line 1: expected checkbox \"Sow the leeks\" [checked=false], found checkbox \"Sow the leeks\" [checked]: state checked is true, expected false"
        ),
        "{report}"
    );
    Ok(())
}

#[test]
fn a_state_no_source_reports_is_not_false() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"- button "Delete" [expanded=false]"#,
        &tree,
        window(&tree),
    )?;
    let found = mismatch(&report);
    assert_eq!(
        found.reason,
        Reason::State {
            state: StateName::Expanded,
            expected: StateValue::Bool(false),
            found: None,
        }
    );
    assert!(
        report
            .to_string()
            .contains("state expanded is not reported")
    );
    // A derived flag is always known, so false matches when it is not set.
    assert!(check(r#"- button "Delete" [hidden=false]"#, &tree, window(&tree))?.is_match());
    Ok(())
}

#[test]
fn siblings_must_keep_their_order() -> TestResult {
    let tree = todo_tree();
    let report = check(
        r#"
        - list:
          - listitem:
            - button "Delete"
            - checkbox
        "#,
        &tree,
        window(&tree),
    )?;
    let found = mismatch(&report);
    assert_eq!(found.reason, Reason::OutOfOrder { after: 4 });
    assert!(
        report
            .to_string()
            .starts_with("template line 5: expected checkbox after line 4, found it before"),
        "{report}"
    );
    Ok(())
}

#[test]
fn top_level_entries_keep_document_order() -> TestResult {
    let tree = todo_tree();
    let ordered = "- heading \"Todo\"\n- slider \"Volume\"";
    assert!(check(ordered, &tree, window(&tree))?.is_match());
    let reversed = "- slider \"Volume\"\n- heading \"Todo\"";
    let report = check(reversed, &tree, window(&tree))?;
    assert_eq!(mismatch(&report).reason, Reason::OutOfOrder { after: 1 });
    Ok(())
}

#[test]
fn children_equal_rejects_an_extra_node() -> TestResult {
    let tree = todo_tree();
    let item = r#"
        - list:
          - /children: equal
          - listitem
        "#;
    let report = check(item, &tree, window(&tree))?;
    let found = mismatch(&report);
    assert_eq!(found.reason, Reason::Extra);
    assert_eq!(found.line, 3);
    assert!(
        report.to_string().starts_with(
            "template line 3: the children must be exactly those listed, found an extra listitem"
        ),
        "{report}"
    );

    let both = r#"
        - list:
          - /children: equal
          - listitem
          - listitem
        "#;
    assert!(check(both, &tree, window(&tree))?.is_match());
    Ok(())
}

#[test]
fn children_equal_at_the_top_compares_the_subject_children() -> TestResult {
    let tree = todo_tree();
    let list = node(&tree, Role::List);
    let template = r#"
        - /children: equal
        - listitem:
          - checkbox "Water the beans"
        - listitem:
          - checkbox "Sow the leeks"
        "#;
    assert!(check(template, &tree, list)?.is_match());
    let short = r#"
        - /children: equal
        - listitem:
          - checkbox "Water the beans"
        "#;
    assert_eq!(mismatch(&check(short, &tree, list)?).reason, Reason::Extra);
    Ok(())
}

#[test]
fn deep_equal_checks_every_level() -> TestResult {
    let tree = TreeBuilder::window("Tools")
        .child(role::Toolbar, "Formatting", |t| {
            t.child(role::Button, "Bold", |b| b)
                .child(role::Button, "Italic", |b| b)
        })
        .build();
    let toolbar = node(&tree, Role::Toolbar);
    let shallow = r#"
        - /children: equal
        - button "Bold"
        - button "Italic"
        "#;
    assert!(check(shallow, &tree, toolbar)?.is_match());
    let deep = r#"
        - /children: deep-equal
        - button "Bold"
        - button "Italic"
        "#;
    let report = check(deep, &tree, toolbar)?;
    let found = mismatch(&report);
    assert_eq!(found.reason, Reason::Extra);
    assert_eq!(found.found.as_deref(), Some("text: Bold"));
    let complete = r#"
        - /children: deep-equal
        - button "Bold":
          - text: Bold
        - button "Italic":
          - text: Italic
        "#;
    assert!(
        check(complete, &tree, toolbar)?.is_match(),
        "{}",
        check(complete, &tree, toolbar)?
    );
    Ok(())
}

#[test]
fn regex_names_and_text() -> TestResult {
    let tree = todo_tree();
    let root = window(&tree);
    assert!(check(r"- checkbox /^Sow( the)? leeks$/", &tree, root)?.is_match());
    assert!(check(r"- textbox: /garlic$/", &tree, root)?.is_match());
    assert!(check(r#"- textbox: "Plant   garlic""#, &tree, root)?.is_match());
    let report = check(r"- textbox: /onions/", &tree, root)?;
    assert_eq!(
        mismatch(&report).reason,
        Reason::Text {
            found: "Plant garlic".to_owned()
        }
    );
    Ok(())
}

#[test]
fn other_attributes_match() -> TestResult {
    let tree = todo_tree();
    let root = window(&tree);
    assert!(check("- heading [level=1]", &tree, root)?.is_match());
    assert!(check("- slider [value=0.5] [max=1]", &tree, root)?.is_match());
    assert!(
        check(
            r#"- textbox [placeholder="What needs doing?"]"#,
            &tree,
            root
        )?
        .is_match()
    );
    let report = check("- heading [level=2]", &tree, root)?;
    assert_eq!(
        mismatch(&report).reason,
        Reason::Attribute {
            name: "level".to_owned(),
            expected: "2".to_owned(),
            found: Some("1".to_owned()),
        }
    );
    Ok(())
}

#[test]
fn every_state_form_parses() -> TestResult {
    let template = Template::parse(
        "- checkbox [checked] [checked=mixed] [checked=false] [disabled] [expanded=true]",
    )?;
    let Some(entry) = template.root.entries.first() else {
        panic!("no entry");
    };
    assert_eq!(
        entry.attrs,
        vec![
            Attr::State(StateName::Checked, StateValue::Bool(true)),
            Attr::State(StateName::Checked, StateValue::Mixed),
            Attr::State(StateName::Checked, StateValue::Bool(false)),
            Attr::State(StateName::Disabled, StateValue::Bool(true)),
            Attr::State(StateName::Expanded, StateValue::Bool(true)),
        ]
    );
    assert_eq!(StateValue::from(Checked::Mixed), StateValue::Mixed);
    Ok(())
}

#[test]
fn quoted_names_unescape() -> TestResult {
    let template = Template::parse(r#"- button "Say \"hi\"\n\u{41}\\""#)?;
    let Some(entry) = template.root.entries.first() else {
        panic!("no entry");
    };
    let Some(name) = &entry.name else {
        panic!("no name");
    };
    assert!(name.matches("Say \"hi\" A\\"));
    Ok(())
}

#[test]
fn directives_and_values_parse() -> TestResult {
    let template = Template::parse(
        "- /children: deep-equal\n- textbox \"Notes\":\n  - /value: Hello\n  - text: Hi",
    )?;
    assert_eq!(template.root.mode, Some(Children::DeepEqual));
    let Some(entry) = template.root.entries.first() else {
        panic!("no entry");
    };
    assert!(entry.text.as_ref().is_some_and(|t| t.matches("Hello")));
    assert_eq!(entry.children.entries.len(), 1);
    assert_eq!(
        template.source(),
        "- /children: deep-equal\n- textbox \"Notes\":\n  - /value: Hello\n  - text: Hi\n"
    );
    Ok(())
}

fn parse_error(source: &str) -> TemplateError {
    match Template::parse(source) {
        Ok(template) => panic!("parsed: {template:?}"),
        Err(error) => error,
    }
}

#[test]
fn parse_errors_point_at_the_problem() {
    let error = parse_error("  - list:\n    - buton \"Save\"");
    assert_eq!((error.line, error.column), (2, 5));
    assert_eq!(
        error.message,
        "unknown role `buton`; did you mean `button`?"
    );
    assert_eq!(
        error.to_string(),
        "template line 2, column 5: unknown role `buton`; did you mean `button`?\n    - buton \"Save\"\n      ^"
    );

    let error = parse_error("- list:\n      - listitem");
    assert_eq!(error.message, "entry is indented under nothing");

    let error = parse_error("- list:\n   - listitem");
    assert_eq!(
        error.message,
        "indentation must be a multiple of two spaces"
    );

    let error = parse_error("- button \"Save");
    assert_eq!((error.line, error.column), (1, 10));
    assert_eq!(error.message, "unterminated string");

    let error = parse_error("- button [disabld]");
    assert_eq!(error.column, 11);
    assert_eq!(
        error.message,
        "unknown attribute `disabld`; did you mean `disabled`?"
    );

    let error = parse_error("- button [checked=maybe]");
    assert_eq!(error.column, 19);

    let error = parse_error("- button\n- /children: equal");
    assert_eq!(error.message, "`/children` must be the first entry");

    let error = parse_error("- /children: same");
    assert!(error.message.contains("not `same`"), "{}", error.message);

    let error = parse_error("- button /unclosed");
    assert_eq!(error.message, "unterminated `/regex/`");

    let error = parse_error("- text: /a/b/");
    assert_eq!(
        error.message,
        "unexpected text after the closing `/` of the regex; quote text that starts and ends with `/`"
    );
    let error = parse_error("- text: \"a\" b");
    assert_eq!(error.message, "unexpected text after the closing quote");

    let error = parse_error("- button /(/");
    assert_eq!(error.column, 10);

    let error = parse_error("button");
    assert_eq!(error.message, "expected `- ` to start an entry");

    let error = parse_error("   \n");
    assert_eq!(error.message, "a template needs at least one entry");

    let error = parse_error("- /value: x");
    assert_eq!(error.message, "`/value` must be the first child of a node");
}

#[test]
fn from_str_parses() {
    assert!("- button".parse::<Template>().is_ok());
}

/// A generated node: role, name and children, written as semantic YAML by hand.
#[derive(Debug, Clone)]
enum Gen {
    Text(String),
    Control(&'static str, String, bool),
    Group(String, Vec<Gen>),
}

fn gen_node() -> impl Strategy<Value = Gen> {
    let words = prop::sample::select(vec!["Save", "Open", "Close", "Beans", "Leeks"]);
    let leaf = prop_oneof![
        words.clone().prop_map(|w| Gen::Text(w.to_owned())),
        (
            prop::sample::select(vec!["button", "checkbox", "link", "tab"]),
            words.clone(),
            any::<bool>()
        )
            .prop_map(|(role, name, flag)| Gen::Control(role, name.to_owned(), flag)),
    ];
    leaf.prop_recursive(3, 24, 4, move |inner| {
        (words.clone(), prop::collection::vec(inner, 1..4))
            .prop_map(|(name, children)| Gen::Group(name.to_owned(), children))
    })
}

fn write_gen(node: &Gen, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    match node {
        Gen::Text(text) => out.push_str(&format!("{pad}- text: {text}\n")),
        Gen::Control("checkbox", name, flag) => {
            out.push_str(&format!("{pad}- checkbox \"{name}\" [checked={flag}]\n"))
        }
        Gen::Control(role, name, true) => {
            out.push_str(&format!("{pad}- {role} \"{name}\" [disabled]\n"));
        }
        Gen::Control(role, name, false) => out.push_str(&format!("{pad}- {role} \"{name}\"\n")),
        Gen::Group(name, children) => {
            out.push_str(&format!("{pad}- group \"{name}\":\n"));
            for child in children {
                write_gen(child, depth + 1, out);
            }
        }
    }
}

/// Removes the entries at the chosen line indices along with everything indented under them.
fn delete_subtrees(yaml: &str, chosen: &[bool]) -> String {
    let mut out = String::new();
    let mut cutting: Option<usize> = None;
    for (index, line) in yaml.lines().enumerate() {
        let depth = (line.len() - line.trim_start().len()) / 2;
        if let Some(cut) = cutting {
            if depth > cut {
                continue;
            }
            cutting = None;
        }
        if chosen.get(index).copied().unwrap_or(false) {
            cutting = Some(depth);
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

proptest! {
    #![proptest_config(seeded("a_tree_matches_its_own_yaml_with_nodes_deleted"))]

    #[test]
    fn a_tree_matches_its_own_yaml_with_nodes_deleted(
        nodes in prop::collection::vec(gen_node(), 1..5),
        chosen in prop::collection::vec(any::<bool>(), 64),
    ) {
        let mut source = String::new();
        for node in &nodes {
            write_gen(node, 0, &mut source);
        }
        let tree = yaml::read(&source).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let root = tree.roots().first().copied().ok_or_else(|| TestCaseError::fail("no root"))?;
        let written = yaml::write(&tree, root, &YamlOptions::default());
        let template = delete_subtrees(&written, &chosen);
        prop_assume!(!template.trim().is_empty());
        let parsed = Template::parse(&template).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let report = parsed.matches(&tree, root);
        prop_assert!(report.is_match(), "{}\n{}", template, report);
    }
}
