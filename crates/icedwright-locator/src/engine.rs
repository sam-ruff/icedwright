//! The query engine: a pure function from a tree and a locator to an ordered list of nodes.

use icedwright_semantics::{
    NameSource, Node, NodeId, NodePath, SemanticTree, WidgetId, named_from_content,
};
use icedwright_types::role::{Capabilities, RoleKind};
use icedwright_types::{Rect, Role};

use crate::error::{Error, MatchSummary};
use crate::locator::{Engine, Locator, ScopeStep, Step};
use crate::selector::AstRelation;
use crate::text::{TextMatch, normalise};

const NEAR: f32 = 50.0;

/// Normalised names and text contents, computed once per tree so retrying assertions over
/// the same snapshot do not redo them.
#[derive(Debug, Clone)]
pub struct TreeIndex {
    names: Vec<Option<String>>,
    texts: Vec<String>,
}

impl TreeIndex {
    /// The index of `tree`.
    #[must_use]
    pub fn new(tree: &SemanticTree) -> Self {
        Self {
            names: tree
                .iter()
                .map(|n| n.name.as_deref().map(normalise))
                .collect(),
            texts: tree
                .iter()
                .map(|n| normalise(tree.text_content(n.id)))
                .collect(),
        }
    }
}

/// One step's effect, for traces and diagnoses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepTrace {
    /// The step as a selector.
    pub step: String,
    /// Nodes before it.
    pub before: usize,
    /// Nodes after it.
    pub after: usize,
    /// Nodes an `as-role` step could not map.
    pub dropped_for_role: usize,
}

/// Every match in order, with the step trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    /// The matches, in node order unless a layout relation sorted them by distance.
    pub matches: Vec<NodeId>,
    /// One entry per step.
    pub steps: Vec<StepTrace>,
}

pub(crate) struct Context<'t> {
    pub(crate) tree: &'t SemanticTree,
    pub(crate) index: &'t TreeIndex,
}

pub(crate) fn text_matches(matcher: &TextMatch, raw: &str, normalised: &str) -> bool {
    if matcher.normalises() {
        return matcher.matches_normalised(normalised);
    }
    matcher.matches(raw)
}

