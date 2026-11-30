//! The query engine over hand-built trees.

use icedwright_locator::*;
use icedwright_semantics::{NodeId, SemanticTree, TreeBuilder, yaml};

fn todo() -> SemanticTree {
    TreeBuilder::window("Todo")
        .child(role::TextBox, "New item", |t| {
            t.test_id("new-item")
                .placeholder("What needs doing?")
                .value("")
                .bounds(100.0, 0.0, 200.0, 30.0)
        })
        .generic(|g| {
            g.text_at(
                "Server",
                icedwright_types::Rect::new((0.0, 40.0).into(), (80.0, 20.0).into()),
            )
        })
        .child(role::TextBox, "Server address", |t| {
            t.bounds(90.0, 40.0, 200.0, 20.0)
        })
        .child(role::List, "", |list| {
            list.test_id("todo-list")
                .child(role::ListItem, "", |item| {
                    item.child(role::CheckBox, "Buy milk", |c| c.checked(false))
                        .child(role::Button, "Delete", |b| b.tooltip("Remove"))
                })
                .child(role::ListItem, "", |item| {
                    item.child(role::CheckBox, "Walk the dog", |c| c.checked(true))
                        .child(role::Button, "Delete", |b| b)
                })
                .child(role::ListItem, "", |item| {
                    item.child(role::CheckBox, "Water plants", |c| c).child(
                        role::Button,
                        "Delete all",
                        |b| b.disabled(true),
                    )
                })
        })
        .generic(|g| g.text("3").text("items").text("left"))
        .build()
}

fn names(tree: &SemanticTree, ids: &[NodeId]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| tree.get(*id))
        .map(|n| n.name.clone().unwrap_or_else(|| n.path.to_string()))
        .collect()
}

fn found<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Vec<String> {
    names(tree, &resolve_all(tree, locator).matches)
}

#[test]
fn roles_and_names() {
    let tree = todo();
    assert_eq!(
        found(&tree, &get_by_role(role::Button).name("Delete")),
        ["Delete", "Delete"]
    );
    assert_eq!(
        found(
            &tree,
            &get_by_role(role::Button).name(TextMatch::contains("Delete"))
        )
        .len(),
        3
    );
    assert!(found(&tree, &get_by_role(role::Button).name("delete")).is_empty());
    assert_eq!(
        found(
            &tree,
            &get_by_role(role::Button).name(TextMatch::regex("all$"))
        ),
        ["Delete all"]
    );
}

#[test]
fn text_finds_the_smallest_node_and_joins_siblings() {
    let tree = todo();
    let three = resolve_all(&tree, &get_by_text("3 items left")).matches;
    assert_eq!(three.len(), 1);
    let node = tree.get(three[0]);
    assert_eq!(
        node.map(|n| n.role),
        Some(Role::Generic),
        "the row, not its pieces"
    );
    let milk = resolve_all(&tree, &get_by_text("Buy milk")).matches;
    assert_eq!(milk.len(), 1);
    assert_eq!(tree.get(milk[0]).map(|n| n.role), Some(Role::Text));
    assert!(found(&tree, &get_by_text("Buy")).is_empty());
    assert_eq!(
        found(&tree, &get_by_text(TextMatch::contains("Buy"))).len(),
        1
    );
    assert_eq!(found(&tree, &"Buy milk".into_locator()).len(), 1);
}

#[test]
fn test_ids_widget_ids_types_placeholders_tooltips_labels() {
    let tree = todo();
    assert_eq!(found(&tree, &get_by_test_id("new-item")), ["New item"]);
    assert!(found(&tree, &get_by_test_id("new-ite")).is_empty());
    assert_eq!(
        found(&tree, &get_by_placeholder("What needs doing?")),
        ["New item"]
    );
    assert_eq!(found(&tree, &get_by_tooltip("Remove")), ["Delete"]);
    assert_eq!(found(&tree, &get_by_label("New item")), ["New item"]);
    assert!(
        found(&tree, &get_by_label("Delete")).is_empty(),
        "buttons are not form controls"
    );
    assert_eq!(
        found(&tree, &of_type("app")).len(),
        resolve_all(&tree, &of_type("app")).matches.len()
    );
    assert!(found(&tree, &of_type("text")).len() >= 3);

    let widget = TreeBuilder::window("W")
        .child(role::Button, "Go", |b| b.widget_id("go"))
        .build();
    assert_eq!(found(&widget, &get_by_widget_id("go")), ["Go"]);
    assert!(found(&widget, &get_by_widget_id("stop")).is_empty());
}

