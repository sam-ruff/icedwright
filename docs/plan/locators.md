# Locators

A `Locator` is a query, not a reference: it holds no node and no harness, and it is evaluated afresh against each semantic tree snapshot, so the same `get_by_role(role::Button).name("Delete")` finds the button before a re-render, after it and in a trace replayed a week later. The query engine is a pure function from a `SemanticTree` and a `Locator` to an ordered list of nodes, which is why `icedwright-locator` is tested entirely against hand-built trees with no renderer and no iced runtime. A locator carries its role in its type, `Locator<role::CheckBox>`, so the harness can offer `check()` on a checkbox and refuse it, at compile time, on a button. Every locator also prints as a selector string such as `role=button[name="Delete"] >> nth=0` through `Display` and parses back through `FromStr`; a literal selector written in a test is checked when the test compiles, by `sel!`. The harness binds a `Locator<R>` to itself as a `Handle<'h, P, R>`, which carries the actions and `expect` (`README.md`, "Decisions already made"); this file defines that type's shape and the pure half beneath it.

`iced_test` 0.14 selects by exact text, `widget::Id`, point, focus or a closure over `Candidate` (`iced_selector-0.14.0/src/target.rs:160`), and picks the first match silently. icedwright locators differ in four ways: they match roles and accessible names from the semantic tree (`semantics.md`), they skip nodes behind a modal dialog, they refuse to act on an ambiguous match, and what can be done with a match is known from its type.

## API

Role types, their capability traits, `AnyRole` and `Untyped` are defined in `icedwright_types::role`, with the single role and capability table in `semantics.md` ("Roles"), and re-exported here and from `icedwright::prelude`. `Logical` and `Rect` come from `icedwright-types` too.

```rust
use icedwright_locator::{Locator, Scope, TextMatch, role::{self, AnyRole, RoleKind, RoleType}};

pub fn get_by_role<R: RoleType>(role: R) -> Locator<R>;          // the name is always .name(..)
pub fn get_by_role_dyn(role: Role) -> Locator<AnyRole>;           // a role known only at run time
pub fn get_by_text(text: impl Into<TextMatch>) -> Locator<AnyRole>;
pub fn get_by_label(text: impl Into<TextMatch>) -> Locator<AnyRole>;
pub fn get_by_placeholder(text: impl Into<TextMatch>) -> Locator<AnyRole>;
pub fn get_by_tooltip(text: impl Into<TextMatch>) -> Locator<AnyRole>;
pub fn get_by_test_id<'a>(id: impl IntoTestId<'a>) -> Locator<AnyRole>;   // a #[derive(TestId)] value or a string
pub fn get_by_widget_id(id: impl Into<String>) -> Locator<AnyRole>;      // matches WidgetId::Custom
pub fn of_type(kind: impl Into<String>) -> Locator<AnyRole>;             // Kind: "text_input", "iced_cube::tree"

#[must_use = "a locator does nothing until it is resolved or bound to a harness"]
pub struct Locator<R: RoleKind = AnyRole> { steps: Vec<Step>, role: PhantomData<fn() -> R> }
// Clone, Debug, PartialEq, Eq and Hash are implemented by hand, without bounds on R.

/// The builder, scoping, refining and picking methods, written once as provided methods and
/// implemented by `Locator<R>`, the harness's `Handle<'h, P, R>` and the remote client's
/// `RemoteHandle<'c, R>`, so the three cannot drift. In the prelude.
pub trait Scope: Sized {
    type Role: RoleKind;
    type With<R2: RoleKind>: Scope<Role = R2>;
    #[doc(hidden)]
    fn map_locator<R2: RoleKind>(self, f: impl FnOnce(Locator<Self::Role>) -> Locator<R2>) -> Self::With<R2>;
    fn as_locator(&self) -> &Locator<Self::Role>;

    // Constraints on the last scope step, for every role.
    fn name(self, name: impl Into<TextMatch>) -> Self::With<Self::Role>;
    fn description(self, text: impl Into<TextMatch>) -> Self::With<Self::Role>;
    fn disabled(self, on: bool) -> Self::With<Self::Role>;
    fn focused(self, on: bool) -> Self::With<Self::Role>;
    fn current(self, on: bool) -> Self::With<Self::Role>;
    fn has_state(self, state: StateName, value: StateValue) -> Self::With<Self::Role>;  // run-time form
    fn include_hidden(self, on: bool) -> Self::With<Self::Role>;

    // Constraints on capability states: method-level where clauses, so misuse is E0277.
    fn checked(self, state: impl Into<Checked>) -> Self::With<Self::Role> where Self::Role: role::Checkable;
    fn pressed(self, on: bool) -> Self::With<Self::Role> where Self::Role: role::Pressable;
    fn expanded(self, on: bool) -> Self::With<Self::Role> where Self::Role: role::Expandable;
    fn selected(self, on: bool) -> Self::With<Self::Role> where Self::Role: role::SelectableItem;
    fn level(self, level: u16) -> Self::With<Self::Role> where Self::Role: role::Leveled;

    // Scoping: search descendants (including owned subtrees) of each current match.
    fn get_by_role<R2: RoleType>(self, role: R2) -> Self::With<R2>;
    fn get_by_text(self, text: impl Into<TextMatch>) -> Self::With<AnyRole>;
    fn get_by_label(self, text: impl Into<TextMatch>) -> Self::With<AnyRole>;
    fn get_by_placeholder(self, text: impl Into<TextMatch>) -> Self::With<AnyRole>;
    fn get_by_tooltip(self, text: impl Into<TextMatch>) -> Self::With<AnyRole>;
    fn get_by_test_id<'a>(self, id: impl IntoTestId<'a>) -> Self::With<AnyRole>;
    fn of_type(self, kind: impl Into<String>) -> Self::With<AnyRole>;
    fn locator<R2: RoleKind>(self, inner: impl IntoLocator<R2>) -> Self::With<R2>;

    // Refining the current matches; the role is unchanged.
    fn filter(self, filter: Filter) -> Self::With<Self::Role>;
    fn filter_has_text(self, text: impl Into<TextMatch>) -> Self::With<Self::Role>;
    fn and<A: RoleKind>(self, other: impl IntoLocator<A>) -> Self::With<Self::Role>;
    fn or(self, other: impl IntoLocator<Self::Role>) -> Self::With<Self::Role>;     // same role on both sides
    fn right_of<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role>;
    fn left_of<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role>;
    fn above<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role>;
    fn below<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role>;
    fn near<A: RoleKind>(self, anchor: impl IntoLocator<A>) -> Self::With<Self::Role>;     // within Logical(50.0)
    fn near_within<A: RoleKind>(self, anchor: impl IntoLocator<A>, distance: Logical<f32>) -> Self::With<Self::Role>;

    // Picking one.
    fn first(self) -> Self::With<Self::Role>;
    fn last(self) -> Self::With<Self::Role>;
    fn nth(self, index: usize) -> Self::With<Self::Role>;

    // Changing the role type.
    fn any_role(self) -> Self::With<AnyRole>;
    /// Narrow to a role type. Checked when the locator resolves (see below).
    fn into_role<R2: RoleType>(self) -> Self::With<R2> where Self::Role: role::Untyped;
}

impl<R: RoleKind> Scope for Locator<R> { type Role = R; type With<R2: RoleKind> = Locator<R2>; /* … */ }