impl Context<'_> {
    pub(crate) fn name_matches(&self, node: &Node, matcher: &TextMatch) -> bool {
        let (Some(raw), Some(Some(normalised))) =
            (&node.name, self.index.names.get(node.id.index()))
        else {
            return false;
        };
        text_matches(matcher, raw, normalised)
    }

    pub(crate) fn text_matches(&self, id: NodeId, matcher: &TextMatch) -> bool {
        let normalised = self.index.texts.get(id.index()).map_or("", String::as_str);
        text_matches(matcher, self.tree.text_content(id), normalised)
    }

    fn excluded(node: &Node, scope: &ScopeStep) -> bool {
        !scope.include_hidden && (node.states.hidden || node.states.inert)
    }

    /// Whether the engine matches, ignoring constraints and exclusion.
    pub(crate) fn engine_matches(&self, node: &Node, engine: &Engine) -> bool {
        if node.ignored && !matches!(engine, Engine::Text(_)) {
            return false;
        }
        let field = |value: &Option<String>, matcher: &TextMatch| {
            value.as_deref().is_some_and(|v| matcher.matches(v))
        };
        match engine {
            Engine::Page => node.parent.is_none(),
            Engine::Role(role) => node.role == *role,
            Engine::Text(matcher) => {
                self.text_matches(node.id, matcher)
                    && !node.children.iter().any(|child| {
                        self.tree
                            .get(*child)
                            .is_some_and(|c| !c.states.hidden && self.text_matches(c.id, matcher))
                    })
            }
            Engine::Label(matcher) => {
                is_form_control(node.role)
                    && matches!(
                        node.name_source,
                        NameSource::LabelledBy | NameSource::LabelFor | NameSource::Annotation
                    )
                    && self.name_matches(node, matcher)
            }
            Engine::Placeholder(matcher) => {
                if node.placeholder.is_some() {
                    return field(&node.placeholder, matcher);
                }
                node.sources.visible_text
                    && matches!(&node.value, Some(icedwright_semantics::Value::Text(t)) if matcher.matches(t))
            }
            Engine::Tooltip(matcher) => field(&node.tooltip, matcher),
            Engine::TestId { id, .. } => node.test_id.as_deref() == Some(id.as_str()),
            Engine::WidgetId(id) => {
                matches!(&node.widget_id, Some(WidgetId::Custom(custom)) if custom == id)
            }
            Engine::Type(kind) => node.kind.to_string() == *kind,
        }
    }

    /// Whether the constraints hold.
    pub(crate) fn constraints_hold(&self, node: &Node, scope: &ScopeStep) -> bool {
        scope
            .name
            .as_ref()
            .is_none_or(|m| self.name_matches(node, m))
            && scope
                .description
                .as_ref()
                .is_none_or(|m| node.description.as_deref().is_some_and(|d| m.matches(d)))
            && scope
                .states
                .iter()
                .all(|(state, value)| node.states.get(*state) == Some(*value))
            && scope
                .level
                .is_none_or(|level| node.set.level == Some(level))
    }

    /// The window root above `id`, or `id` itself when it is one.
    pub(crate) fn root_of(&self, id: NodeId) -> NodeId {
        self.tree.ancestors(id).last().unwrap_or(id)
    }

    /// The nodes a scope step looks at from `start`: its descendants, or for `page` its root.
    pub(crate) fn reach(
        &self,
        start: NodeId,
        engine: &Engine,
    ) -> Box<dyn Iterator<Item = NodeId> + '_> {
        match engine {
            Engine::Page => Box::new(std::iter::once(self.root_of(start))),
            _ => Box::new(self.tree.descendants(start)),
        }
    }

    fn scope(&self, set: &[NodeId], scope: &ScopeStep) -> Vec<NodeId> {
        let mut seen = vec![false; self.tree.len()];
        let mut out = Vec::new();
        for start in set {
            for id in self.reach(*start, &scope.engine) {
                let Some(flag) = seen.get_mut(id.index()) else {
                    continue;
                };
                if *flag {
                    continue;
                }
                *flag = true;
                let Some(node) = self.tree.get(id) else {
                    continue;
                };
                if !Self::excluded(node, scope)
                    && self.engine_matches(node, &scope.engine)
                    && self.constraints_hold(node, scope)
                {
                    out.push(id);
                }
            }
        }
        out.sort_by_key(|id| self.order(*id));
        out
    }

    fn order(&self, id: NodeId) -> u32 {
        self.tree.get(id).map_or(u32::MAX, |n| n.order)
    }

    /// The node `id` stands for under `as-role`, if any.
    pub(crate) fn narrow(&self, id: NodeId, role: Role) -> Option<NodeId> {
        let node = self.tree.get(id)?;
        if node.role == role {
            return Some(id);
        }
        let text = self
            .index
            .texts
            .get(id.index())
            .cloned()
            .unwrap_or_default();
        let text = if text.is_empty() {
            node.name.as_deref().map(normalise).unwrap_or_default()
        } else {
            text
        };
        for ancestor in self.tree.ancestors(id) {
            let candidate = self.tree.get(ancestor)?;
            if candidate.role == role {
                let name = self
                    .index
                    .names
                    .get(ancestor.index())
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                return (!text.is_empty() && name.contains(&text)).then_some(ancestor);
            }
            if !(candidate.ignored || named_from_content(candidate.role)) {
                return None;
            }
        }
        None
    }

    fn layout(
        &self,
        set: Vec<NodeId>,
        relation: AstRelation,
        anchor: &Locator,
        distance: Option<f32>,
    ) -> Vec<NodeId> {
        let roots = self.tree.roots().to_vec();
        let anchors: Vec<(NodeId, Rect)> = self
            .run(&anchor.steps, roots, None)
            .matches
            .into_iter()
            .filter_map(|id| Some((id, self.tree.get(id)?.visible_bounds?)))
            .collect();
        let limit = distance.unwrap_or(NEAR);
        let mut scored: Vec<(f32, u32, NodeId)> = set
            .into_iter()
            .filter_map(|id| {
                let rect = self.tree.get(id)?.visible_bounds?;
                let best = anchors
                    .iter()
                    .filter(|(anchor, _)| *anchor != id)
                    .filter_map(|(_, a)| relation_distance(relation, *a, rect, limit))
                    .min_by(f32::total_cmp)?;
                Some((best, self.order(id), id))
            })
            .collect();
        scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        scored.into_iter().map(|(_, _, id)| id).collect()
    }

    pub(crate) fn run(
        &self,
        steps: &[Step],
        start: Vec<NodeId>,
        mut trace: Option<&mut Vec<StepTrace>>,
    ) -> Run {
        let mut set = start.clone();
        let mut dropped = Vec::new();
        for step in steps {
            let before = set.len();
            let mut dropped_here = 0;
            set = match step {
                Step::Scope(scope) => self.scope(&set, scope),
                Step::HasText { negate, text } => set
                    .into_iter()
                    .filter(|id| self.text_matches(*id, text) != *negate)
                    .collect(),
                Step::Has { negate, inner } => set
                    .into_iter()
                    .filter(|id| {
                        self.run(&inner.steps, vec![*id], None).matches.is_empty() == *negate
                    })
                    .collect(),
                Step::And(other) => {
                    let others = self
                        .run(&other.steps, self.tree.roots().to_vec(), None)
                        .matches;
                    set.into_iter().filter(|id| others.contains(id)).collect()
                }
                // The other side searches from where this run began, so inside `has` it
                // looks only within each candidate.
                Step::Or(other) => {
                    let mut union = set;
                    for id in self.run(&other.steps, start.clone(), None).matches {
                        if !union.contains(&id) {
                            union.push(id);
                        }
                    }
                    union.sort_by_key(|id| self.order(*id));
                    union
                }
                Step::Layout {
                    relation,
                    anchor,
                    distance,
                } => self.layout(set, *relation, anchor, distance.map(|d| d.0)),
                Step::Visible(on) => set
                    .into_iter()
                    .filter(|id| {
                        self.tree.get(*id).is_some_and(|n| {
                            n.visible_bounds.is_some_and(|b| b.area() > 0.0) == *on
                        })
                    })
                    .collect(),
                Step::AsRole(narrow) => {
                    let role = narrow.role().unwrap_or(Role::Unknown);
                    let mut mapped = Vec::new();
                    let mut mismatched = Vec::new();
                    for id in set {
                        match self.narrow(id, role) {
                            Some(target) if !mapped.contains(&target) => mapped.push(target),
                            Some(_) => {}
                            None => mismatched.push((id, role)),
                        }
                    }
                    dropped_here = mismatched.len();
                    // A role mismatch explains an empty result only when nothing narrowed.
                    if mapped.is_empty() {
                        dropped.extend(mismatched);
                    }
                    mapped.retain(|id| {
                        self.tree
                            .get(*id)
                            .is_some_and(|n| self.constraints_hold(n, narrow))
                    });
                    mapped.sort_by_key(|id| self.order(*id));
                    mapped
                }
                Step::First => set.into_iter().take(1).collect(),
                Step::Last => set.last().copied().into_iter().collect(),
                Step::Nth(n) => set.get(*n).copied().into_iter().collect(),
            };
            if let Some(trace) = trace.as_deref_mut() {
                trace.push(StepTrace {
                    step: crate::locator::step_display(step),
                    before,
                    after: set.len(),
                    dropped_for_role: dropped_here,
                });
            }
        }
        Run {
            matches: set,
            dropped,
        }
    }
}

