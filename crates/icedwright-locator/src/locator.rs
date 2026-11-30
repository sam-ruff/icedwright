//! The locator: a query, built with `get_by_*` and the [`Scope`] methods, printed and parsed as
//! a selector string, resolved against a tree.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

use icedwright_probe::IntoTestId;
use icedwright_semantics::yaml::STATE_NAMES;
use icedwright_types::role::{self, AnyRole, Capabilities, RoleKind, RoleType, Untyped};
use icedwright_types::{Checked, Logical, Role, StateName, StateValue};

use crate::error::Error;
use crate::selector::{self, AstAttribute, AstEngine, AstRelation, AstStep, SelectorAst};
use crate::text::TextMatch;

/// A test id's Rust path, kept for messages and generated code but never compared.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RustPath(pub(crate) Option<&'static str>);

impl PartialEq for RustPath {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for RustPath {}

impl Hash for RustPath {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

/// A layout distance, compared and hashed by its bits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Distance(pub(crate) f32);

impl PartialEq for Distance {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Distance {}

impl Hash for Distance {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// What a scope step matches.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Engine {
    /// The window root of each current match, not its descendants.
    Page,
    Role(Role),
    Text(TextMatch),
    Label(TextMatch),
    Placeholder(TextMatch),
    Tooltip(TextMatch),
    TestId {
        id: String,
        rust_path: RustPath,
    },
    WidgetId(String),
    Type(String),
}

/// A scope step and the constraints attached to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ScopeStep {
    pub(crate) engine: Engine,
    pub(crate) name: Option<TextMatch>,
    pub(crate) description: Option<TextMatch>,
    pub(crate) states: Vec<(StateName, StateValue)>,
    pub(crate) level: Option<u16>,
    pub(crate) include_hidden: bool,
}

impl ScopeStep {
    fn new(engine: Engine) -> Self {
        Self {
            engine,
            name: None,
            description: None,
            states: Vec::new(),
            level: None,
            include_hidden: false,
        }
    }

    fn set_state(&mut self, state: StateName, value: StateValue) {
        self.states.retain(|(s, _)| *s != state);
        self.states.push((state, value));
        let rank = |s: &StateName| STATE_NAMES.iter().position(|(n, _)| n == s);
        self.states.sort_by_key(|(s, _)| rank(s));
    }
}

/// One step of a locator.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Step {
    Scope(ScopeStep),
    HasText {
        negate: bool,
        text: TextMatch,
    },
    Has {
        negate: bool,
        inner: Locator,
    },
    And(Locator),
    Or(Locator),
    Layout {
        relation: AstRelation,
        anchor: Locator,
        distance: Option<Distance>,
    },
    Visible(bool),
    /// The engine is always `Engine::Role`; the constraints apply to the narrowed node.
    AsRole(ScopeStep),
    First,
    Last,
    Nth(usize),
}

impl ScopeStep {
    pub(crate) fn role(&self) -> Option<Role> {
        match self.engine {
            Engine::Role(role) => Some(role),
            _ => None,
        }
    }
}

/// A query over a semantic tree. Its role type says what the matched node can do.
#[must_use = "a locator does nothing until it is resolved or bound to a harness"]
pub struct Locator<R: RoleKind = AnyRole> {
    pub(crate) steps: Vec<Step>,
    role: PhantomData<fn() -> R>,
}

impl<R: RoleKind> Clone for Locator<R> {
    fn clone(&self) -> Self {
        Self::from_steps(self.steps.clone())
    }
}

impl<R: RoleKind> PartialEq for Locator<R> {
    fn eq(&self, other: &Self) -> bool {
        self.steps == other.steps
    }
}

impl<R: RoleKind> Eq for Locator<R> {}

impl<R: RoleKind> Hash for Locator<R> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.steps.hash(state);
    }
}

impl<R: RoleKind> fmt::Debug for Locator<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Locator({self})")
    }
}

impl<R: RoleKind> fmt::Display for Locator<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.to_ast().fmt(f)
    }
}

impl FromStr for Locator<AnyRole> {
    type Err = Error;

    fn from_str(selector: &str) -> Result<Self, Error> {
        Ok(Locator::from_ast(&selector::parse(selector)?))
    }
}

