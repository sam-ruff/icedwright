//! The action space: which nodes, chords and tasks each kind can act on in one tree, and how
//! a [`Choice`] becomes an [`Action`]. Pure, so it is tested against hand-built trees.

use icedwright::{Checked, Chord, Locator, Role, Scope, SemanticTree};
use icedwright_locator::{TextMatch, get_by_role_dyn, query};
use icedwright_semantics::{Node, NodePath, Value};

use crate::action::{Action, Advance, Target};
use crate::capability::{CHECKABLE, EDITABLE, EXPANDABLE, ONE_OF_GROUP, RANGED, SELECTABLE};
use crate::choice::{ActionKind, Choice};

/// The deltas a scroll picks from.
const SCROLL_DELTAS: [f32; 4] = [-120.0, -40.0, 40.0, 120.0];

/// The steps an advance picks from.
const ADVANCES: [Advance; 3] = [Advance::Frame, Advance::Millis(500), Advance::Millis(5000)];

/// Roles whose nodes are the options a selectable node owns.
const OPTION_ROLES: &[Role] = &[
    Role::ListOption,
    Role::Tab,
    Role::RadioButton,
    Role::MenuItem,
];

/// A held task exploration may release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeldTask {
    /// How the action names it: the task name, or `unnamed task <id>`.
    pub(crate) label: String,
}

/// What exploration may act on, beyond the tree itself.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActionSpace {
    pub(crate) within: Option<Locator>,
    pub(crate) avoid: Vec<Locator>,
    pub(crate) keys: Vec<Chord>,
}

/// The candidates of one kind, in tree order, already turned into actions with `arg`.
pub(crate) fn candidates(
    tree: &SemanticTree,
    kind: ActionKind,
    arg: u64,
    texts: &[String],
    space: &ActionSpace,
    held: &[HeldTask],
) -> Vec<Action> {
    match kind {
        ActionKind::Press => {
            return space
                .keys
                .iter()
                .map(|chord| Action::Press { chord: *chord })
                .collect();
        }
        ActionKind::Advance => {
            return vec![Action::Advance {
                by: pick(&ADVANCES, arg).unwrap_or(Advance::Frame),
            }];
        }
        ActionKind::Release => {
            return held
                .iter()
                .map(|task| Action::Release {
                    task: task.label.clone(),
                })
                .collect();
        }
        _ => {}
    }
    let allowed = Allowed::new(tree, space);
    tree.iter()
        .filter(|node| allowed.admits(node))
        .filter_map(|node| node_action(tree, node, kind, arg, texts))
        .collect()
}

/// The action for `choice`: its own kind if that has candidates, else the kind at
/// `kind % len` among those that do, so every choice does something whenever anything can be
/// done. `None` when nothing but time can move.
pub(crate) fn resolve(
    tree: &SemanticTree,
    choice: Choice,
    texts: &[String],
    space: &ActionSpace,
    held: &[HeldTask],
) -> Option<Action> {
    let of = |kind| candidates(tree, kind, choice.arg, texts, space, held);
    let mut chosen = of(choice.kind);
    if chosen.is_empty() {
        let available: Vec<Vec<Action>> = ActionKind::ALL
            .iter()
            .map(|kind| of(*kind))
            .filter(|actions| !actions.is_empty())
            .collect();
        let only_time = available.iter().all(|actions| {
            actions
                .iter()
                .all(|action| matches!(action, Action::Advance { .. }))
        });
        if only_time {
            return None;
        }
        let index = kind_index(choice.kind) % available.len();
        chosen = available.into_iter().nth(index)?;
    }
    let index = usize::try_from(choice.target).unwrap_or(usize::MAX) % chosen.len();
    chosen.into_iter().nth(index)
}

fn kind_index(kind: ActionKind) -> usize {
    ActionKind::ALL
        .iter()
        .position(|k| *k == kind)
        .unwrap_or_default()
}

fn pick<T: Copy>(items: &[T], arg: u64) -> Option<T> {
    let len = u64::try_from(items.len()).ok().filter(|len| *len > 0)?;
    let index = usize::try_from(arg % len).ok()?;
    items.get(index).copied()
}

/// The scope and avoid lists, resolved once per tree.
struct Allowed {
    within: Option<Vec<NodePath>>,
    avoid: Vec<NodePath>,
}