#[test]
fn visible_text_of_an_unannotated_input_matches_placeholder() {
    let raw = icedwright_protocol_fixture();
    let tree = icedwright_semantics::infer(&raw);
    assert_eq!(
        resolve_all(&tree, &get_by_placeholder("Search"))
            .matches
            .len(),
        1
    );
}

fn icedwright_protocol_fixture() -> icedwright_protocol::RawTree {
    use icedwright_protocol::*;
    let size = icedwright_types::Size::new(400.0, 300.0);
    RawTree {
        windows: vec![RawWindow {
            id: None,
            info: Some(RawWindowInfo {
                id: WindowId(0),
                title: "Search".to_owned(),
                size,
                scale_factor: icedwright_types::ScaleFactor::default(),
            }),
            root: RawNode::new(
                RawCall::TextInput {
                    text: "Search".to_owned(),
                },
                icedwright_types::Rect::new((0.0, 0.0).into(), (100.0, 20.0).into()),
            ),
        }],
    }
}

#[test]
fn states_match_only_when_known_and_equal() {
    let tree = todo();
    assert_eq!(
        found(&tree, &get_by_role(role::CheckBox).checked(true)),
        ["Walk the dog"]
    );
    assert_eq!(
        found(&tree, &get_by_role(role::CheckBox).checked(false)),
        ["Buy milk"]
    );
    assert_eq!(
        found(&tree, &get_by_role(role::Button).disabled(false)),
        Vec::<String>::new(),
        "disabled is unknown on the other buttons"
    );
    assert_eq!(
        found(&tree, &get_by_role(role::Button).disabled(true)),
        ["Delete all"]
    );
    assert!(
        found(
            &tree,
            &get_by_role(role::Button).has_state(StateName::Checked, StateValue::Bool(true))
        )
        .is_empty()
    );
}

fn dialog_tree() -> SemanticTree {
    TreeBuilder::window("Todo")
        .child(role::Toolbar, "Tools", |t| {
            t.child(role::Button, "Delete", |b| b)
        })
        .child(role::Button, "Actions", |b| {
            b.owns("actions-menu").bounds(0.0, 100.0, 100.0, 30.0)
        })
        .child(role::Dialog, "Delete Buy milk?", |d| {
            d.modal(true).child(role::Button, "Delete", |b| b)
        })
        .overlay(1, |layer| {
            layer.child(role::Menu, "Actions", |m| {
                m.key("actions-menu")
                    .child(role::MenuItem, "Archive", |i| i)
                    .child(role::MenuItem, "Copy", |i| i.hidden(true))
            })
        })
        .build()
}

#[test]
fn hidden_and_inert_nodes_are_skipped_unless_asked() {
    let tree = dialog_tree();
    let delete = get_by_role(role::Button).name("Delete");
    let matches = resolve_all(&tree, &delete).matches;
    assert_eq!(matches.len(), 1);
    assert!(
        tree.get(matches[0])
            .is_some_and(|n| n.path.to_string().contains("dialog"))
    );
    assert_eq!(
        resolve_all(&tree, &delete.clone().include_hidden(true))
            .matches
            .len(),
        2
    );
    assert_eq!(found(&tree, &get_by_role(role::MenuItem)), ["Archive"]);
    assert_eq!(
        found(&tree, &get_by_role(role::MenuItem).include_hidden(true)),
        ["Archive", "Copy"]
    );
}