/// `steps` as they read once appended to `outer`. The other side of an `or` searches from
/// where its run began, which after appending is the whole tree, so each one, at any depth
/// of `or`, is given `outer` first to keep it inside the outer matches.
fn scope_ors(steps: Vec<Step>, outer: &[Step]) -> Vec<Step> {
    if outer.is_empty() {
        return steps;
    }
    steps
        .into_iter()
        .map(|step| {
            let Step::Or(other) = step else {
                return step;
            };
            let mut scoped = outer.to_vec();
            scoped.extend(scope_ors(other.steps, outer));
            Step::Or(Locator::from_steps(scoped))
        })
        .collect()
}

fn scope<R: RoleKind>(engine: Engine) -> Locator<R> {
    Locator::from_steps(vec![Step::Scope(ScopeStep::new(engine))])
}

/// The window roots: in a tree of one window, the whole window. Later steps search below it.
pub fn page() -> Locator<role::Window> {
    scope(Engine::Page)
}

/// Nodes whose role is `R`. The name is always `.name(..)`.
pub fn get_by_role<R: RoleType>(role: R) -> Locator<R> {
    let _ = role;
    scope(Engine::Role(R::ROLE_VALUE))
}

/// Nodes of a role known only at run time.
pub fn get_by_role_dyn(role: Role) -> Locator<AnyRole> {
    scope(Engine::Role(role))
}

/// The smallest nodes whose text content matches.
pub fn get_by_text(text: impl Into<TextMatch>) -> Locator<AnyRole> {
    scope(Engine::Text(text.into()))
}

/// Form controls named by a label.
pub fn get_by_label(text: impl Into<TextMatch>) -> Locator<AnyRole> {
    scope(Engine::Label(text.into()))
}

/// Inputs whose placeholder matches, or whose visible text does while they are empty.
pub fn get_by_placeholder(text: impl Into<TextMatch>) -> Locator<AnyRole> {
    scope(Engine::Placeholder(text.into()))
}

/// Nodes whose tooltip matches.
pub fn get_by_tooltip(text: impl Into<TextMatch>) -> Locator<AnyRole> {
    scope(Engine::Tooltip(text.into()))
}

/// The node with this test id: a `#[derive(TestId)]` value or a string. Never fuzzy.
pub fn get_by_test_id<'a>(id: impl IntoTestId<'a>) -> Locator<AnyRole> {
    scope(test_id_engine(id))
}

fn test_id_engine<'a>(id: impl IntoTestId<'a>) -> Engine {
    let id = id.into_test_id();
    Engine::TestId {
        rust_path: RustPath(id.rust_path),
        id: id.id.into_owned(),
    }
}

/// The node with `widget::Id::new(id)`. Ids from `Id::unique()` cannot be named.
pub fn get_by_widget_id(id: impl Into<String>) -> Locator<AnyRole> {
    scope(Engine::WidgetId(id.into()))
}

/// Nodes whose kind prints as `kind`: `container`, `text_input`, `app`, `iced_cube::tree`.
pub fn of_type(kind: impl Into<String>) -> Locator<AnyRole> {
    scope(Engine::Type(kind.into()))
}

/// A refinement for [`Scope::filter`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Filter {
    /// The node's text content matches.
    HasText(TextMatch),
    /// The node's text content does not match.
    HasNotText(TextMatch),
    /// The locator, scoped to the node, matches something.
    Has(Locator),
    /// The locator, scoped to the node, matches nothing.
    HasNot(Locator),
    /// The node has visible bounds, or has none.
    Visible(bool),
}

/// Keeps nodes whose text content matches.
#[must_use]
pub fn has_text(text: impl Into<TextMatch>) -> Filter {
    Filter::HasText(text.into())
}

/// Keeps nodes whose text content does not match.
#[must_use]
pub fn has_not_text(text: impl Into<TextMatch>) -> Filter {
    Filter::HasNotText(text.into())
}

/// Keeps nodes inside which `inner` matches.
#[must_use]
pub fn has<A: RoleKind>(inner: impl IntoLocator<A>) -> Filter {
    Filter::Has(inner.into_locator().any_role())
}