impl Allowed {
    fn new(tree: &SemanticTree, space: &ActionSpace) -> Self {
        Self {
            within: space.within.as_ref().map(|scope| query(tree, scope)),
            avoid: space
                .avoid
                .iter()
                .flat_map(|locator| query(tree, locator))
                .collect(),
        }
    }

    fn admits(&self, node: &Node) -> bool {
        let states = &node.states;
        if node.ignored || states.hidden || states.inert || states.disabled == Some(true) {
            return false;
        }
        let visible = node
            .visible_bounds
            .is_some_and(|bounds| bounds.width > 0.0 && bounds.height > 0.0);
        if !visible {
            return false;
        }
        if self.avoid.iter().any(|path| node.path.starts_with(path)) {
            return false;
        }
        match &self.within {
            Some(scopes) => scopes.iter().any(|path| node.path.starts_with(path)),
            None => true,
        }
    }
}

/// The locator that finds exactly this node: its role and exact name, then its position among
/// that locator's matches when there is more than one.
pub(crate) fn locator_for(tree: &SemanticTree, node: &Node) -> Option<Locator> {
    let mut locator = get_by_role_dyn(node.role);
    if let Some(name) = node.name.as_deref().filter(|name| !name.is_empty()) {
        locator = locator.name(TextMatch::exact(name));
    }
    let matches = query(tree, &locator);
    let index = matches.iter().position(|path| *path == node.path)?;
    if matches.len() == 1 {
        return Some(locator);
    }
    Some(locator.nth(index))
}

fn node_action(
    tree: &SemanticTree,
    node: &Node,
    kind: ActionKind,
    arg: u64,
    texts: &[String],
) -> Option<Action> {
    let role = node.role;
    let target = || locator_for(tree, node).map(|locator| Target::new(&locator, role));
    match kind {
        ActionKind::Click if role.is_interactive() => Some(Action::Click { target: target()? }),
        ActionKind::Toggle if CHECKABLE.contains(&role) => {
            let checked = node.states.checked?;
            match checked {
                Checked::True if ONE_OF_GROUP.contains(&role) => None,
                Checked::True => Some(Action::Uncheck { target: target()? }),
                _ => Some(Action::Check { target: target()? }),
            }
        }
        ActionKind::Fill if EDITABLE.contains(&role) && node.states.readonly != Some(true) => {
            let text = pick_text(texts, arg);
            Some(Action::Fill {
                target: target()?,
                text,
            })
        }
        ActionKind::Choose if SELECTABLE.contains(&role) => {
            let options = tree
                .descendants(node.id)
                .filter_map(|id| tree.get(id))
                .filter(|option| OPTION_ROLES.contains(&option.role))
                .count()
                .max(1);
            let option = usize::try_from(arg % u64::try_from(options).ok()?).ok()?;
            Some(Action::Choose {
                target: target()?,
                option,
            })
        }
        ActionKind::SetValue if RANGED.contains(&role) => {
            let value = value_in_range(node.value.as_ref()?, arg)?;
            Some(Action::SetValue {
                target: target()?,
                value,
            })
        }
        ActionKind::Expand if EXPANDABLE.contains(&role) => match node.states.expanded? {
            true => Some(Action::Collapse { target: target()? }),
            false => Some(Action::Expand { target: target()? }),
        },
        ActionKind::Scroll if node.scroll.is_some() => Some(Action::Scroll {
            target: target()?,
            delta: pick(&SCROLL_DELTAS, arg)?,
        }),
        _ => None,
    }
}

fn pick_text(texts: &[String], arg: u64) -> String {
    let Some(len) = u64::try_from(texts.len()).ok().filter(|len| *len > 0) else {
        return String::new();
    };
    usize::try_from(arg % len)
        .ok()
        .and_then(|index| texts.get(index))
        .cloned()
        .unwrap_or_default()
}