#[test]
fn scoping_follows_owns_into_overlays() {
    let tree = dialog_tree();
    let items = get_by_role(role::Button)
        .name("Actions")
        .include_hidden(true)
        .get_by_role(role::MenuItem);
    assert_eq!(found(&tree, &items), ["Archive"]);
    assert!(
        found(
            &tree,
            &get_by_role(role::Toolbar)
                .include_hidden(true)
                .get_by_role(role::MenuItem)
        )
        .is_empty()
    );
}

#[test]
fn order_dedupe_and_or() {
    let tree = todo();
    let rows = get_by_test_id("todo-list").get_by_role(role::ListItem);
    let both = rows
        .clone()
        .get_by_role(role::Button)
        .or(get_by_role(role::Button).name("Delete"));
    assert_eq!(found(&tree, &both), ["Delete", "Delete", "Delete all"]);
    let overlapping = get_by_role(role::List).locator(get_by_role(role::Button));
    assert_eq!(found(&tree, &overlapping).len(), 3);
    assert_eq!(
        found(
            &tree,
            &rows.clone().filter_has_text(TextMatch::contains("milk"))
        )
        .len(),
        1
    );
    assert_eq!(
        found(
            &tree,
            &rows
                .clone()
                .filter(has_not_text(TextMatch::contains("milk")))
        )
        .len(),
        2
    );
    assert_eq!(
        found(
            &tree,
            &rows
                .clone()
                .filter(has(get_by_role(role::Button).disabled(true)))
        )
        .len(),
        1
    );
    assert_eq!(
        found(
            &tree,
            &rows
                .clone()
                .filter(has_not(get_by_role(role::Button).disabled(true)))
        )
        .len(),
        2
    );
    // Both sides of an `or` inside `has` look only inside each row.
    assert_eq!(
        found(
            &tree,
            &rows.clone().filter(has(get_by_role(role::Button)
                .disabled(true)
                .or(get_by_role(role::Button).name("Nowhere"))))
        )
        .len(),
        1
    );
    assert_eq!(
        found(
            &tree,
            &rows.clone().filter(has(get_by_role(role::CheckBox)
                .name("Nowhere")
                .or(get_by_role(role::CheckBox).name("Buy milk"))))
        )
        .len(),
        1
    );
    assert_eq!(found(&tree, &rows.clone().filter(visible(true))).len(), 3);
    assert_eq!(
        found(
            &tree,
            &get_by_role(role::Button).and(get_by_tooltip("Remove"))
        ),
        ["Delete"]
    );
    assert_eq!(
        found(&tree, &get_by_role(role::CheckBox).first()),
        ["Buy milk"]
    );
    assert_eq!(
        found(&tree, &get_by_role(role::CheckBox).last()),
        ["Water plants"]
    );
    assert_eq!(
        found(&tree, &get_by_role(role::CheckBox).nth(1)),
        ["Walk the dog"]
    );
    assert!(found(&tree, &get_by_role(role::CheckBox).nth(5)).is_empty());
}

#[test]
fn an_or_chained_with_locator_searches_inside_the_outer_matches() {
    use icedwright_types::Role;
    let tree = todo();
    let list = get_by_test_id("todo-list");
    let inside = list.clone().locator(
        get_by_role_dyn(Role::CheckBox)
            .name("Buy milk")
            .or(get_by_role_dyn(Role::TextBox)),
    );
    assert_eq!(found(&tree, &inside), ["Buy milk"]);
    let nested =
        list.clone()
            .locator(get_by_role_dyn(Role::CheckBox).name("Nowhere").or(
                get_by_role_dyn(Role::TextBox).or(get_by_role_dyn(Role::Button).name("Delete all")),
            ));
    assert_eq!(found(&tree, &nested), ["Delete all"]);
    let deeper = page().locator(list.locator(
        get_by_role_dyn(Role::TextBox).or(get_by_role_dyn(Role::CheckBox).name("Walk the dog")),
    ));
    assert_eq!(found(&tree, &deeper), ["Walk the dog"]);
    for locator in [inside, nested] {
        let printed: Locator = locator.to_string().parse().unwrap();
        assert_eq!(found(&tree, &printed), found(&tree, &locator), "{locator}");
    }
}

