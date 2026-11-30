//! Why a locator matched nothing: the step that emptied the set, and the nearest misses.

use std::fmt::{self, Write as _};

use icedwright_semantics::{Node, NodeId, NodePath, SemanticTree};
use icedwright_types::role::RoleKind;
use icedwright_types::{Role, StateName};

use crate::engine::{Context, StepTrace, TreeIndex};
use crate::locator::{Engine, Locator, ScopeStep, Step, get_by_role_dyn};
use crate::text::{TextMatch, normalise};

const SIMILARITY: f64 = 0.6;
const SHOWN: usize = 5;

/// What kind of near miss a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NearMissKind {
    /// The right role and a similar name.
    SimilarName,
    /// The right name and another role.
    OtherRole,
    /// A text node holding the name, where a role was asked for.
    TextOnly,
    /// It matches but is hidden.
    Hidden,
    /// It matches but is behind a modal.
    Inert,
    /// It matches but lies outside the scope.
    OutOfScope,
    /// It would match, but no source reports a state the locator asks for.
    StateUnknown,
    /// It would match, but a state differs.
    StateDiffers,
    /// An `as-role` step could not map it.
    RoleMismatch,
}

impl NearMissKind {
    fn excluded(self) -> bool {
        matches!(
            self,
            NearMissKind::Hidden | NearMissKind::Inert | NearMissKind::OutOfScope
        )
    }
}

/// A node that nearly matched.
#[derive(Debug, Clone, PartialEq)]
pub struct NearMiss {
    /// Its path.
    pub path: NodePath,
    /// A locator that matches it.
    pub locator: Locator,
    /// Why it did not match.
    pub kind: NearMissKind,
    /// Name similarity from 0 to 1, where one applies.
    pub similarity: f32,
    detail: String,
}

/// The step that emptied the set, every step's counts and the near misses there.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnosis {
    /// The index of the step that left nothing.
    pub emptied_at: usize,
    /// Every step's counts.
    pub steps: Vec<StepTrace>,
    /// The near misses, most similar first within each kind.
    pub near: Vec<NearMiss>,
}

impl Diagnosis {
    /// The single nearest miss.
    #[must_use]
    pub fn nearest(&self) -> Option<&NearMiss> {
        self.near
            .iter()
            .filter(|n| !n.kind.excluded())
            .max_by(|a, b| a.similarity.total_cmp(&b.similarity))
            .or_else(|| self.near.first())
    }
}

impl fmt::Display for Diagnosis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(step) = self.steps.get(self.emptied_at) {
            write!(
                f,
                "Step {} of {} ({}) found no nodes",
                self.emptied_at + 1,
                self.steps.len(),
                step.step
            )?;
            if step.before > 0 && !step.step.starts_with("role=") && step.dropped_for_role == 0 {
                write!(f, "; {} matched before it", plural(step.before))?;
            }
            f.write_str(".")?;
        }
        let close: Vec<&NearMiss> = self.near.iter().filter(|n| !n.kind.excluded()).collect();
        let excluded: Vec<&NearMiss> = self.near.iter().filter(|n| n.kind.excluded()).collect();
        for (title, list) in [("Closest:", close), ("Excluded:", excluded)] {
            if list.is_empty() {
                continue;
            }
            write!(f, "\n{title}")?;
            let mut shown: Vec<(NearMissKind, usize)> = Vec::new();
            for miss in list {
                let count = match shown.iter_mut().find(|(k, _)| *k == miss.kind) {
                    Some((_, count)) => count,
                    None => {
                        shown.push((miss.kind, 0));
                        let Some((_, count)) = shown.last_mut() else {
                            continue;
                        };
                        count
                    }
                };
                *count += 1;
                if *count > SHOWN {
                    continue;
                }
                write!(f, "\n  - {}{}", miss.path, miss.detail)?;
            }
        }
        Ok(())
    }
}

fn plural(n: usize) -> String {
    if n == 1 {
        "1 node".to_owned()
    } else {
        format!("{n} nodes")
    }
}