/// Keeps nodes inside which `inner` matches nothing.
#[must_use]
pub fn has_not<A: RoleKind>(inner: impl IntoLocator<A>) -> Filter {
    Filter::HasNot(inner.into_locator().any_role())
}

/// Keeps nodes with visible bounds, or without. Occlusion is not checked.
#[must_use]
pub fn visible(on: bool) -> Filter {
    Filter::Visible(on)
}

/// Anything that can become a locator of role `R`.
pub trait IntoLocator<R: RoleKind> {
    /// The locator.
    fn into_locator(self) -> Locator<R>;
}

impl<R: RoleKind> IntoLocator<R> for Locator<R> {
    fn into_locator(self) -> Locator<R> {
        self
    }
}

impl<R: RoleKind> IntoLocator<R> for &Locator<R> {
    fn into_locator(self) -> Locator<R> {
        self.clone()
    }
}

/// `get_by_text(s)`: the whole text, exactly.
impl IntoLocator<AnyRole> for &str {
    fn into_locator(self) -> Locator<AnyRole> {
        get_by_text(self)
    }
}

impl<R: RoleKind> Locator<R> {
    pub(crate) fn from_steps(steps: Vec<Step>) -> Self {
        Self {
            steps,
            role: PhantomData,
        }
    }

    pub(crate) fn retype<R2: RoleKind>(self) -> Locator<R2> {
        Locator::from_steps(self.steps)
    }

    pub(crate) fn push<R2: RoleKind>(mut self, step: Step) -> Locator<R2> {
        self.steps.push(step);
        self.retype()
    }

    fn constrain(mut self, change: impl FnOnce(&mut ScopeStep)) -> Self {
        let last = self.steps.iter_mut().rev().find_map(|step| match step {
            Step::Scope(scope) | Step::AsRole(scope) => Some(scope),
            _ => None,
        });
        if let Some(scope) = last {
            change(scope);
        }
        self
    }

    /// The same query with its role type erased.
    pub fn any_role(self) -> Locator<AnyRole> {
        self.retype()
    }

    /// Recovers the role type of a parsed locator whose last scope step is `role=R2`, or
    /// that ends its scopes with `as-role=R2`.
    pub fn try_into_role<R2: RoleType>(self) -> Result<Locator<R2>, Error>
    where
        R: Untyped,
    {
        let found = self.to_ast().result_role();
        if found == Some(R2::ROLE_VALUE) {
            return Ok(self.retype());
        }
        Err(Error::RoleMismatch {
            locator: self.any_role(),
            expected: R2::ROLE_VALUE,
            found: found.unwrap_or(Role::Unknown),
            path: icedwright_semantics::NodePath::default(),
        })
    }

    pub(crate) fn to_ast(&self) -> SelectorAst {
        SelectorAst {
            steps: self.steps.iter().map(step_to_ast).collect(),
        }
    }

    /// The Rust that builds this locator, called on `receiver`:
    /// `ui.get_by_role(role::Button).name("Delete")`. An empty receiver gives the free
    /// function form.
    #[must_use]
    pub fn to_rust_string(&self, receiver: &str) -> String {
        let mut out = String::new();
        let mut role: Option<Role> = None;
        for (i, step) in self.steps.iter().enumerate() {
            let call = step_to_rust(step, &mut role, i == 0);
            if i == 0 && receiver.is_empty() {
                out.push_str(call.trim_start_matches('.'));
            } else if i == 0 {
                out.push_str(receiver);
                out.push('.');
                out.push_str(call.trim_start_matches('.'));
            } else {
                out.push_str(&call);
            }
        }
        out
    }

    /// [`Locator::to_rust_string`] as a parsed expression, for the recorder.
    #[cfg(feature = "codegen")]
    pub fn to_rust(&self, receiver: &str) -> Result<syn::Expr, syn::Error> {
        syn::parse_str(&self.to_rust_string(receiver))
    }

    /// The number of nodes it matches in `tree`.
    #[must_use]
    pub fn count(&self, tree: &icedwright_semantics::SemanticTree) -> usize {
        crate::engine::resolve_all(tree, self).matches.len()
    }

    /// Each current match as its own locator: `nth(0)`, `nth(1)`, and so on.
    pub fn all<'t>(
        &self,
        tree: &'t icedwright_semantics::SemanticTree,
    ) -> impl Iterator<Item = Locator<R>> + use<'t, R> {
        let base = self.clone();
        (0..self.count(tree)).map(move |i| base.clone().push(Step::Nth(i)))
    }
}