impl<R: RoleKind> Locator<R> {
    pub fn to_rust_string(&self, receiver: &str) -> String;   // `ui.get_by_role(role::Button).name("Delete")`
    #[cfg(feature = "codegen")]
    pub fn to_rust(&self, receiver: &str) -> syn::Expr;       // for the recorder
    /// Recover the role type of a parsed locator whose last scope step is role=R2 or as-role=R2.
    pub fn try_into_role<R2: RoleType>(self) -> Result<Locator<R2>, Error> where R: role::Untyped;
}

impl<R: RoleKind> fmt::Display for Locator<R> { /* canonical selector string */ }
impl FromStr for Locator<AnyRole> { type Err = Error; }

pub enum Filter { HasText(TextMatch), HasNotText(TextMatch), Has(Locator), HasNot(Locator), Visible(bool) }
pub fn has_text(text: impl Into<TextMatch>) -> Filter;
pub fn has_not_text(text: impl Into<TextMatch>) -> Filter;
pub fn has<A: RoleKind>(inner: impl IntoLocator<A>) -> Filter;
pub fn has_not<A: RoleKind>(inner: impl IntoLocator<A>) -> Filter;
pub fn visible(on: bool) -> Filter;

/// Anything that can become a locator of role R: what `Harness::locate` and the scoping methods accept.
pub trait IntoLocator<R: RoleKind> { fn into_locator(self) -> Locator<R>; }
impl<R: RoleKind> IntoLocator<R> for Locator<R> {}
impl<R: RoleKind> IntoLocator<R> for &Locator<R> {}           // clones
impl IntoLocator<AnyRole> for &str {}                          // get_by_text(s): whole text, exact
```

`get_by_role` takes a role type, not the enum, so `get_by_role(Role::Button)` does not compile: `Role` does not implement `RoleType`, and the E0277 shows `RoleType`'s message pointing at `role::Button`, and the docs point at `get_by_role_dyn` for a role that arrives at run time. Every method takes `self` and returns a new value, because `Locator` is cheap to clone and a `Handle` can only offer the same methods by value. Where a method only needs a locator's steps (anchors, `has`, `and`), it is generic over the anchor's role, so typed and untyped locators both go in without conversion.

`Scope` exists so that the builder surface is written once. Its provided methods call `map_locator`, which each implementer forwards to the `Locator` it holds; `Handle` and `RemoteHandle` keep their harness or connection borrow and change only the role parameter. Gated methods (`checked`, `pressed`, `expanded`, `selected`, `level`, `into_role`) carry method-level `where` clauses, never bounded impls, so calling one on the wrong role is E0277 on the capability trait or on `Untyped`, which shows that trait's `#[diagnostic::on_unimplemented]` message (`semantics.md`, "Role types and capabilities"). The accessor is `as_locator`, so it cannot clash with the scoping method `locator(inner)`.

Erasing and recovering the role are `any_role` and `try_into_role`, rather than `From` and `TryFrom`. `RoleType` is defined in `icedwright-types`, so this crate cannot prove that `AnyRole` never implements it, and `impl<R: RoleType> From<Locator<R>> for Locator<AnyRole>` would overlap core's `impl<T> From<T> for T` as far as coherence can tell. Inside `icedwright-types`, where both the trait and the types are local, `From<R> for Role` and `TryFrom<Role> for role::X` are fine and exist.

### `Handle` and `into_role`

`Handle` lives in `icedwright` with the harness, but its shape follows from the types above, so it is fixed here and `actions.md` and `assertions.md` build on it:

```rust
#[must_use = "a handle does nothing until an action or expect uses it"]
pub struct Handle<'h, P: TestProgram, R: RoleKind = AnyRole> {
    harness: &'h mut Harness<P>,
    locator: Locator<R>,
}

impl<'h, P: TestProgram, R: RoleKind> Scope for Handle<'h, P, R> {
    type Role = R;
    type With<R2: RoleKind> = Handle<'h, P, R2>;
    /* map_locator keeps the harness borrow; every builder method comes from Scope */
}

impl<'h, P: TestProgram, R: RoleKind> Handle<'h, P, R> {
    pub fn into_locator(self) -> Locator<R>;
    /// Each current match as its own locator (`nth(i)`), resolved now.
    pub fn all(self) -> icedwright::Result<Vec<Locator<R>>>;
}

impl<P: TestProgram> Harness<P> {
    pub fn get_by_role<R: RoleType>(&mut self, role: R) -> Handle<'_, P, R>;
    pub fn get_by_text(&mut self, text: impl Into<TextMatch>) -> Handle<'_, P, AnyRole>;
    // … the other get_by_* constructors, each returning Handle<'_, P, AnyRole>
    pub fn locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>) -> Handle<'_, P, R>;
}
```

`TestProgram` is `harness.md`'s bound for every harness API. `Handle::all` returns plain locators in a `Vec`, which is `IntoIterator`, so `for row in ui.locate(&rows).all()? { ui.locate(row).click()?; }` works without a lending iterator.

Actions take `&mut self`, live in one `impl` for every `R: RoleKind`, and gate with method-level `where` clauses on the capabilities in `semantics.md`'s table: `click`, `hover`, `focus` and `press` on every role; `check`, `uncheck` and `set_checked` where `R: Checkable`; `fill`, `clear` and `press_sequentially` where `R: Editable`; `select_option` where `R: Selectable`; `expand` and `collapse` where `R: Expandable`; `set_value` where `R: RangeValue`; `select` where `R: SelectableItem` (`actions.md`). Matchers follow the same rule: `to_be_checked` where `R: Checkable`, `to_be_pressed` where `R: Pressable`, `to_be_expanded` where `R: Expandable`, `to_be_editable` where `R: Editable`, `to_be_selected` where `R: SelectableItem`, `to_have_level(u16)` where `R: Leveled`, and one `to_have_value` where `R: HasValue`, taking text or a number (`assertions.md`). The visibility and text matchers work on every role.

`into_role` exists only where the role is `AnyRole`, through `where Self::Role: Untyped`, and only as the `Scope` method: neither `Handle` nor `RemoteHandle` has an inherent `into_role`, which would overlap it. There is no `FormControl` capability; `to_be_editable` is gated on `Editable` (`semantics.md`). Narrowing a handle that already has a role type to a different one cannot be right, so `get_by_role(role::Button).into_role::<role::CheckBox>()` does not compile, and the error is E0277 with `Untyped`'s message telling the reader to call `.any_role()` first if they mean it. `into_role::<AnyRole>()` does not compile either, because `AnyRole` is not a `RoleType`.

The narrowing is checked when the locator resolves. An `as-role` step maps each current match to itself if its role is `R`, or else to its nearest ancestor with role `R` when every node between them is ignored or takes its name from content and that ancestor's name contains the match's text. So `get_by_text("Delete").into_role::<role::Button>()` finds the button the word is written on, the common case, and `get_by_test_id(Ids::NewItem).into_role::<role::TextBox>()` checks the annotated node directly. A match with no such node fails strict resolution with `Error::RoleMismatch { expected, found, path }`, never a silent filter, because a wrong narrowing is a mistake in the test.

A test against the `todo` example, with its derived test ids:

```rust
#[test]
fn deleting_asks_first() -> icedwright::Result {
    let mut ui = common::harness()?;   // todo's tests/common/mod.rs, on todo::program(.., Annotations::On)
    let rows = get_by_test_id(Ids::TodoList).get_by_role(role::ListItem);

    ui.locate(&rows).filter_has_text("Buy milk").get_by_role(role::Button).name("Delete").click()?;
    let confirm = get_by_role(role::Dialog).name("Delete Buy milk?");
    ui.locate(&confirm).get_by_role(role::Button).name("Delete").click()?;

    expect(ui.locate(&rows).filter_has_text("Buy milk")).to_have_count(0)?;
    expect(ui.locate(&rows)).to_have_count(2)?;

    ui.get_by_text("Show completed").into_role::<role::CheckBox>().check()?;
    expect(ui.get_by_role(role::CheckBox).name("Show completed")).to_be_checked()?;
    Ok(())
}
```

## Text matching

`TextMatch` lives here, because it is part of the pure query; `assertions.md` re-exports it.

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct TextMatch {
    kind: Kind,                     // Whole, Contains or Regex, private
    text: String,                   // the literal, or the regex source
    regex: Option<Result<regex::Regex, String>>,   // compiled once; Err keeps the message
    case_sensitive: bool,
    normalise_whitespace: bool,
}

impl From<&str> for TextMatch { … }     // whole, case-sensitive, whitespace normalised
impl From<String> for TextMatch { … }   // the same

impl TextMatch {
    pub fn contains(text: impl Into<String>) -> TextMatch;   // substring, case-sensitive, normalised
    pub fn regex(pattern: &str) -> TextMatch;                // regex crate; invalid patterns fail at resolve
    pub fn try_regex(pattern: &str) -> Result<TextMatch, Error>;
    pub fn ignore_case(self) -> Self;
    pub fn preserve_whitespace(self) -> Self;
    pub fn matches(&self, haystack: &str) -> bool;
    pub fn is_exact(&self) -> bool;
    pub fn source(&self) -> &str;
}
```

The fields are private, so the `regex` crate is not part of the public API, and a pattern that failed to compile can be held as its source and error message.

A bare `&str` means the whole text, exactly, after whitespace normalisation, in every API that takes a `TextMatch`: locators, filters, `to_have_text`, `to_have_value` and the rest (`review.md`, "API shape"). So `name("Save")` never matches "Save as template", `get_by_text("Delete")` and `ui.locate("Delete")` mean the same thing, and the same string means the same thing one call apart. Substring matching is `TextMatch::contains("Save")`, and regex matching is `TextMatch::regex(r"^\d+ items$")`. This departs from Playwright, whose `getByText` defaults to a case-insensitive substring; the guide's first page says so.

Normalising trims the ends and collapses every run of Unicode whitespace, including no-break space and newlines, to one space, on both sides of the comparison, so text that wraps differently at another window width still matches. `ignore_case` lowercases both sides with `str::to_lowercase`, which is Unicode-aware but not locale-aware (Turkish dotted and dotless i do not fold together). Regexes use the `regex` crate, which has no look-around or backreferences, and match anywhere unless anchored; normalisation applies to the haystack first unless `preserve_whitespace` is set.

`TextMatch::regex` returns a `TextMatch` rather than a `Result` so it fits in a builder chain. An invalid pattern is kept as its source and makes resolution fail with `Error::BadPattern`, which names the pattern and the regex crate's message; `try_regex` checks up front, and a regex inside `sel!` is checked at compile time. `PartialEq` for `TextMatch` compares a regex by its source and flags.

## What each query matches

All queries skip nodes that are `hidden` or `inert` (`semantics.md`) unless `include_hidden(true)` is set, and see through `ignored` generics. `offscreen` nodes still match, because actions scroll to them.

| Query | Matches a node when |
|---|---|
| `get_by_role(r)` | its role is `R::ROLE_VALUE` |
| `.name(m)` | its computed accessible name matches `m` |
| a state constraint | the state is known and equal; an unknown state (`None`) never matches, and the diagnosis says it was unknown rather than different |
| `get_by_text(m)` | its text content matches and no child's text content also matches (the smallest node that holds the text) |
| `get_by_label(m)` | it is a form control whose name came from `NameSource::LabelledBy`, `LabelFor` or `Annotation`, and that name matches |
| `get_by_placeholder(m)` | its `placeholder` matches, or it is an unannotated text input whose visible text matches (which may be its placeholder, see `semantics.md`) |
| `get_by_tooltip(m)` | its `tooltip` field matches |
| `get_by_test_id(id)` | its test id equals the id's string exactly; test ids are never fuzzy |
| `get_by_widget_id(s)` | its `widget_id` is `WidgetId::Custom(s)`; ids made by `Id::unique()` cannot be named |
| `of_type(k)` | its `Kind` prints as `k`: `container`, `scrollable`, `text_input`, `text`, `focusable`, `custom`, `app`, or a component kind such as `iced_cube::tree` |
| `.into_role::<R>()` | as described above: itself or its content-named ancestor has role `R` |

`get_by_test_id` accepts a `#[derive(TestId)]` value or any string (`semantics.md`, "Typed test ids"). A typed id keeps its Rust path, so errors and `to_rust_string` print `get_by_test_id(Ids::TodoList)` while the selector string prints `test-id="todo-list"`.

Text content is the node's own text joined with its non-hidden descendants' text in tree order, separated by spaces, cached per node by `SemanticTree::text_content`. A sentence built from three `text` widgets in a `row!` is therefore found by `get_by_text("3 items left")`, and the match is the row, not one of its pieces.

## Scoping, order and combining

A locator is a list of steps evaluated left to right over an ordered set of nodes. The set starts as all window roots. A scope step (any `get_by_*`, `of_type` or `locator`) replaces the set with the matching descendants of every node in it, following `owns`, so `get_by_role(role::Button).name("Actions").get_by_role(role::MenuItem)` finds items in the menu the button opened even though the menu lives in an overlay layer. Constraints (`name`, states, `level`, `include_hidden`) attach to the scope step before them. A refine step (`filter`, `and`, `or`, a layout relation, `into_role`) keeps or maps a subset. A pick step (`first`, `last`, `nth`) keeps one. The role type of the result is the role of the last scope step, or of `into_role` after it.

Results are in `Node::order`, base layer before overlays. Duplicates from overlapping scopes are removed. Layout relations are the exception: they sort by distance from the nearest anchor, ties broken by order, so `get_by_role(role::TextBox).right_of(get_by_text("Server")).first()` is the input nearest that label.

`has(inner)` keeps a node when `inner`, scoped to that node, matches at least one node. `and(other)` keeps nodes that `other`, evaluated from the roots, also matches. `or(other)` is the union in order, and requires both sides to have the same role type, because the result has one; erase both with `.any_role()` to mix them. Its other side searches from where its run began, so `outer.locator(a.or(b))`, which appends the inner steps, gives each `or` in them, at any depth, the outer steps first (`outer >> a >> or=(outer >> b)`), keeping both sides inside `outer` as Playwright does, with no new selector syntax. `visible(true)` keeps nodes with non-empty `visible_bounds`; it does not check occlusion, which is an actionability check (`actions.md`).

Layout relations use `visible_bounds` and drop anchors and candidates that have none. Distances are `Logical` pixels, the newtype from `icedwright-protocol`, so a physical-pixel value cannot be passed by accident. With anchor rectangle A and candidate C:

| Relation | C qualifies when | Distance |
|---|---|---|
| `right_of` | `C.left >= A.right - 0.5` and their vertical ranges overlap | `C.left - A.right` |
| `left_of` | `C.right <= A.left + 0.5` and vertical ranges overlap | `A.left - C.right` |
| `below` | `C.top >= A.bottom - 0.5` and horizontal ranges overlap | `C.top - A.bottom` |
| `above` | `C.bottom <= A.top + 0.5` and horizontal ranges overlap | `A.top - C.bottom` |
| `near_within(d)` | the shortest distance between the rectangles is at most `d` | that distance |

Playwright's own layout selectors drop the overlap requirement. icedwright keeps it, because desktop layouts put unrelated controls far to the right in the same window, and "anything to the right at any height" would match them.

## Resolution and strictness

```rust
pub struct Resolution { pub matches: Vec<NodeId>, pub steps: Vec<StepTrace> }
pub struct StepTrace { pub step: String, pub before: usize, pub after: usize, pub dropped_for_role: usize }

/// Strict: exactly one node, or an error. Every action and single-node assertion uses this.
pub fn resolve<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Result<NodeId, Error>;
/// Non-strict: every match in order, with the step trace. Counts, masks and `all` use this.
pub fn resolve_all<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Resolution;
/// resolve_all, as paths, for tools that work across snapshots.
pub fn query<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Vec<NodePath>;

impl<R: RoleKind> Locator<R> {
    pub fn count(&self, tree: &SemanticTree) -> usize;
    pub fn all<'t>(&self, tree: &'t SemanticTree) -> impl Iterator<Item = Locator<R>> + use<'t, R>;   // nth(0), nth(1), …
}

/// The crate's one error type, folded into icedwright::Error with From.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("{locator} matched nothing.\n{diagnosis}")]
    NotFound { locator: Locator, diagnosis: Diagnosis },
    #[error("{locator} matched {} nodes, but this needs exactly one.\n…", .matches.len())]
    Ambiguous { locator: Locator, matches: Vec<MatchSummary>, suggestions: Vec<Suggestion> },
    #[error("{locator} expected role {expected} at {path}, found {found}")]
    RoleMismatch { locator: Locator, expected: Role, found: Role, path: NodePath },
    #[error("invalid regex {pattern:?}: {message}")]
    BadPattern { pattern: String, message: String },
    #[error(transparent)]
    Parse(#[from] ParseError),
}

pub struct MatchSummary { pub path: NodePath, pub role: Role, pub name: Option<String>, pub bounds: Rect, pub states: States }
```

`resolve` and its friends take `&Locator<R>` with a named `R` because the role type appears in two arguments' worth of bounds in the harness; where a function takes a single locator by value and needs nothing from its role, it takes `impl IntoLocator<AnyRole>`. In the non-strict functions, nodes an `as-role` step cannot map are dropped and counted in `StepTrace::dropped_for_role`, so a count of zero says why. The ambiguous error lists every match, not the first few, because the reader needs to see the one they meant:

```
role=button[name="Delete"c] matched 2 nodes, but click needs exactly one.
  - window "Todo" / #todo-list / listitem "Buy milk" / button "Delete"        at 610,88 64x32
  - window "Todo" / #todo-list / listitem "Buy milk" / button "Delete all"    at 682,88 88x32
The name is a contains match. To match the whole name:
  role=button[name="Delete"]
Or scope it:
  test-id="todo-list" >> role=listitem[name="Buy milk"] >> role=button[name="Delete"]
```

The "to match the whole name" hint appears whenever a contains or case-insensitive name constraint caused the ambiguity. The other lines come from `suggest`.

## Suggestions

```rust
pub struct Suggestion {
    pub locator: Locator<AnyRole>,
    pub rule: SuggestRule,         // TestId, RoleName, Label, Placeholder, Tooltip, Text, Scoped, Structural
    pub warning: Option<String>,   // set for Structural
}

pub fn suggest(tree: &SemanticTree, node: &NodePath) -> Vec<Suggestion>;
```

This file owns the signature, `tooling.md` owns the ranking rules, and there is no separate `suggest_all`: `suggest` returns every candidate for one node, best first. Each candidate is run through `resolve_all` against the same tree and dropped unless it matches exactly that node. Suggestions are `Locator<AnyRole>` because they are built at run time from a tree; their `to_rust_string` still prints `get_by_role(role::Button)` when the first step is a role, so recorder output is typed. The inspector shows the whole list, the recorder takes the first, error messages show the first two, and `beyond.md`'s exploration prints `suggest(..)[0].locator.to_rust_string("ui")`.

## Failure messages for no match

When nothing matches, `diagnose(tree, locator) -> Diagnosis` works out why. It re-evaluates the locator step by step to find the first step that emptied the set, then looks for near misses at that step:

```rust
pub struct Diagnosis { pub emptied_at: usize, pub steps: Vec<StepTrace>, pub near: Vec<NearMiss> }
pub struct NearMiss { pub path: NodePath, pub locator: Locator, pub kind: NearMissKind, pub similarity: f32 }
#[non_exhaustive]
pub enum NearMissKind { SimilarName, OtherRole, TextOnly, Hidden, Inert, OutOfScope, StateUnknown, StateDiffers, RoleMismatch }

pub fn diagnose<R: RoleKind>(tree: &SemanticTree, locator: &Locator<R>) -> Diagnosis;
impl Diagnosis { pub fn nearest(&self) -> Option<&NearMiss>; }
impl fmt::Display for Diagnosis { /* the text below */ }
```

- Nodes that match but were excluded: hidden, inert behind a modal, or outside the scope.
- Nodes with the right role and a similar name, scored by normalised Damerau-Levenshtein similarity from the `strsim` crate, kept above 0.6 and ranked. A name that differs only in case or by being a substring is reported with the `TextMatch` that would match it.
- Nodes with the right name and a different role, which catches the unannotated iced button reporting `generic`.
- Text nodes whose content matches the name when the role search found nothing, with the annotation hint.
- Nodes that would match but for a state constraint, split into "the state differs" and "no source reports this state".
- Nodes an `into_role` step could not map, with the role they have.

These are what `assertions.md`'s "Did you mean" lists with their similarity, and `Diagnosis::nearest` is the one-line nearest match `tooling.md` records for each attempt. Against `widget-zoo`'s plain page:

```
role=button[name="Submit"] matched nothing.
Step 1 of 1 (role=button[name="Submit"]) found no nodes.
Closest:
  - window "Widget zoo" / text "Submit"
    has the text but its node is generic. Built-in iced buttons report as containers
    (iced_widget 0.14.2 button.rs:264); annotate with semantic(...).role(role::Button)
    or use iced-cube with its icedwright feature.
  - window "Widget zoo" / button "Submit form"   similarity 0.67
Excluded:
  - window "Widget zoo" / button "Submit"   inert: behind dialog "Confirm"
```

The diagnosis shows at most five near misses of each kind, and the full list goes into the trace (`tooling.md`).

## Selector strings