/// Normalised Damerau-Levenshtein similarity, case-folded. A name that contains the other
/// scores at least by the share of characters they have in common, so "Submit" stays close
/// to "Submit form".
fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (normalise(a).to_lowercase(), normalise(b).to_lowercase());
    let edit = strsim::normalized_damerau_levenshtein(&a, &b);
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if short.is_empty() || !long.contains(short.as_str()) {
        return edit;
    }
    let (s, l) = (short.chars().count() as f64, long.chars().count() as f64);
    edit.max(2.0 * s / (s + l))
}

fn locator_for(tree: &SemanticTree, node: &Node) -> Locator {
    crate::suggest::suggest(tree, &node.path)
        .into_iter()
        .next()
        .map(|s| s.locator)
        .unwrap_or_else(|| {
            let base = get_by_role_dyn(node.role);
            match &node.name {
                Some(name) => crate::locator::Scope::name(base, name.as_str()),
                None => base,
            }
        })
}

fn modal_name(tree: &SemanticTree, node: &Node) -> String {
    tree.iter()
        .filter(|n| n.window == node.window && n.states.modal && !n.states.inert)
        .max_by_key(|n| (n.layer, n.order))
        .map_or_else(
            || "a modal".to_owned(),
            |m| match &m.name {
                Some(name) => format!("{} {name:?}", m.role),
                None => m.role.to_string(),
            },
        )
}

fn hint_for(matcher: &TextMatch, actual: &str) -> String {
    if TextMatch::exact(matcher.source())
        .ignore_case()
        .matches(actual)
    {
        return format!(
            "\n    differs only in case: {}",
            TextMatch::exact(matcher.source()).ignore_case().to_rust()
        );
    }
    if TextMatch::contains(matcher.source()).matches(actual) {
        return format!(
            "\n    contains the name: {}",
            TextMatch::contains(matcher.source()).to_rust()
        );
    }
    String::new()
}

/// Works out why `locator` matched nothing in `tree`.
pub fn diagnose<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Diagnosis {
    let index = TreeIndex::new(tree);
    let context = Context {
        tree,
        index: &index,
    };
    let mut steps = Vec::new();
    context.run(&locator.steps, tree.roots().to_vec(), Some(&mut steps));
    let emptied_at = steps.iter().position(|s| s.after == 0).unwrap_or(0);
    let before = context
        .run(
            locator.steps.get(..emptied_at).unwrap_or_default(),
            tree.roots().to_vec(),
            None,
        )
        .matches;
    let mut near = Vec::new();
    match locator.steps.get(emptied_at) {
        Some(Step::Scope(scope)) => scope_misses(&context, scope, &before, &mut near),
        Some(Step::AsRole(narrow)) => {
            let role = narrow.role().unwrap_or(Role::Unknown);
            for id in before {
                let Some(node) = tree.get(id) else { continue };
                near.push(NearMiss {
                    path: node.path.clone(),
                    locator: locator_for(tree, node),
                    kind: NearMissKind::RoleMismatch,
                    similarity: 0.0,
                    detail: format!(
                        "\n    is {}, and no {role} it is written on was found",
                        node.role
                    ),
                });
            }
        }
        _ => {}
    }
    Diagnosis {
        emptied_at,
        steps,
        near,
    }
}

fn wanted_text(scope: &ScopeStep) -> Option<&TextMatch> {
    match &scope.engine {
        Engine::Role(_) => scope.name.as_ref(),
        Engine::Text(m) | Engine::Label(m) | Engine::Placeholder(m) | Engine::Tooltip(m) => Some(m),
        _ => None,
    }
}