impl Locator<AnyRole> {
    pub(crate) fn from_ast(ast: &SelectorAst) -> Self {
        Locator::from_steps(ast.steps.iter().map(step_from_ast).collect())
    }
}

fn engine_to_ast(engine: &Engine) -> AstEngine {
    match engine {
        Engine::Page => AstEngine::Page,
        Engine::Role(role) => AstEngine::Role(*role),
        Engine::Text(t) => AstEngine::Text(t.to_ast()),
        Engine::Label(t) => AstEngine::Label(t.to_ast()),
        Engine::Placeholder(t) => AstEngine::Placeholder(t.to_ast()),
        Engine::Tooltip(t) => AstEngine::Tooltip(t.to_ast()),
        Engine::TestId { id, .. } => AstEngine::TestId(id.clone()),
        Engine::WidgetId(id) => AstEngine::WidgetId(id.clone()),
        Engine::Type(kind) => AstEngine::Type(kind.clone()),
    }
}

fn attributes_of(scope: &ScopeStep) -> Vec<AstAttribute> {
    let mut attributes = Vec::new();
    if let Some(name) = &scope.name {
        attributes.push(AstAttribute::Name(name.to_ast()));
    }
    if let Some(description) = &scope.description {
        attributes.push(AstAttribute::Description(description.to_ast()));
    }
    for (state, value) in &scope.states {
        attributes.push(AstAttribute::State(*state, *value));
    }
    if let Some(level) = scope.level {
        attributes.push(AstAttribute::Level(level));
    }
    if scope.include_hidden {
        attributes.push(AstAttribute::IncludeHidden(true));
    }
    attributes
}

fn apply_attributes(scope: &mut ScopeStep, attributes: &[AstAttribute]) {
    for attribute in attributes {
        match attribute {
            AstAttribute::Name(t) => scope.name = Some(TextMatch::from_ast(t)),
            AstAttribute::Description(t) => scope.description = Some(TextMatch::from_ast(t)),
            AstAttribute::Level(level) => scope.level = Some(*level),
            AstAttribute::IncludeHidden(on) => scope.include_hidden = *on,
            AstAttribute::State(state, value) => scope.set_state(*state, *value),
        }
    }
}

pub(crate) fn into_role_step(role: Role) -> Step {
    Step::AsRole(ScopeStep::new(Engine::Role(role)))
}

fn step_to_ast(step: &Step) -> AstStep {
    match step {
        Step::Scope(scope) => AstStep::Scope {
            engine: engine_to_ast(&scope.engine),
            attributes: attributes_of(scope),
        },
        Step::AsRole(scope) => AstStep::AsRole {
            role: scope.role().unwrap_or(Role::Unknown),
            attributes: attributes_of(scope),
        },
        Step::HasText { negate, text } => AstStep::HasText {
            negate: *negate,
            text: text.to_ast(),
        },
        Step::Has { negate, inner } => AstStep::Has {
            negate: *negate,
            inner: inner.to_ast(),
        },
        Step::And(inner) => AstStep::And(inner.to_ast()),
        Step::Or(inner) => AstStep::Or(inner.to_ast()),
        Step::Layout {
            relation,
            anchor,
            distance,
        } => AstStep::Layout {
            relation: *relation,
            anchor: anchor.to_ast(),
            distance: distance.map(|d| d.0),
        },
        Step::Visible(on) => AstStep::Visible(*on),
        Step::First => AstStep::First,
        Step::Last => AstStep::Last,
        Step::Nth(n) => AstStep::Nth(*n),
    }
}