/// A value inside the node's range: on its step when it has one, else one of eleven evenly
/// spaced values.
fn value_in_range(value: &Value, arg: u64) -> Option<f64> {
    let Value::Number {
        min: Some(min),
        max: Some(max),
        step,
        ..
    } = *value
    else {
        return None;
    };
    if !(min.is_finite() && max.is_finite()) || max < min {
        return None;
    }
    let (step, positions) = match step.filter(|step| *step > 0.0) {
        Some(step) => (step, ((max - min) / step).floor()),
        None => ((max - min) / 10.0, 10.0),
    };
    // Finite and at least zero here, and capped so the cast is exact.
    let positions = positions.min(1e9) as u64;
    let index = (arg % (positions + 1)) as f64;
    Some((min + index * step).min(max))
}

#[cfg(test)]
mod tests {
    use icedwright::Seed;
    use icedwright_semantics::TreeBuilder;
    use icedwright_types::role;
    use proptest::prelude::*;

    use super::*;
    use crate::seeded::seeded;

    fn tree() -> SemanticTree {
        TreeBuilder::window("Form")
            .child(role::Button, "Save", |b| b)
            .child(role::Button, "Off", |b| b.disabled(true))
            .child(role::CheckBox, "Done", |b| b.checked(false))
            .child(role::CheckBox, "Unknown", |b| b)
            .child(role::RadioButton, "Small", |b| b.checked(true))
            .child(role::RadioButton, "Large", |b| b.checked(false))
            .child(role::TextBox, "Title", |b| b.value("x"))
            .child(role::Slider, "Volume", |b| b.range(0.0, 0.0..=1.0))
            .child(role::ComboBox, "Fruit", |b| {
                b.expanded(false).value("Apple")
            })
            .child(role::TreeItem, "Notes", |b| b.expanded(true).checked(false))
            .child(role::Heading, "Title", |b| b.level(1))
            .build()
    }

    fn names(actions: &[Action]) -> Vec<String> {
        actions.iter().map(ToString::to_string).collect()
    }

    fn of(kind: ActionKind) -> Vec<String> {
        let texts = vec!["hi".to_owned()];
        names(&candidates(
            &tree(),
            kind,
            0,
            &texts,
            &ActionSpace::default(),
            &[],
        ))
    }

    #[test]
    fn clicks_go_to_enabled_interactive_nodes() {
        let clicks = of(ActionKind::Click);
        assert!(clicks.contains(&"click role=button[name=\"Save\"]".to_owned()));
        assert!(!clicks.iter().any(|c| c.contains("Off")), "{clicks:?}");
        assert!(!clicks.iter().any(|c| c.contains("heading")), "{clicks:?}");
        assert!(!clicks.iter().any(|c| c.contains("window")), "{clicks:?}");
    }

    #[test]
    fn toggles_go_to_checkable_nodes_with_a_known_state() {
        assert_eq!(
            of(ActionKind::Toggle),
            [
                "check role=checkbox[name=\"Done\"]",
                "check role=radio[name=\"Large\"]",
                "check role=treeitem[name=\"Notes\"]",
            ]
        );
    }

    #[test]
    fn fills_go_to_editable_nodes_only() {
        assert_eq!(
            of(ActionKind::Fill),
            [
                "fill role=textbox[name=\"Title\"] with \"hi\"",
                "fill role=combobox[name=\"Fruit\"] with \"hi\"",
            ]
        );
    }

    #[test]
    fn values_go_to_ranged_nodes_and_choices_to_selectable_ones() {
        assert_eq!(
            of(ActionKind::SetValue),
            ["set role=slider[name=\"Volume\"] to 0"]
        );
        assert_eq!(
            of(ActionKind::Choose),
            ["choose option 0 of role=combobox[name=\"Fruit\"]"]
        );
    }

    #[test]
    fn expanding_follows_the_current_state() {
        assert_eq!(
            of(ActionKind::Expand),
            [
                "expand role=combobox[name=\"Fruit\"]",
                "collapse role=treeitem[name=\"Notes\"]",
            ]
        );
    }

    #[test]
    fn kinds_with_nothing_to_act_on_are_empty() {
        assert!(of(ActionKind::Scroll).is_empty());
        assert!(of(ActionKind::Press).is_empty());
        assert!(of(ActionKind::Release).is_empty());
        assert_eq!(of(ActionKind::Advance), ["advance one frame"]);
    }