`Display` prints a `Locator<R>` as its canonical selector string, and `FromStr` parses one into a `Locator<AnyRole>`. The two round-trip: `l.to_string().parse::<Locator>()` equals `l.any_role()` for every locator, and printing a parsed selector gives its canonical form. `parsed.try_into_role::<R>()` recovers the role type when the last scope step is `role=R` or `as-role=R`, and otherwise returns `Error::RoleMismatch`. Traces store locators this way, recorder output and the inspector show them, the MCP server's `expect` tool accepts them, and error messages quote them. Locators are resolved where the tree is: in the harness, or in the remote client, which has the tree it received (`remote.md`); the probe cannot link this crate, because `icedwright-locator` depends on `icedwright-semantics`, which depends on the probe. Assertion reports use `to_rust_string`, because a person reading a failed Rust test wants the Rust they wrote.

```
role=button[name="Delete"]
role=dialog[name="Delete Buy milk?"] >> role=button[name="Delete"]
test-id="todo-list" >> role=listitem >> has-text="Buy milk"c >> nth=0
role=textbox >> right-of=(text="Server") >> first
role=treeitem[name="Roadmap"][expanded=false]
text="Show completed" >> as-role=checkbox
text=/^\d+ items left$/
role=menuitem[name="copy"i][include-hidden]
```

### Grammar

```ebnf
selector    = step , { ws , ">>" , ws , step } ;
step        = scope | refine | pick ;

scope       = engine , { attribute } ;
engine      = "page"
            | "role=" , role-name
            | text-engine , "=" , text
            | id-engine , "=" , string
            | "type=" , string ;
role-name   = ident ;                                       (* ARIA name or AccessKit alias, see semantics.md *)
attribute   = "[" , attr-name , [ "=" , attr-value ] , "]" ;
attr-name   = "name" | "description" | "level" | "include-hidden" | state-name ;
state-name  = ? any name in icedwright_semantics::yaml::STATE_NAMES ? ;
attr-value  = text | "true" | "false" | "mixed" | integer ;
text-engine = "text" | "label" | "placeholder" | "tooltip" ;
id-engine   = "test-id" | "id" ;

refine      = ( "has-text" | "has-not-text" ) , "=" , text
            | ( "has" | "has-not" | "and" | "or" ) , "=" , group
            | ( "right-of" | "left-of" | "above" | "below" ) , "=" , group
            | "near=" , group , [ "," , number ]
            | "visible=" , ( "true" | "false" )
            | "as-role=" , role-name ;
group       = "(" , selector , ")" ;

pick        = "first" | "last" | "nth=" , integer ;

text        = string , { text-flag } | regex | bare ;
text-flag   = "c" | "i" | "w" ;
string      = '"' , { char | escape } , '"' ;
escape      = "\\" , ( '"' | "\\" | "n" | "t" | "u{" , hex , { hex } , "}" ) ;
regex       = "/" , { regex-char | "\\/" } , "/" , { "i" | "m" | "s" | "x" } ;
bare        = ? any characters up to the next " >> " or ")" or "[" or end, trimmed ? ;
ws          = { " " } ;
```

A quoted string with no flag is the same as a bare `&str` in Rust: whole text, case-sensitive, whitespace normalised. The flags change one thing each: `c` contains, `i` ignore case, `w` preserve whitespace, so `"a  b"ciw` is a case-insensitive substring match that keeps the double space. Playwright's `s` flag is a parse error whose message says quoted strings are already exact, because accepting it would suggest the unflagged form means something else. Regex flags map to `regex::RegexBuilder` options. A bare value (`text=Sign in`) is the default match and exists so people can type selectors into the inspector; the printer always quotes. State attribute names are the YAML writer's (`semantics.md`), so `[expanded=false]` means the same in a selector, a snapshot and a `to_match_semantic` template. `[disabled]` with no value means `[disabled=true]`. A selector string is not type-checked for capabilities: `role=button[checked=true]` parses, and `has_state` is its Rust form, because run-time input cannot be typed; it never matches, and the diagnosis says buttons have no checked state.

### Parser and printer

The parser is hand-written recursive descent in `icedwright-locator/src/selector/parse.rs`, with no parser-combinator dependency. It produces a `SelectorAst` (plain data: steps, engines, attributes, text matches with their regex source), which a second, infallible-after-validation stage turns into a `Locator`. It works on byte offsets and never panics on any input, so `ParseError` points at the problem:

```rust
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{message}\n{input}\n{caret}")]
pub struct ParseError { pub input: String, pub offset: usize, pub len: usize, pub expected: Vec<&'static str>, pub message: String }
```

```
role=buton[name="Delete"]
     ^^^^^ unknown role "buton". Did you mean "button"?
```

Unknown roles and attribute names get the same `strsim` suggestions as locator failures. The printer is the `Display` impl: attributes in a fixed order (`name`, `description`, states in `STATE_NAMES` order, `level`, `include-hidden`), strings quoted with escapes, flags in the order `c`, `i`, `w`, and `nth=0` never shortened to `first`. A regex given to `TextMatch::regex` that failed to compile prints as written and fails to parse with the same message `resolve` gives, so an invalid locator never round-trips into a valid one.

### `sel!`: selectors checked at compile time

A selector written as a literal in a test is checked when the test compiles:

```rust
let delete = sel!(r#"test-id="todo-list" >> role=listitem[name="Buy milk"] >> role=button[name="Delete"]"#);
// delete: Locator<role::Button>
ui.locate(&delete).click()?;

let toggle = sel!(r#"text="Show completed" >> as-role=checkbox"#);
ui.locate(&toggle).check()?;            // compiles: Locator<role::CheckBox>
```

A proc macro cannot know how the user's crate names its dependencies, so `sel!` is two layers. The user-facing `sel!` is a declarative macro defined in `icedwright` and again in `icedwright-remote`, each passing its own `$crate` to the proc macro:

```rust
// in icedwright (and the same in icedwright-remote)
#[macro_export]
macro_rules! sel {
    ($selector:literal) => { $crate::__private::sel_impl!($crate, $selector) };
}

#[doc(hidden)]
pub mod __private {
    pub use icedwright_macros::sel_impl;
    pub use icedwright_locator::__private as locator;   // constructors sel_impl! emits calls to
}
```

`sel_impl!` is a function-like proc macro in `icedwright-macros`, the crate that already holds `#[icedwright::test]`. It emits only paths under the `$crate` it was given (`$crate::__private::locator::…`), so a test crate that depends on `icedwright` alone, or on `icedwright-remote` alone, resolves them. It shares the grammar with `FromStr` by calling the same code: `icedwright-macros` depends on `icedwright-locator` (for the selector grammar) and `icedwright-types` (for role names and the chord grammar), neither of which depends back on it, runs `selector::parse` on the literal, and so there is one parser and the two cannot disagree. On success it validates every regex with the `regex` crate, then emits the `SelectorAst` as constructor calls, so nothing is parsed at run time. The result type comes from the AST: `Locator<role::X>` when the last scope step is `role=x` or an `as-role=x` follows it, `Locator<AnyRole>` otherwise. On failure it emits `compile_error!` with the `ParseError` text, caret diagram included, spanned on the literal (stable Rust cannot point inside a string literal, so the caret in the message does that job).

The cost is that compiling `icedwright-macros` builds `icedwright-locator`, `icedwright-semantics`, the probe and `iced_core` for the host as well as the target. They are already in every test build's dependency graph, so this adds host copies, not new crates. The run-time `FromStr` stays for strings that arrive at run time: the remote protocol, traces, the recorder and the inspector's text box.

## How the engine runs