fn step_from_ast(step: &AstStep) -> Step {
    match step {
        AstStep::Scope { engine, attributes } => {
            let engine = match engine {
                AstEngine::Page => Engine::Page,
                AstEngine::Role(role) => Engine::Role(*role),
                AstEngine::Text(t) => Engine::Text(TextMatch::from_ast(t)),
                AstEngine::Label(t) => Engine::Label(TextMatch::from_ast(t)),
                AstEngine::Placeholder(t) => Engine::Placeholder(TextMatch::from_ast(t)),
                AstEngine::Tooltip(t) => Engine::Tooltip(TextMatch::from_ast(t)),
                AstEngine::TestId(id) => Engine::TestId {
                    id: id.clone(),
                    rust_path: RustPath(None),
                },
                AstEngine::WidgetId(id) => Engine::WidgetId(id.clone()),
                AstEngine::Type(kind) => Engine::Type(kind.clone()),
            };
            let mut scope = ScopeStep::new(engine);
            apply_attributes(&mut scope, attributes);
            Step::Scope(scope)
        }
        AstStep::HasText { negate, text } => Step::HasText {
            negate: *negate,
            text: TextMatch::from_ast(text),
        },
        AstStep::Has { negate, inner } => Step::Has {
            negate: *negate,
            inner: Locator::from_ast(inner),
        },
        AstStep::And(inner) => Step::And(Locator::from_ast(inner)),
        AstStep::Or(inner) => Step::Or(Locator::from_ast(inner)),
        AstStep::Layout {
            relation,
            anchor,
            distance,
        } => Step::Layout {
            relation: *relation,
            anchor: Locator::from_ast(anchor),
            distance: distance.map(Distance),
        },
        AstStep::Visible(on) => Step::Visible(*on),
        AstStep::AsRole { role, attributes } => {
            let mut scope = ScopeStep::new(Engine::Role(*role));
            apply_attributes(&mut scope, attributes);
            Step::AsRole(scope)
        }
        AstStep::First => Step::First,
        AstStep::Last => Step::Last,
        AstStep::Nth(n) => Step::Nth(*n),
    }
}

pub(crate) fn step_display(step: &Step) -> String {
    step_to_ast(step).to_string()
}

fn role_path(role: Role) -> String {
    format!("role::{}", role.type_name())
}

fn state_to_rust(role: Option<Role>, state: StateName, value: StateValue) -> String {
    let caps = role.map_or(Capabilities::NONE, Role::capabilities);
    let gated = |cap: Capabilities| caps.contains(cap);
    let flag = value.as_bool();
    match (state, flag) {
        (StateName::Disabled, Some(on)) => format!(".disabled({on})"),
        (StateName::Focused, Some(on)) => format!(".focused({on})"),
        (StateName::Current, Some(on)) => format!(".current({on})"),
        (StateName::Checked, _) if gated(Capabilities::CHECKABLE) => match value.as_checked() {
            Checked::Mixed => ".checked(Checked::Mixed)".to_owned(),
            Checked::True => ".checked(true)".to_owned(),
            Checked::False => ".checked(false)".to_owned(),
        },
        (StateName::Pressed, Some(on)) if gated(Capabilities::PRESSABLE) => {
            format!(".pressed({on})")
        }
        (StateName::Expanded, Some(on)) if gated(Capabilities::EXPANDABLE) => {
            format!(".expanded({on})")
        }
        (StateName::Selected, Some(on)) if gated(Capabilities::SELECTABLE_ITEM) => {
            format!(".selected({on})")
        }
        (_, Some(on)) => format!(".has_state(StateName::{state:?}, StateValue::Bool({on}))"),
        (_, None) => format!(".has_state(StateName::{state:?}, StateValue::Mixed)"),
    }
}

fn constraints_to_rust(scope: &ScopeStep, role: Option<Role>) -> String {
    let mut out = String::new();
    if let Some(name) = &scope.name {
        out.push_str(&format!(".name({})", name.to_rust()));
    }
    if let Some(description) = &scope.description {
        out.push_str(&format!(".description({})", description.to_rust()));
    }
    for (state, value) in &scope.states {
        out.push_str(&state_to_rust(role, *state, *value));
    }
    if let Some(level) = scope.level {
        out.push_str(&format!(".level({level})"));
    }
    if scope.include_hidden {
        out.push_str(".include_hidden(true)");
    }
    out
}