fn scope_misses(
    context: &Context<'_>,
    scope: &ScopeStep,
    before: &[NodeId],
    near: &mut Vec<NearMiss>,
) {
    let tree = context.tree;
    let mut in_scope = vec![false; tree.len()];
    for start in before {
        if !matches!(scope.engine, Engine::Page) {
            // Walking marks every node it reaches.
            tree.descendants_unseen(*start, &mut in_scope)
                .for_each(drop);
            continue;
        }
        if let Some(flag) = in_scope.get_mut(context.root_of(*start).index()) {
            *flag = true;
        }
    }
    let mut push = |node: &Node, kind: NearMissKind, similarity: f64, detail: String| {
        near.push(NearMiss {
            path: node.path.clone(),
            locator: locator_for(tree, node),
            kind,
            similarity: similarity as f32,
            detail,
        });
    };
    let mut similar = Vec::new();
    for node in tree.iter() {
        let scoped = in_scope.get(node.id.index()).copied().unwrap_or(false);
        let engine = context.engine_matches(node, &scope.engine);
        let constrained = context.constraints_hold(node, scope);
        if engine && constrained {
            if !scoped {
                push(
                    node,
                    NearMissKind::OutOfScope,
                    1.0,
                    "   outside the scope".to_owned(),
                );
            } else if node.states.inert {
                let behind = modal_name(tree, node);
                push(
                    node,
                    NearMissKind::Inert,
                    1.0,
                    format!("   inert: behind {behind}"),
                );
            } else if node.states.hidden {
                push(node, NearMissKind::Hidden, 1.0, "   hidden".to_owned());
            }
            continue;
        }
        if !scoped || node.ignored || node.states.hidden || node.states.inert {
            continue;
        }
        let name_holds = scope
            .name
            .as_ref()
            .is_none_or(|m| context.name_matches(node, m));
        if engine && name_holds {
            for (state, value) in &scope.states {
                match node.states.get(*state) {
                    Some(actual) if actual == *value => {}
                    Some(actual) => push(
                        node,
                        NearMissKind::StateDiffers,
                        1.0,
                        format!("\n    state {state} is {actual}, not {value}"),
                    ),
                    None => push(
                        node,
                        NearMissKind::StateUnknown,
                        1.0,
                        state_unknown(node.role, *state),
                    ),
                }
            }
            continue;
        }
        let Engine::Role(role) = scope.engine else {
            if let (Some(wanted), Some(actual)) =
                (wanted_text(scope), field_text(context, node, &scope.engine))
            {
                let score = similarity(wanted.source(), &actual);
                if score > SIMILARITY && !actual.is_empty() {
                    similar.push((score, node.id, hint_for(wanted, &actual)));
                }
            }
            continue;
        };
        let Some(wanted) = &scope.name else { continue };
        let text_hit = context.text_matches(node.id, wanted);
        if node.role == role {
            let Some(actual) = &node.name else { continue };
            let score = similarity(wanted.source(), actual);
            if score > SIMILARITY {
                similar.push((score, node.id, hint_for(wanted, actual)));
            }
        } else if node.role == Role::Text && text_hit {
            push(node, NearMissKind::TextOnly, 1.0, text_only(role));
        } else if context.name_matches(node, wanted) {
            push(
                node,
                NearMissKind::OtherRole,
                1.0,
                format!("\n    has the name but its role is {}", node.role),
            );
        }
    }
    similar.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (score, id, hint) in similar {
        if let Some(node) = tree.get(id) {
            push(
                node,
                NearMissKind::SimilarName,
                score,
                format!("   similarity {score:.2}{hint}"),
            );
        }
    }
}

fn field_text(context: &Context<'_>, node: &Node, engine: &Engine) -> Option<String> {
    match engine {
        Engine::Text(_) => Some(context.tree.text_content(node.id).to_owned()),
        Engine::Label(_) => node.name.clone(),
        Engine::Placeholder(_) => node.placeholder.clone(),
        Engine::Tooltip(_) => node.tooltip.clone(),
        _ => None,
    }
}

fn text_only(role: Role) -> String {
    let mut out = String::from("\n    has the text but its node is text.");
    if role == Role::Button {
        out.push_str(
            " Built-in iced buttons report as containers\n    (iced_widget 0.14.2 button.rs:264);",
        );
    }
    let _ = write!(
        out,
        " annotate with semantic(...).role(role::{})\n    or use iced-cube with its icedwright feature.",
        role.type_name()
    );
    out
}

fn state_unknown(role: Role, state: StateName) -> String {
    format!(
        "\n    no source reports {state} for this {role}; annotate it with semantic(...).{state}(..)"
    )
}