Each step is a linear scan of the current set's descendants, so a locator of k steps over n nodes costs O(k·n) plus layout sorting. Normalised and lowercased names and text contents are computed once per tree in a `TreeIndex`, which `resolve_with(&tree, &index, &locator)` takes and the harness keeps beside each snapshot, so a retrying assertion over the same frame does not redo them. `StepTrace` records how many nodes each step kept; the trace viewer shows it, and `diagnose` uses it to find the step that emptied the set.

Nothing here touches iced's runtime. The crate depends on `icedwright-semantics`, `icedwright-types` (roles, `Rect`, `Logical`), `regex`, `strsim` and `thiserror`, plus `syn` behind `codegen`, all native Rust.

## Locators in the example apps

The examples in `testing.md` show the patterns the guide teaches. Two small helpers make the `cube` example's chrome read as it looks, and keep the reusable part pure and typed:

```rust
use icedwright::prelude::*;

fn sidebar(section: &str) -> Locator<role::Link> {
    get_by_role(role::Navigation).name("Sidebar").get_by_role(role::Link).name(section)
}

fn dialog(title: &str) -> Locator<role::Dialog> {
    get_by_role(role::Dialog).name(title)
}
```

A button and a menu item can share a name; the role type tells them apart, and a context menu is reached by scoping from its trigger, which `owns` it:

```rust
#[test]
fn archiving_from_the_context_menu() -> icedwright::Result {
    let mut ui = common::harness()?;   // cube's tests/common/mod.rs, on cube::program(..)
    ui.locate(sidebar("Projects")).click()?;

    let row = get_by_role(role::TreeItem).name("Roadmap");
    ui.locate(&row).right_click()?;
    ui.locate(&row).get_by_role(role::MenuItem).name("Archive").click()?;

    expect(ui.locate(dialog("Archive Roadmap?"))).to_be_visible()?;
    ui.locate(dialog("Archive Roadmap?")).get_by_role(role::Button).name("Archive").click()?;
    ui.expect_messages().to_contain(Message::Archive(ProjectId::ROADMAP))?;
    Ok(())
}
```

Absence is an assertion with a count, not an error checked with `.is_err()`, so a row that arrives late fails instead of passing by accident. The select's open list is owned by the select, so scoping from it reaches the options, and `select_option` exists because `role::ComboBox` is `Selectable`:

```rust
let status = get_by_role(role::ComboBox).name("Status");
ui.locate(&status).click()?;
let offered = status.clone().get_by_role(role::ListOption);
expect(ui.locate(&offered)).to_have_count(3)?;
expect(ui.locate(&offered).filter_has_text(TextMatch::contains("Archived"))).to_have_count(0)?;
ui.locate(&status).select_option("Done")?;
```

And a name repeated on screen, such as `todo`'s "Delete" on every row and in the confirmation dialog, is not a hazard: while the dialog is open everything behind it is inert, so `get_by_role(role::Button).name("Delete")` resolves to the dialog's button, and before it opens the same locator fails strictly with every row's path listed, rather than clicking the first.

## Edge cases

| Situation | What the user sees |
|---|---|
| A capability the role does not have (`check()` on a button) | E0277 on the capability trait, showing its `#[diagnostic::on_unimplemented]` message, which names the capability and suggests `into_role` or the right role type |
| `into_role` on a locator or handle that already has a role | E0277 on `Untyped`, whose message says to call `.any_role()` first |
| `into_role` onto a role the node does not have | `Error::RoleMismatch` on strict resolution, with the node's path and actual role |
| A locator matches several nodes and the action needs one | `Error::Ambiguous` with every match's path, bounds and states, and suggestions |
| Nothing matches yet, and the action waits | The action retries on each new snapshot until its timeout, then reports `NotFound` with the diagnosis from the last snapshot (`actions.md`) |
| `nth(5)` on three matches | `NotFound`, with "3 nodes matched before nth=5" from the step trace |
| A name that differs only by case or extra words | `NotFound`, with a near miss suggesting `ignore_case()` or `TextMatch::contains` |
| A state constraint on a state no source reports | `NotFound`, with near misses of kind `StateUnknown` naming the nodes and the missing annotation |
| A run-time selector asking for a state the role cannot have | Parses; never matches; the diagnosis says the role has no such state |
| A layout relation whose anchor is ambiguous | Allowed: candidates are measured from the nearest anchor; the trace lists the anchors |
| A layout relation whose anchor is offscreen | The anchor has no `visible_bounds` and is dropped; the diagnosis says so |
| An invalid regex | In `sel!`, a compile error; from `TextMatch::regex`, `Error::BadPattern` on first resolve; in a run-time selector string, a `ParseError` at the regex's offset |
| A name containing `"`, `>>`, `[` or `)` | Escaped by the printer and round-trips; bare values cannot contain them |
| A selector using an AccessKit alias (`role=text_input`) | Parses to the same `Role`; prints with the ARIA name |
| A selector using Playwright's `"…"s` | `ParseError` (or, in `sel!`, a compile error) explaining that quoted strings are already exact |
| The tree changes between resolving and acting | Actions re-resolve on the snapshot they act on; this part makes no promise across snapshots |
| A virtual list row that is not rendered | `NotFound`, and the diagnosis notes the list's `set_size` and suggests iced-cube's `testing::VirtualList` |

## Tests

Unit tests in `icedwright-locator`, each over a tree built with `TreeBuilder` or read with `yaml::read` from a fixture in `tests/trees/`:

- Every query in the matching table, with a positive and a negative tree, including `get_by_text` picking the smallest node and matching across sibling text widgets, and `get_by_test_id` giving the same result for `Ids::TodoList` and `"todo-list"`.
- `into_role`: the node itself, a content-named ancestor, an ancestor whose name does not contain the text (not taken), a non-ignored node in between (not taken), and the `RoleMismatch` error and `dropped_for_role` count.
- State constraints against `Some(true)`, `Some(false)` and `None`.
- `TextMatch`: whole and contains, `ignore_case`, whitespace normalisation with tabs, newlines and no-break spaces, `preserve_whitespace`, regex with and without anchors, an invalid regex surfacing as `BadPattern`, equality of regexes, and `&str`, `String` and the quoted selector form all giving the same value.
- Hidden and inert exclusion, and `include_hidden` turning it off, on a tree with a modal dialog and an inert toolbar.
- Scoping through `owns`: a trigger in the base layer and its menu in `Layer::Overlay(1)`.
- Order across layers, de-duplication when scopes overlap, `or` ordering.
- Each layout relation with rectangles on both sides of the 0.5 px tolerance, the overlap rule, distance sorting and tie-breaking.
- Strictness: `resolve` with zero, one and two matches; the ambiguous error lists all twenty when there are twenty; the whole-name hint appears only when a contains or case-insensitive match caused the ambiguity.
- `diagnose`: the emptying step, each `NearMissKind`, the generic-button hint, the cap of five.
- `suggest`: one test per ranking rule from `tooling.md`, and for every node of a large fixture tree, the first suggestion resolves back to that node.
- `Display` and `FromStr`: a `proptest` strategy generating arbitrary `Locator`s, asserting `l.to_string().parse::<Locator>() == Ok(l.any_role())` and that `try_into_role` gives back the typed locator when the strategy chose a role type; a list of hand-written selectors asserting printing a parse gives their canonical form. CI runs it with a fixed seed from `.cargo/config.toml`'s `PROPTEST_RNG_SEED` and checked-in regression files. Fresh seeds and a `cargo fuzz` target asserting the parser never panics run only in the scheduled job (`ci-release.md`).
- `Scope`: a test implementer that records `map_locator` calls proves every provided method changes only the locator and gives the role type the table says; the harness's own test does the same for `Handle` with a fake harness.
- `sel!` against `FromStr`: for each hand-written selector, `sel!(s)` and `s.parse::<Locator>()` produce equal locators (after `any_role`), which proves the macro emits what the run-time parser builds.
- `to_rust_string`, and with `codegen`, `to_rust` compared through `prettyplease` against `insta` snapshots, including typed test ids printing their Rust path.
- Parser errors: offsets and expected sets for a table of broken selectors, the role-name suggestion and the `s`-flag message.
- Error message text: `insta` snapshots of the `Display` output for the ambiguous, not-found and role-mismatch examples, so changes to wording are reviewed.