/// One step as a method call. `Scope` has no `page` method, so a page step after the first
/// is written as `.locator(page())`.
fn step_to_rust(step: &Step, role: &mut Option<Role>, first: bool) -> String {
    match step {
        Step::Scope(scope) => {
            let mut out = match &scope.engine {
                Engine::Page => {
                    *role = Some(Role::Window);
                    if first {
                        ".page()".to_owned()
                    } else {
                        ".locator(page())".to_owned()
                    }
                }
                Engine::Role(r) => {
                    *role = Some(*r);
                    format!(".get_by_role({})", role_path(*r))
                }
                other => {
                    *role = None;
                    match other {
                        Engine::Text(t) => format!(".get_by_text({})", t.to_rust()),
                        Engine::Label(t) => format!(".get_by_label({})", t.to_rust()),
                        Engine::Placeholder(t) => format!(".get_by_placeholder({})", t.to_rust()),
                        Engine::Tooltip(t) => format!(".get_by_tooltip({})", t.to_rust()),
                        Engine::TestId { id, rust_path } => match rust_path.0 {
                            Some(path) => format!(".get_by_test_id({path})"),
                            None => format!(".get_by_test_id({id:?})"),
                        },
                        Engine::WidgetId(id) => format!(".get_by_widget_id({id:?})"),
                        Engine::Type(kind) => format!(".of_type({kind:?})"),
                        Engine::Page | Engine::Role(_) => String::new(),
                    }
                }
            };
            out.push_str(&constraints_to_rust(scope, *role));
            out
        }
        Step::HasText {
            negate: false,
            text,
        } => format!(".filter_has_text({})", text.to_rust()),
        Step::HasText { negate: true, text } => {
            format!(".filter(has_not_text({}))", text.to_rust())
        }
        Step::Has {
            negate: false,
            inner,
        } => format!(".filter(has({}))", inner.to_rust_string("")),
        Step::Has {
            negate: true,
            inner,
        } => format!(".filter(has_not({}))", inner.to_rust_string("")),
        Step::And(inner) => format!(".and({})", inner.to_rust_string("")),
        Step::Or(inner) => format!(".or({})", inner.to_rust_string("")),
        Step::Layout {
            relation,
            anchor,
            distance,
        } => {
            let anchor = anchor.to_rust_string("");
            match (relation, distance) {
                (AstRelation::Near, Some(d)) => {
                    format!(".near_within({anchor}, Logical({:?}))", d.0)
                }
                (relation, _) => format!(".{}({anchor})", relation.name().replace('-', "_")),
            }
        }
        Step::Visible(on) => format!(".filter(visible({on}))"),
        Step::AsRole(scope) => {
            let erase = if role.is_some() { ".any_role()" } else { "" };
            let narrowed = scope.role().unwrap_or(Role::Unknown);
            *role = Some(narrowed);
            format!(
                "{erase}.into_role::<{}>(){}",
                role_path(narrowed),
                constraints_to_rust(scope, *role)
            )
        }
        Step::First => ".first()".to_owned(),
        Step::Last => ".last()".to_owned(),
        Step::Nth(n) => format!(".nth({n})"),
    }
}

/// The builder, scoping, refining and picking methods, written once and shared by
/// [`Locator`], the harness's `Handle` and the remote client's `RemoteHandle`. Gated methods
/// carry method-level `where` clauses, so a wrong role is E0277 on its capability trait.
pub trait Scope: Sized {
    /// The role of the current matches.
    type Role: RoleKind;
    /// The same implementer with another role.
    type With<R2: RoleKind>: Scope<Role = R2>;

    #[doc(hidden)]
    fn map_locator<R2: RoleKind>(
        self,
        f: impl FnOnce(Locator<Self::Role>) -> Locator<R2>,
    ) -> Self::With<R2>;

    /// The locator underneath.
    fn as_locator(&self) -> &Locator<Self::Role>;

    /// The accessible name matches.
    fn name(self, name: impl Into<TextMatch>) -> Self::With<Self::Role> {
        let name = name.into();
        self.map_locator(|l| l.constrain(|s| s.name = Some(name)))
    }

    /// The description matches.
    fn description(self, text: impl Into<TextMatch>) -> Self::With<Self::Role> {
        let text = text.into();
        self.map_locator(|l| l.constrain(|s| s.description = Some(text)))
    }

    /// The node takes input or does not.
    fn disabled(self, on: bool) -> Self::With<Self::Role> {
        self.has_state(StateName::Disabled, StateValue::Bool(on))
    }