    #[test]
    fn scope_and_avoid_narrow_the_candidates() {
        let tree = TreeBuilder::window("Two")
            .child(role::Toolbar, "Top", |t| {
                t.child(role::Button, "Sign out", |b| b)
                    .child(role::Button, "Help", |b| b)
            })
            .child(role::Button, "Outside", |b| b)
            .build();
        let space = ActionSpace {
            within: Some(get_by_role_dyn(Role::Toolbar)),
            avoid: vec![get_by_role_dyn(Role::Button).name("Sign out")],
            keys: Vec::new(),
        };
        let clicks = names(&candidates(&tree, ActionKind::Click, 0, &[], &space, &[]));
        assert_eq!(clicks, ["click role=button[name=\"Help\"]"]);
    }

    #[test]
    fn nodes_sharing_a_name_get_their_position() {
        let tree = TreeBuilder::window("Twins")
            .child(role::Button, "Delete", |b| b)
            .child(role::Button, "Delete", |b| b)
            .build();
        let clicks = names(&candidates(
            &tree,
            ActionKind::Click,
            0,
            &[],
            &ActionSpace::default(),
            &[],
        ));
        assert_eq!(clicks.len(), 2);
        assert_ne!(clicks[0], clicks[1]);
        for click in &clicks {
            let selector = click.trim_start_matches("click ");
            let locator: Locator = selector.parse().unwrap();
            assert_eq!(locator.count(&tree), 1, "{selector}");
        }
    }

    #[test]
    fn an_empty_kind_falls_back_to_one_that_has_candidates() {
        let tree = TreeBuilder::window("Buttons")
            .child(role::Button, "A", |b| b)
            .build();
        let space = ActionSpace::default();
        let action = resolve(&tree, Choice::new(ActionKind::Fill, 0, 0), &[], &space, &[]);
        assert!(action.is_some());
        let empty = TreeBuilder::window("Empty").build();
        let action = resolve(
            &empty,
            Choice::new(ActionKind::Click, 0, 0),
            &[],
            &space,
            &[],
        );
        assert_eq!(action, None, "only time can move");
    }

    #[test]
    fn values_stay_inside_the_range_and_on_the_step() {
        let stepped = Value::Number {
            now: 0.0,
            min: Some(10.0),
            max: Some(20.0),
            step: Some(5.0),
        };
        let values: Vec<f64> = (0..6)
            .filter_map(|arg| value_in_range(&stepped, arg))
            .collect();
        assert_eq!(values, [10.0, 15.0, 20.0, 10.0, 15.0, 20.0]);
        let open = Value::Number {
            now: 0.0,
            min: None,
            max: Some(1.0),
            step: None,
        };
        assert_eq!(value_in_range(&open, 3), None);
    }

    fn kind() -> impl Strategy<Value = ActionKind> {
        proptest::sample::select(ActionKind::ALL)
    }

    proptest! {
        #![proptest_config(seeded("space::every_resolved_action_fits_its_role"))]
        #[test]
        fn every_resolved_action_fits_its_role(
            kind in kind(),
            target in any::<u32>(),
            arg in any::<u64>(),
        ) {
            let tree = tree();
            let texts = vec!["a".to_owned()];
            let space = ActionSpace::default();
            let action = resolve(&tree, Choice::new(kind, target, arg), &texts, &space, &[]);
            let Some(action) = action else {
                return Err(TestCaseError::fail("the form always has candidates"));
            };
            let role = action.target().map(|target| target.role);
            let allowed: &[Role] = match &action {
                Action::Check { .. } | Action::Uncheck { .. } => CHECKABLE,
                Action::Fill { .. } => EDITABLE,
                Action::Choose { .. } => SELECTABLE,
                Action::SetValue { .. } => RANGED,
                Action::Expand { .. } | Action::Collapse { .. } => EXPANDABLE,
                _ => Role::ALL,
            };
            prop_assert!(role.is_none_or(|role| allowed.contains(&role)), "{action}");
            if let Action::Click { target } = &action {
                prop_assert!(target.role.is_interactive(), "{action}");
            }
        }
    }

    #[test]
    fn the_fixed_seed_is_the_one_from_the_name() {
        let config = seeded("space::every_resolved_action_fits_its_role");
        assert_eq!(
            config.rng_seed,
            proptest::test_runner::RngSeed::Fixed(
                Seed::for_test("space::every_resolved_action_fits_its_role").get()
            )
        );
    }
}