fn boxes(rects: &[(&str, f32, f32, f32, f32)]) -> SemanticTree {
    let mut builder = TreeBuilder::window("Layout");
    for (name, x, y, w, h) in rects {
        builder = builder.child(role::Button, name, |b| b.bounds(*x, *y, *w, *h));
    }
    builder.build()
}

#[test]
fn layout_relations_use_the_tolerance_overlap_and_distance() {
    let tree = boxes(&[
        ("Anchor", 100.0, 100.0, 50.0, 20.0),
        ("Just right", 149.6, 100.0, 20.0, 20.0),
        ("Too far left", 149.4, 130.0, 20.0, 5.0),
        ("Far right", 300.0, 105.0, 20.0, 20.0),
        ("Right but lower", 200.0, 200.0, 20.0, 20.0),
        ("Below", 110.0, 140.0, 20.0, 20.0),
        ("Above", 110.0, 50.0, 20.0, 20.0),
        ("Left", 40.0, 110.0, 20.0, 20.0),
    ]);
    let anchor = get_by_role(role::Button).name("Anchor");
    let right = |l: Locator<role::Button>| found(&tree, &l);
    assert_eq!(
        right(get_by_role(role::Button).right_of(&anchor)),
        ["Just right", "Far right"]
    );
    assert_eq!(
        right(get_by_role(role::Button).below(&anchor)),
        ["Too far left", "Below"]
    );
    assert_eq!(right(get_by_role(role::Button).above(&anchor)), ["Above"]);
    assert_eq!(right(get_by_role(role::Button).left_of(&anchor)), ["Left"]);
    let near = right(get_by_role(role::Button).near(&anchor));
    assert_eq!(near.first().map(String::as_str), Some("Just right"));
    assert!(!near.contains(&"Far right".to_owned()));
    assert!(
        right(get_by_role(role::Button).near_within(&anchor, Logical(200.0)))
            .contains(&"Far right".to_owned())
    );
}