    /// The node has focus or does not.
    fn focused(self, on: bool) -> Self::With<Self::Role> {
        self.has_state(StateName::Focused, StateValue::Bool(on))
    }

    /// The node is the current item or is not.
    fn current(self, on: bool) -> Self::With<Self::Role> {
        self.has_state(StateName::Current, StateValue::Bool(on))
    }

    /// Any state, by name. An unknown state never matches.
    fn has_state(self, state: StateName, value: StateValue) -> Self::With<Self::Role> {
        self.map_locator(|l| l.constrain(|s| s.set_state(state, value)))
    }

    /// Matches hidden and inert nodes too.
    fn include_hidden(self, on: bool) -> Self::With<Self::Role> {
        self.map_locator(|l| l.constrain(|s| s.include_hidden = on))
    }

    /// Checked, unchecked or mixed.
    fn checked(self, state: impl Into<Checked>) -> Self::With<Self::Role>
    where
        Self::Role: role::Checkable,
    {
        self.has_state(StateName::Checked, StateValue::from(state.into()))
    }

    /// Pressed or not.
    fn pressed(self, on: bool) -> Self::With<Self::Role>
    where
        Self::Role: role::Pressable,
    {
        self.has_state(StateName::Pressed, StateValue::Bool(on))
    }

    /// Expanded or not.
    fn expanded(self, on: bool) -> Self::With<Self::Role>
    where
        Self::Role: role::Expandable,
    {
        self.has_state(StateName::Expanded, StateValue::Bool(on))
    }

    /// Selected or not.
    fn selected(self, on: bool) -> Self::With<Self::Role>
    where
        Self::Role: role::SelectableItem,
    {
        self.has_state(StateName::Selected, StateValue::Bool(on))
    }

    /// At this level, from 1.
    fn level(self, level: u16) -> Self::With<Self::Role>
    where
        Self::Role: role::Leveled,
    {
        self.map_locator(|l| l.constrain(|s| s.level = Some(level)))
    }