pub(crate) struct Run {
    pub(crate) matches: Vec<NodeId>,
    pub(crate) dropped: Vec<(NodeId, Role)>,
}

fn is_form_control(role: Role) -> bool {
    let caps = role.capabilities();
    [
        Capabilities::CHECKABLE,
        Capabilities::EDITABLE,
        Capabilities::SELECTABLE,
        Capabilities::RANGE_VALUE,
    ]
    .into_iter()
    .any(|cap| caps.contains(cap))
}

fn overlaps(a_start: f32, a_end: f32, b_start: f32, b_end: f32) -> bool {
    a_start < b_end && b_start < a_end
}

fn relation_distance(relation: AstRelation, a: Rect, c: Rect, limit: f32) -> Option<f32> {
    let (a_right, a_bottom) = (a.x + a.width, a.y + a.height);
    let (c_right, c_bottom) = (c.x + c.width, c.y + c.height);
    let vertical = overlaps(a.y, a_bottom, c.y, c_bottom);
    let horizontal = overlaps(a.x, a_right, c.x, c_right);
    match relation {
        AstRelation::RightOf => {
            (c.x >= a_right - 0.5 && vertical).then(|| (c.x - a_right).max(0.0))
        }
        AstRelation::LeftOf => (c_right <= a.x + 0.5 && vertical).then(|| (a.x - c_right).max(0.0)),
        AstRelation::Below => {
            (c.y >= a_bottom - 0.5 && horizontal).then(|| (c.y - a_bottom).max(0.0))
        }
        AstRelation::Above => {
            (c_bottom <= a.y + 0.5 && horizontal).then(|| (a.y - c_bottom).max(0.0))
        }
        AstRelation::Near => {
            let dx = (a.x - c_right).max(c.x - a_right).max(0.0);
            let dy = (a.y - c_bottom).max(c.y - a_bottom).max(0.0);
            let distance = dx.hypot(dy);
            (distance <= limit).then_some(distance)
        }
    }
}