Compile-fail tests live where `testing.md` puts all of them: each crate's `tests/compile_fail/*.rs` with its expected `.stderr`, run by that crate's single `compile_fail` test target and by one CI job on the pinned toolchain, because diagnostics change between compiler releases. Each failing case's `.stderr` is checked for the error code as well as the text, so a gated method that regressed to E0599 (and lost its message) fails the test. In `icedwright-locator/tests/compile_fail/`, one case per guarantee this file claims:

- `get_by_role(Role::Button)` (the enum) fails with E0277 and `RoleType`'s message pointing at `role::Button`.
- `.checked(true)` on `Locator<role::Button>` and on `Locator<AnyRole>`, `.expanded(..)` on `Locator<role::Link>` and `.pressed(..)` on `Locator<role::CheckBox>` `.selected(..)` on `Locator<role::Button>` and `.level(..)` on `Locator<role::Link>` each fail with E0277 and their capability's message; a pass case shows `.selected(true)` on `Locator<role::Tab>` and `.level(2)` on `Locator<role::Heading>` compiling, and `has_state(StateName::Selected, ..)` compiling on any role.
- `.into_role::<role::CheckBox>()` on `Locator<role::Button>` fails with E0277 and `Untyped`'s message; `.into_role::<AnyRole>()` fails with `RoleType`'s; `.any_role().into_role::<role::CheckBox>()` compiles (a pass case).
- `let _: Locator<role::Button> = get_by_text("x");` fails; `let _: Locator<AnyRole> = get_by_role(role::Button).any_role();` and `get_by_text("x").filter(has(get_by_role(role::Button)))` compile.
- `get_by_role(role::Button).or(get_by_role(role::Link))` fails.
- `.near_within(anchor, 80.0)` fails; `.near_within(anchor, Logical(80.0))` compiles.
- A locator built and dropped warns through `#[must_use]`, and the case denies warnings, so it fails.

In `icedwright-macros/tests/compile_fail/`, for `sel!` used through `icedwright::sel!`:

- A syntax error, an unknown role, an unknown attribute, an unknown state value, an invalid regex, Playwright's `s` flag, and a non-literal argument (`sel!(selector_string)`) each fail with the parser's message in the `.stderr`.
- `let _: Locator<role::Button> = sel!("role=checkbox");` fails; `let _: Locator<role::CheckBox> = sel!("text=\"x\" >> as-role=checkbox");` compiles.
- Pass cases: a crate that depends only on `icedwright` uses `sel!`, and a crate that depends only on `icedwright-remote` uses its `sel!`, both without naming `icedwright_locator`.

And in `icedwright/tests/compile_fail/`, owned by `actions.md` and `assertions.md` but listed here because these traits make the guarantee: `check()` on `Handle<'_, P, AnyRole>` and on `Handle<'_, P, role::Button>`, `fill()` on `Handle<'_, P, role::CheckBox>`, `select_option()` on `Handle<'_, P, role::TextBox>`, `set_value()` on `Handle<'_, P, role::ProgressIndicator>` (it has a value but no `RangeValue`), `to_be_checked()` on a button handle, `to_have_value(..)` on a `role::Link` handle, `into_role` on a typed handle, each as E0277 with the trait's message, and an unused `Handle` or `Expect`.

End-to-end tests use the example apps listed in `testing.md`, through each app's `common::harness()` helper on the entry point `testing.md` names. Each line carries, in brackets, the milestone of the latest feature it uses; `testing.md`'s table is the single list of these tags.

- `cube` [Tasks, fakes and iced-cube]: click a tree row through `testing::Tree::item([..])` and assert the tab opens; open a row's context menu and click a `MenuItem` scoped through the trigger, proving `owns` scoping in a real overlay; with the modal dialog open, click a name the background also has and assert only the dialog's button was eligible; `select_option` on the Status select.
- `todo` [Core], built with `Annotations::On`: `get_by_role(role::Button).name("Delete")` fails strictly with every row listed, and scoped to its row it passes; `right_of(get_by_text(..))` finds the input next to its label at the desktop size and `below` finds it at 360 px, where the layout wraps; `get_by_text("Show completed").into_role::<role::CheckBox>().check()` works on the annotated checkbox; the `sel!` forms of the same locators drive the same test.
- `widget-zoo` [Core]: `get_by_text` finds every built-in text on the plain page, and `get_by_role(role::Button)` on a plain iced button fails with the generic-button hint; on the annotated page the same lookup passes; `into_role::<role::CheckBox>()` on a plain iced checkbox's label fails with `RoleMismatch`, because inference reports it as text.
- `notes` [Core]: `get_by_role(role::TextBox).name("Body")` finds the annotated `text_editor`.

The selector examples on the "Selectors" reference page live in `examples/todo/tests/selectors.rs` [Core] as one test that writes each as `sel!(..)`, parses the same string with `FromStr`, and asserts both agree and round-trip; the page includes them by snippet.

## Docs

Pages from docs-site.md's navigation:

- "Finding widgets": the queries, role types and what each allows, `into_role`, text matching and the `&str` rule beside Playwright's, typed test ids, scoping, filters, strictness, `sel!`, and reading locator errors, with samples from `todo` and `cube`.
- "Coming from iced_test": `find`, `click`, `point_at` and `.is_err()` mapped to locators and expectations.
- Reference, "Locator": the API, and "Selectors": the grammar and the included examples.
- Reference, "Errors": `icedwright_locator::Error` and `ParseError`, using the `insta` snapshots of real messages.

## Interfaces

What this part provides:

- `icedwright_locator::{Locator<R>, Scope, IntoLocator<R>, TextMatch, Filter, has, has_not, has_text, has_not_text, visible}`, the `get_by_*`, `of_type` and `page` constructors with `get_by_role<R: RoleType>(role: R) -> Locator<R>` and `get_by_role_dyn(Role) -> Locator<AnyRole>`, and `Scope::into_role::<R2>()` gated by `where Self::Role: Untyped`. The `role` module, `Role`, `StateName` and `StateValue` are re-exported from `icedwright-types`; `Checked`, `TestId` and `IntoTestId` from the probe.
- `Scope`, the one trait carrying every builder, scoping, refining and picking method, with gated methods behind method-level `where` clauses; `Handle` and `RemoteHandle` implement it instead of copying the methods.
- `Display` and `FromStr` for `Locator`, with `any_role` and `try_into_role` for erasing and recovering the role type.
- `resolve` (strict, `Result<NodeId, Error>`), `resolve_all` (`Resolution`), `resolve_with` and `TreeIndex`, `query` (`Vec<NodePath>`), `Locator::{count, all, any_role, to_rust_string, to_rust}`.
- `suggest(&SemanticTree, &NodePath) -> Vec<Suggestion>`, `diagnose(&SemanticTree, &Locator<R>) -> Diagnosis`, `NearMiss`, `MatchSummary`, `ParseError`, and `icedwright_locator::Error`, the crate's one error type (`thiserror`, `#[non_exhaustive]`). Other files' `ResolveError` is this `Error`.
- In `icedwright-macros`: the `sel_impl!` proc macro, which emits paths only under the `$crate` it is given; `icedwright` and `icedwright-remote` each define the declarative `sel!` wrapper and a `#[doc(hidden)] __private` module re-exporting `sel_impl` and `icedwright_locator::__private`.
- The shape of `Handle<'h, P: TestProgram, R: RoleKind = AnyRole>`: `Scope` with `With<R2> = Handle<'h, P, R2>`, `into_locator`, `all(self) -> icedwright::Result<Vec<Locator<R>>>`, `Harness::get_by_role<R: RoleType>(&mut self, R) -> Handle<'_, P, R>`, the other `Harness::get_by_*` returning `Handle<'_, P, AnyRole>`, and `Harness::locate<R: RoleKind>(impl IntoLocator<R>) -> Handle<'_, P, R>`. `RemoteHandle<'c, R: RoleKind = AnyRole>` has the same shape.
- The rule that a bare `&str` is a whole, exact match after whitespace normalisation, which every API taking `impl Into<TextMatch>` inherits.

What this part assumes:

- `icedwright-types` provides the role types, `AnyRole`, `RoleKind`, `RoleType`, `Untyped`, the sealed capability traits `Checkable`, `Editable`, `Selectable`, `Expandable`, `RangeValue`, `Pressable`, `HasValue`, `SelectableItem` and `Leveled` with `#[diagnostic::on_unimplemented]`, `Rect` and `Logical`; the probe provides `TestId` and `IntoTestId` (`semantics.md`).
- `icedwright-semantics` provides `SemanticTree` with `descendants` following `owns`, `text_content`, `find_path`, `Node::order`, tri-state `States` and the derived `hidden`, `inert` and `offscreen`, `NodePath` with `Display`, `TreeBuilder`, `yaml::read` and `yaml::STATE_NAMES`.
- `icedwright` (`harness.md`) defines `Handle` with the shape above, `TestProgram`, and `icedwright::Error` with `From<icedwright_locator::Error>`. Actions sit in one `impl` for every `R: RoleKind`, each gated method with a method-level `where` clause on the capability in the list above, and surface this crate's `Error` unchanged inside their own; a wrong narrowing is this crate's `Error::RoleMismatch`, so the harness needs no separate wrong-role error (`actions.md`). Assertions gate role-specific matchers the same way, use `resolve_all` for counts, `resolve` for single nodes, `diagnose` for "Did you mean", `to_rust_string` for report headings, and re-export `TextMatch` (`assertions.md`).
- `tooling.md` owns the suggestion ranking; the inspector calls `suggest` and `query`, and the recorder calls `to_rust` and emits `get_by_role(role::X)` with one argument.
- The remote client resolves locators against the tree it holds, parsing run-time strings with `FromStr`; selector strings cross the wire only in the MCP `expect` tool, traces and recorder output (`remote.md`).
- `testing.md`'s example apps contain what the end-to-end tests above use, including a "Show completed" checkbox in `todo`, the `selectors.rs` test file in `todo`, and an "Archive" context-menu item with its confirmation dialog and a "Status" select with three options in `cube`; `testing.md` runs the `compile_fail` targets on the pinned toolchain, and `ci-release.md` sets the fixed proptest seed and runs the fuzz target on schedule.

## As built

- A selector, and every group inside one, starts with a scope step. A leading `first` or `has-text=..` has no Rust form and no clear meaning, so it is a `ParseError`.
- `as-role` takes attributes: `text="Show completed" >> as-role=checkbox[checked]`. Constraints added after `.into_role::<R>()` apply to the narrowed node, not to the scope step before it, which would change what the step matches. Other constraints attach to the last scope or `as-role` step, as written above.
- Strict resolution returns `Error::RoleMismatch` when an `as-role` step dropped nodes and nothing else matched; when other nodes did map, the dropped ones only count in `dropped_for_role`.
- `Error::Ambiguous` has a `whole_name: Option<Locator>` field for the "to match the whole name" hint, set when the exact-name form matches fewer nodes.
- Regexes accept a `w` flag after `i`, `m`, `s` and `x` for `preserve_whitespace`, so every `TextMatch` prints. `TextMatch::exact` exists for a case-insensitive whole match in Rust output.
- Near-miss similarity is normalised Damerau-Levenshtein, raised to the Dice share of characters when one name contains the other, so "Submit" stays close to "Submit form".
- With `codegen`, `to_rust` returns `Result<syn::Expr, syn::Error>`: it parses `to_rust_string`'s output.
- `sel!`'s proc macro calls `icedwright_locator::__private::parse`, checks `SelectorAst::regexes`, emits the `SelectorAst` as constructor calls of the public `__private` AST types, and wraps them in `__private::build::<R>(&ast)`, with `R` from `SelectorAst::result_role`.
- `get_by_text` can match an ignored generic, because a sentence built from several `text` widgets in a `row!` is found on the row, which is unnamed.
- Narrowing is `into_role`, per review.md's "During implementation" ruling; the selector step stays `as-role=`.
- `page()` and the `page` step, which `Harness::page()` needs (`assertions.md`), match window roots, which no other scope step can reach because each searches below its starting nodes. `page` maps each current match to the root of its window, so a selector starting with it is every window's root, `page[name="Settings"]` picks one by title, and later steps search inside. It takes attributes like any scope step, its result role is `window`, so `sel!("page")` is a `Locator<role::Window>`, and its Rust form is `ui.page()`, or `.locator(page())` after the first step because `Scope` has no `page` method.

## Open questions

- Should `or` allow mixing role types by returning `Locator<AnyRole>`? Recommended: no; requiring `.any_role()` on both sides keeps the result's type obvious and costs one call in a rare case.
- Should a run-time selector that asks for a state its role cannot have be a parse error? Recommended: no. The parser would have to know role capabilities, which `sel!` could then enforce at compile time, but a string from the inspector or an agent should still parse; the diagnosis explains it instead. Revisit if `sel!` users ask for it.
- Should layout relations require overlap, departing from Playwright? Recommended: yes; add `right_of_anywhere` only if someone needs it.
- Should hidden nodes be excluded from `get_by_text` as well as `get_by_role`? Playwright's `getByText` does not exclude ARIA-hidden nodes. Recommended: exclude for all queries, because the common iced case is content behind a modal, and a test that wants it says `include_hidden(true)`.
- Should `nth` accept negative indices? Recommended: no; `last()` covers the common case and keeps the printed form unambiguous.
- Should `get_by_label` fall back to the nearest text to the left of or above an unannotated input? Recommended: no. Guessing makes passing tests depend on layout; the not-found diagnosis suggests `right_of` or `below` instead.