#[test]
fn strict_resolution() {
    let tree = todo();
    assert!(resolve(&tree, &get_by_test_id("new-item")).is_ok());
    assert!(matches!(
        resolve(&tree, &get_by_test_id("nope")),
        Err(Error::NotFound { .. })
    ));
    let Err(Error::Ambiguous {
        matches,
        whole_name,
        ..
    }) = resolve(&tree, &get_by_role(role::Button).name("Delete"))
    else {
        panic!("not ambiguous");
    };
    assert_eq!(matches.len(), 2);
    assert!(whole_name.is_none(), "an exact name did not cause it");
    let Err(Error::Ambiguous { whole_name, .. }) = resolve(
        &tree,
        &get_by_role(role::Button).name(TextMatch::contains("Delete")),
    ) else {
        panic!("not ambiguous");
    };
    assert_eq!(
        whole_name.map(|l| l.to_string()).as_deref(),
        Some(r#"role=button[name="Delete"]"#)
    );
    let Err(Error::Ambiguous { whole_name, .. }) = resolve(
        &tree,
        &get_by_role(role::CheckBox).name(TextMatch::contains("a")),
    ) else {
        panic!("not ambiguous");
    };
    assert!(whole_name.is_none(), "the whole name matches nothing");
    assert!(matches!(
        resolve(&tree, &get_by_text(TextMatch::regex("("))),
        Err(Error::BadPattern { .. })
    ));
}

#[test]
fn an_ambiguous_error_lists_every_match() {
    let mut builder = TreeBuilder::window("Many");
    for _ in 0..20 {
        builder = builder.child(role::Button, "Same", |b| b);
    }
    let tree = builder.build();
    let Err(error) = resolve(&tree, &get_by_role(role::Button).name("Same")) else {
        panic!("resolved");
    };
    let text = error.to_string();
    let listed = text.lines().filter(|l| l.starts_with("  - window")).count();
    assert_eq!(listed, 20, "{text}");
}

#[test]
fn into_role_maps_to_content_named_ancestors() {
    let tree = todo();
    let checkbox = resolve(
        &tree,
        &get_by_text("Buy milk").into_role::<role::CheckBox>(),
    );
    assert_eq!(
        checkbox
            .ok()
            .and_then(|id| tree.get(id))
            .and_then(|n| n.name.clone())
            .as_deref(),
        Some("Buy milk")
    );
    let direct = resolve(
        &tree,
        &get_by_test_id("new-item").into_role::<role::TextBox>(),
    );
    assert!(direct.is_ok());
    let wrong = resolve(
        &tree,
        &get_by_test_id("new-item").into_role::<role::CheckBox>(),
    );
    assert!(matches!(
        wrong,
        Err(Error::RoleMismatch {
            expected: Role::CheckBox,
            found: Role::TextBox,
            ..
        })
    ));
    let all = resolve_all(
        &tree,
        &get_by_test_id("new-item").into_role::<role::CheckBox>(),
    );
    assert_eq!(all.steps[1].dropped_for_role, 1);
    // One text maps to a checkbox and one does not; the pick after it is what finds nothing.
    let picked = resolve(
        &tree,
        &get_by_text(TextMatch::regex("^(Buy milk|3)$"))
            .into_role::<role::CheckBox>()
            .nth(4),
    );
    assert!(matches!(picked, Err(Error::NotFound { .. })), "{picked:?}");

    let mismatch = TreeBuilder::window("W")
        .child(role::CheckBox, "Other words", |c| {
            c.child(role::Group, "", |g| g.text("Inside"))
        })
        .child(role::CheckBox, "Plain", |c| {
            c.child(role::Region, "Region", |r| r.text("Plain"))
        })
        .build();
    assert!(
        resolve_all(
            &mismatch,
            &get_by_text("Inside").into_role::<role::CheckBox>()
        )
        .matches
        .is_empty(),
        "an ancestor whose name lacks the text is not taken"
    );
    assert!(
        resolve_all(
            &mismatch,
            &get_by_text("Plain").into_role::<role::CheckBox>()
        )
        .matches
        .is_empty(),
        "a named region in between stops the walk"
    );
}

#[test]
fn query_count_and_all() {
    let tree = todo();
    let boxes = get_by_role(role::CheckBox);
    assert_eq!(boxes.count(&tree), 3);
    let each: Vec<String> = boxes.all(&tree).map(|l| l.to_string()).collect();
    assert_eq!(
        each,
        [
            "role=checkbox >> nth=0",
            "role=checkbox >> nth=1",
            "role=checkbox >> nth=2"
        ]
    );
    let paths = query(&tree, &boxes);
    assert!(paths[0].to_string().ends_with("checkbox \"Buy milk\""));
}

#[test]
fn diagnose_finds_the_step_and_near_misses() {
    let zoo = || {
        TreeBuilder::window("Widget zoo")
            .text("Submit")
            .child(role::Button, "Submit form", |b| b)
    };
    let tree = zoo().build();
    let modal = zoo()
        .child(role::Dialog, "Confirm", |d| {
            d.modal(true).child(role::Button, "OK", |b| b)
        })
        .build();
    let locator = get_by_role(role::Button).name("Submit");
    let diagnosis = diagnose(&tree, &locator);
    assert_eq!(diagnosis.emptied_at, 0);
    let kinds: Vec<NearMissKind> = diagnosis.near.iter().map(|n| n.kind).collect();
    assert!(kinds.contains(&NearMissKind::TextOnly), "{kinds:?}");
    assert!(kinds.contains(&NearMissKind::SimilarName), "{kinds:?}");
    let text = diagnosis.to_string();
    assert!(text.contains("button.rs:264"), "{text}");
    assert!(text.contains("similarity"), "{text}");

    let inert = diagnose(&modal, &get_by_role(role::Button).name("Submit form"));
    assert!(inert.near.iter().any(|n| n.kind == NearMissKind::Inert));
    assert!(
        inert
            .to_string()
            .contains("inert: behind dialog \"Confirm\""),
        "{inert}"
    );

    let todo = todo();
    let state = diagnose(
        &todo,
        &get_by_role(role::Button).name("Delete").disabled(false),
    );
    assert!(
        state
            .near
            .iter()
            .any(|n| n.kind == NearMissKind::StateUnknown)
    );
    let differs = diagnose(
        &todo,
        &get_by_role(role::CheckBox).name("Buy milk").checked(true),
    );
    assert!(
        differs
            .near
            .iter()
            .any(|n| n.kind == NearMissKind::StateDiffers)
    );
    let nth = diagnose(&todo, &get_by_role(role::CheckBox).nth(5));
    assert_eq!(nth.emptied_at, 1);
    assert!(
        nth.to_string().contains("3 nodes matched before it"),
        "{nth}"
    );
    let case = diagnose(&todo, &get_by_role(role::CheckBox).name("buy milk"));
    assert!(case.to_string().contains("ignore_case"), "{case}");
    assert!(case.nearest().is_some());
    let role = diagnose(
        &todo,
        &get_by_test_id("new-item").into_role::<role::CheckBox>(),
    );
    assert!(
        role.near
            .iter()
            .any(|n| n.kind == NearMissKind::RoleMismatch)
    );
    let scope = diagnose(&todo, &get_by_role(role::Toolbar).get_by_role(role::Button));
    assert_eq!(scope.emptied_at, 0);
}

#[test]
fn diagnose_caps_each_kind_at_five_in_its_text() {
    let mut builder = TreeBuilder::window("W");
    for i in 0..8 {
        builder = builder.child(role::Button, &format!("Save {i}"), |b| b);
    }
    let tree = builder.build();
    let diagnosis = diagnose(&tree, &get_by_role(role::Button).name("Save"));
    assert_eq!(diagnosis.near.len(), 8);
    assert_eq!(diagnosis.to_string().matches("similarity").count(), 5);
}

#[test]
fn suggestions_rank_and_resolve_back() {
    let tree = todo();
    let path_of = |l: &Locator<AnyRole>| query(&tree, l)[0].clone();
    let new_item = path_of(&get_by_test_id("new-item"));
    let rules: Vec<SuggestRule> = suggest(&tree, &new_item).iter().map(|s| s.rule).collect();
    assert_eq!(rules[0], SuggestRule::TestId);
    assert!(rules.contains(&SuggestRule::RoleName));
    assert!(rules.contains(&SuggestRule::Placeholder));

    let second_delete = query(&tree, &get_by_role(role::Button).name("Delete"))[1].clone();
    let best = &suggest(&tree, &second_delete)[0];
    assert_eq!(
        best.rule,
        SuggestRule::Structural,
        "the name is shared and the list scope does not help"
    );
    assert_eq!(
        best.locator.to_string(),
        r#"role=button[name="Delete"] >> nth=1"#
    );

    let first_delete = query(&tree, &get_by_role(role::Button).name("Delete"))[0].clone();
    let first = &suggest(&tree, &first_delete)[0];
    assert_eq!(first.rule, SuggestRule::Tooltip);

    let dialog = dialog_tree();
    let in_dialog = query(
        &dialog,
        &get_by_role(role::Dialog).get_by_role(role::Button),
    )[0]
    .clone();
    let scoped = suggest(&dialog, &in_dialog);
    assert!(scoped.iter().any(|s| s.rule == SuggestRule::Scoped
        && s.locator.to_string()
            == r#"role=dialog[name="Delete Buy milk?"] >> role=button[name="Delete"]"#));

    for node in tree.iter().filter(|n| !n.ignored) {
        let list = suggest(&tree, &node.path);
        let Some(first) = list.first() else { continue };
        assert_eq!(
            resolve(&tree, &first.locator).ok(),
            Some(node.id),
            "{}",
            node.path
        );
    }
}

#[test]
fn generated_names_are_skipped_and_structural_warns() {
    let tree = TreeBuilder::window("W")
        .child(role::ListItem, "12345", |i| i)
        .child(role::ListItem, "12345", |i| i)
        .build();
    let path = query(&tree, &get_by_role(role::ListItem))[1].clone();
    let list = suggest(&tree, &path);
    assert!(list.iter().all(|s| s.rule != SuggestRule::RoleName));
    let last = list.last();
    assert_eq!(last.map(|s| s.rule), Some(SuggestRule::Structural));
    assert!(last.is_some_and(|s| s.warning.is_some()));
}

#[test]
fn yaml_fixtures_work_as_trees() -> Result<(), Box<dyn std::error::Error>> {
    let tree = yaml::read(
        r#"
- list "Items":
  - listitem "Water the beans"
  - listitem "Sow the leeks" [selected]
"#,
    )?;
    assert_eq!(
        found(&tree, &get_by_role(role::ListItem).selected(true)),
        ["Sow the leeks"]
    );
    assert_eq!(
        found(&tree, &get_by_text("Water the beans")),
        ["Water the beans"]
    );
    Ok(())
}

fn two_windows() -> SemanticTree {
    TreeBuilder::window("Main")
        .child(role::Button, "Save", |b| b)
        .and_window("Settings")
        .child(role::Button, "Save", |b| b)
        .child(role::CheckBox, "Dark mode", |c| c.checked(false))
        .build()
}

#[test]
fn page_resolves_to_the_window_roots() {
    let tree = two_windows();
    let roots = resolve_all(&tree, &page());
    assert_eq!(roots.matches, tree.roots());
    assert_eq!(found(&tree, &page()), ["Main", "Settings"]);
    assert!(matches!(
        resolve(&tree, &page()),
        Err(Error::Ambiguous { .. })
    ));
    let settings = page().name("Settings");
    assert_eq!(resolve(&tree, &settings).ok(), tree.roots().get(1).copied());
    assert_eq!(settings.to_string(), r#"page[name="Settings"]"#);
    assert!(found(&tree, &get_by_role(role::Window)).is_empty());
}

#[test]
fn page_scopes_below_its_root() {
    let tree = two_windows();
    let save = page().name("Settings").get_by_role(role::Button);
    assert_eq!(found(&tree, &save), ["Save"]);
    let Ok(id) = resolve(&tree, &save) else {
        panic!("not resolved");
    };
    assert_eq!(tree.ancestors(id).last().as_ref(), tree.roots().get(1));
    assert_eq!(found(&tree, &page().get_by_role(role::Button)).len(), 2);
    let back_up = get_by_role(role::CheckBox).locator(page());
    assert_eq!(found(&tree, &back_up), ["Settings"]);
    assert_eq!(
        back_up.to_rust_string("ui"),
        "ui.get_by_role(role::CheckBox).locator(page())"
    );
    let missing = diagnose(&tree, &page().name("Help"));
    assert_eq!(missing.emptied_at, 0);
    assert!(
        missing
            .near
            .iter()
            .all(|n| n.kind != NearMissKind::OutOfScope),
        "{missing}"
    );
}

#[test]
fn typed_test_ids_print_their_rust_path() {
    #[derive(Clone, Copy, Debug)]
    struct TodoList;
    impl TestId for TodoList {
        fn test_id(&self) -> std::borrow::Cow<'static, str> {
            "todo-list".into()
        }
        fn rust_path(&self) -> &'static str {
            "Ids::TodoList"
        }
    }
    let typed = get_by_test_id(TodoList).get_by_role(role::ListItem);
    let plain = get_by_test_id("todo-list").get_by_role(role::ListItem);
    assert_eq!(typed, plain);
    let tree = todo();
    assert_eq!(resolve_all(&tree, &typed), resolve_all(&tree, &plain));
    assert_eq!(typed.to_string(), r#"test-id="todo-list" >> role=listitem"#);
    assert_eq!(
        typed.to_rust_string("ui"),
        "ui.get_by_test_id(Ids::TodoList).get_by_role(role::ListItem)"
    );
}