fn check_patterns(steps: &[Step]) -> Result<(), Error> {
    for step in steps {
        match step {
            Step::Scope(scope) | Step::AsRole(scope) => {
                if let Engine::Text(m)
                | Engine::Label(m)
                | Engine::Placeholder(m)
                | Engine::Tooltip(m) = &scope.engine
                {
                    m.check()?;
                }
                for m in scope.name.iter().chain(&scope.description) {
                    m.check()?;
                }
            }
            Step::HasText { text, .. } => text.check()?,
            Step::Has { inner: l, .. }
            | Step::And(l)
            | Step::Or(l)
            | Step::Layout { anchor: l, .. } => {
                check_patterns(&l.steps)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Every match in order, with the step trace. Counts, masks and `all` use this. Nodes an
/// `as-role` step cannot map are dropped and counted.
pub fn resolve_all<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Resolution {
    resolve_all_with(tree, &TreeIndex::new(tree), locator)
}

/// [`resolve_all`] with a prepared index.
pub fn resolve_all_with<R: RoleKind>(
    tree: &SemanticTree,
    index: &TreeIndex,
    locator: &Locator<R>,
) -> Resolution {
    let context = Context { tree, index };
    let mut steps = Vec::new();
    let run = context.run(&locator.steps, tree.roots().to_vec(), Some(&mut steps));
    Resolution {
        matches: run.matches,
        steps,
    }
}

/// Strict: exactly one node, or an error listing why. Every action and single-node assertion
/// uses this.
pub fn resolve<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Result<NodeId, Error> {
    resolve_with(tree, &TreeIndex::new(tree), locator)
}

/// [`resolve`] with a prepared index.
pub fn resolve_with<R: RoleKind>(
    tree: &SemanticTree,
    index: &TreeIndex,
    locator: &Locator<R>,
) -> Result<NodeId, Error> {
    check_patterns(&locator.steps)?;
    let context = Context { tree, index };
    let run = context.run(&locator.steps, tree.roots().to_vec(), None);
    match run.matches.as_slice() {
        [only] => Ok(*only),
        [] => {
            if let Some((id, expected)) = run.dropped.first()
                && let Some(node) = tree.get(*id)
            {
                return Err(Error::RoleMismatch {
                    locator: locator.clone().any_role(),
                    expected: *expected,
                    found: node.role,
                    path: node.path.clone(),
                });
            }
            Err(Error::NotFound {
                locator: locator.clone().any_role(),
                diagnosis: crate::diagnose::diagnose(tree, locator),
            })
        }
        many => Err(ambiguous(&context, locator, many)),
    }
}

fn ambiguous<R: RoleKind>(context: &Context<'_>, locator: &Locator<R>, many: &[NodeId]) -> Error {
    let tree = context.tree;
    let matches = many
        .iter()
        .filter_map(|id| tree.get(*id))
        .map(MatchSummary::of)
        .collect();
    let exact = exact_names(locator);
    let whole_name = (exact != *locator)
        .then(|| {
            context
                .run(&exact.steps, tree.roots().to_vec(), None)
                .matches
                .len()
        })
        .filter(|count| (1..many.len()).contains(count))
        .map(|_| exact.any_role());
    let suggestions = many
        .first()
        .and_then(|id| tree.get(*id))
        .map(|n| crate::suggest::suggest(tree, &n.path))
        .unwrap_or_default()
        .into_iter()
        .take(2)
        .collect();
    Error::Ambiguous {
        locator: locator.clone().any_role(),
        matches,
        whole_name,
        suggestions,
    }
}

fn exact_names<R: RoleKind>(locator: &Locator<R>) -> Locator<R> {
    let mut exact = locator.clone();
    for step in &mut exact.steps {
        if let Step::Scope(scope) = step
            && let Some(name) = &scope.name
            && name.is_contains_or_folded()
        {
            scope.name = Some(TextMatch::exact(name.source()));
        }
    }
    exact
}

/// [`resolve_all`] as paths, for tools that work across snapshots.
pub fn query<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Vec<NodePath> {
    resolve_all(tree, locator)
        .matches
        .into_iter()
        .filter_map(|id| tree.get(id).map(|n| n.path.clone()))
        .collect()
}