    /// Descendants of each match with role `R2`.
    fn get_by_role<R2: RoleType>(self, role: R2) -> Self::With<R2> {
        let _ = role;
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Role(R2::ROLE_VALUE)))))
    }

    /// Descendants of each match whose text matches.
    fn get_by_text(self, text: impl Into<TextMatch>) -> Self::With<AnyRole> {
        let text = text.into();
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Text(text)))))
    }

    /// Descendants of each match named by a label.
    fn get_by_label(self, text: impl Into<TextMatch>) -> Self::With<AnyRole> {
        let text = text.into();
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Label(text)))))
    }

    /// Descendants of each match with this placeholder.
    fn get_by_placeholder(self, text: impl Into<TextMatch>) -> Self::With<AnyRole> {
        let text = text.into();
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Placeholder(text)))))
    }

    /// Descendants of each match with this tooltip.
    fn get_by_tooltip(self, text: impl Into<TextMatch>) -> Self::With<AnyRole> {
        let text = text.into();
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Tooltip(text)))))
    }

    /// Descendants of each match with this test id.
    fn get_by_test_id<'a>(self, id: impl IntoTestId<'a>) -> Self::With<AnyRole> {
        let engine = test_id_engine(id);
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(engine))))
    }

    /// Descendants of each match of this kind.
    fn of_type(self, kind: impl Into<String>) -> Self::With<AnyRole> {
        let kind = kind.into();
        self.map_locator(|l| l.push(Step::Scope(ScopeStep::new(Engine::Type(kind)))))
    }

    /// `inner`, searched inside each match.
    fn locator<R2: RoleKind>(self, inner: impl IntoLocator<R2>) -> Self::With<R2> {
        let inner = inner.into_locator();
        self.map_locator(|mut l| {
            let scoped = scope_ors(inner.steps, &l.steps);
            l.steps.extend(scoped);
            l.retype()
        })
    }

    /// Keeps the matches the filter accepts.
    fn filter(self, filter: Filter) -> Self::With<Self::Role> {
        let step = match filter {
            Filter::HasText(text) => Step::HasText {
                negate: false,
                text,
            },
            Filter::HasNotText(text) => Step::HasText { negate: true, text },
            Filter::Has(inner) => Step::Has {
                negate: false,
                inner,
            },
            Filter::HasNot(inner) => Step::Has {
                negate: true,
                inner,
            },
            Filter::Visible(on) => Step::Visible(on),
        };
        self.map_locator(|l| l.push(step))
    }

    /// Keeps matches whose text content matches.
    fn filter_has_text(self, text: impl Into<TextMatch>) -> Self::With<Self::Role> {
        self.filter(has_text(text))
    }

    /// Keeps matches that `other`, searched from the roots, also matches.
    fn and<A: RoleKind>(self, other: impl IntoLocator<A>) -> Self::With<Self::Role> {
        let other = other.into_locator().any_role();
        self.map_locator(|l| l.push(Step::And(other)))
    }

    /// The matches of both, in order. Both sides have the same role type. `other` searches
    /// from where the whole locator does: the roots, or each candidate inside [`has`].
    fn or(self, other: impl IntoLocator<Self::Role>) -> Self::With<Self::Role> {
        let other = other.into_locator().any_role();
        self.map_locator(|l| l.push(Step::Or(other)))
    }

    /// Matches to the right of an anchor, nearest first.
    fn right_of<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role> {
        layout(
            self,
            AstRelation::RightOf,
            anchor.into_locator().any_role(),
            None,
        )
    }

    /// Matches to the left of an anchor, nearest first.
    fn left_of<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role> {
        layout(
            self,
            AstRelation::LeftOf,
            anchor.into_locator().any_role(),
            None,
        )
    }

    /// Matches above an anchor, nearest first.
    fn above<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role> {
        layout(
            self,
            AstRelation::Above,
            anchor.into_locator().any_role(),
            None,
        )
    }

    /// Matches below an anchor, nearest first.
    fn below<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role> {
        layout(
            self,
            AstRelation::Below,
            anchor.into_locator().any_role(),
            None,
        )
    }

    /// Matches within 50 logical pixels of an anchor, nearest first.
    fn near<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role> {
        layout(
            self,
            AstRelation::Near,
            anchor.into_locator().any_role(),
            None,
        )
    }

    /// Matches within `distance` of an anchor, nearest first. A negative or NaN distance is
    /// zero and an infinite one is [`f32::MAX`], so the locator still prints as a selector.
    fn near_within<A: RoleKind>(
        self,
        anchor: impl IntoLocator<A>,
        distance: Logical<f32>,
    ) -> Self::With<Self::Role> {
        let distance = if distance.0 > 0.0 {
            distance.0.min(f32::MAX)
        } else {
            0.0
        };
        layout(
            self,
            AstRelation::Near,
            anchor.into_locator().any_role(),
            Some(Distance(distance)),
        )
    }

    /// The first match.
    fn first(self) -> Self::With<Self::Role> {
        self.map_locator(|l| l.push(Step::First))
    }

    /// The last match.
    fn last(self) -> Self::With<Self::Role> {
        self.map_locator(|l| l.push(Step::Last))
    }

    /// The match at `index`, from 0.
    fn nth(self, index: usize) -> Self::With<Self::Role> {
        self.map_locator(|l| l.push(Step::Nth(index)))
    }

    /// The same matches with the role type erased.
    fn any_role(self) -> Self::With<AnyRole> {
        self.map_locator(Locator::retype)
    }

    /// Narrows to a role type: each match itself, or the content-named ancestor it is
    /// written on. Checked when the locator resolves.
    fn into_role<R2: RoleType>(self) -> Self::With<R2>
    where
        Self::Role: Untyped,
    {
        self.map_locator(|l| l.push(into_role_step(R2::ROLE_VALUE)))
    }
}

fn layout<S: Scope>(
    scope: S,
    relation: AstRelation,
    anchor: Locator,
    distance: Option<Distance>,
) -> S::With<S::Role> {
    scope.map_locator(|l| {
        l.push(Step::Layout {
            relation,
            anchor,
            distance,
        })
    })
}

impl<R: RoleKind> Scope for Locator<R> {
    type Role = R;
    type With<R2: RoleKind> = Locator<R2>;

    fn map_locator<R2: RoleKind>(self, f: impl FnOnce(Locator<R>) -> Locator<R2>) -> Locator<R2> {
        f(self)
    }

    fn as_locator(&self) -> &Locator<R> {
        self
    }
}
