# Docs site

The documentation site is built with Zensical 0.1.4 from Markdown in `site/`, and every Rust sample on it is pulled at build time from a file in `examples/` that CI compiles and runs. A guide cannot show code that no longer builds, because a renamed function breaks the test before it breaks the page, and a deleted section marker fails the site build (checked: pymdownx.snippets 13.1.2 raises `SnippetMissingError` and `zensical build --strict` exits 1). Tables that mirror code, such as the roles, key names and audit rules, are written by generators in `xtask` and checked for freshness. The site also publishes `llms.txt`, `llms-full.txt` and a Markdown copy of every page for agents, which Zensical's built-in `llmstxt` plugin produces with one 30-line hook. It is hosted on GitHub Pages at `https://sam-ruff.github.io/icedwright/`, deployed from `main` by a self-hosted runner job.

But Zensical is young: it is on its 0.1 line, with frequent releases, and its config handling is still a compatibility layer over MkDocs options (`zensical/config.py`, `_PLUGIN_UNSUPPORTED_OPTIONS`). So the version is pinned exactly, the site uses only features checked below, and a scheduled job tries the newest release so a break shows up as one red job rather than a broken deploy.

This file owns the navigation. Every plan file's "Docs" section names pages from the nav table below, and the table lists every page another file needs.

## What Zensical 0.1.4 does, checked

Everything in this table was run in a scratch project (`uvx zensical new`, then `zensical build --strict --clean`), not taken from the docs.

| Need | What Zensical has | Verdict |
|---|---|---|
| Source outside `docs/` | `docs_dir` and `site_dir` in `[project]`; both must sit inside the project root and must not contain each other (`config.py` lines 632 to 668) | `docs_dir = "site"`, `site_dir = "site-build"` |
| Navigation | `nav` array in `zensical.toml`; theme features `navigation.sections`, `navigation.indexes`, `navigation.path`, `navigation.footer`, `toc.follow` | explicit `nav`, no auto-discovery |
| Admonitions | `admonition` and `pymdownx.details` | used for caveats only |
| Tabs | `pymdownx.tabbed` with `alternate_style`, linked across the page by `content.tabs.link` | used for Linux and Windows commands |
| Code annotations | `content.code.annotate`; a `// (1)!` comment in Rust source becomes a numbered marker, and the list after the block fills it | allowed, sparingly |
| Including files | `pymdownx.snippets` with `base_path`, `check_paths` and `dedent_subsections`; named sections with `// --8<-- [start:name]` and `[end:name]` | every Rust sample |
| Search | built-in client-side search, written to `search.json`, on by default | on, with `search.highlight` |
| Link checking | strict mode fails on a missing page (`invalid_links`) and a missing anchor (`invalid_link_anchors`), both on by default | internal links; lychee for the built output |
| llms.txt | built-in `llmstxt` plugin: `llms.txt`, an optional `full_output`, a Markdown file beside every HTML page, ordered `sections`, and a `preprocess` hook that edits the HTML before Markdown conversion | used, with one hook |
| Versioning | `mike` support: reads `MIKE_DOCS_VERSION`, options `alias_type`, `canonical_version`, `version_selector` (`config.py` lines 2965 to 3000) | not used before 1.0 |
| Strict mode | `zensical build --strict`; `serve --strict` is "currently unsupported" per its own help text | CI builds strict |

Two gaps showed up in the Markdown export. Code fences lose their language unless `pymdownx.highlight.pygments_lang_class = true` is set, after which the `.md` output keeps `` ```rust ``. And tab labels vanish: two tabs named Linux and Windows export as two unlabelled paragraphs. The `preprocess` hook fixes the second. It gets each page's HTML and the output path, and it turns every tab label into a bold line above its block. It runs only for the Markdown export, so the HTML pages keep their tabs.

## Where things live

```text
zensical.toml                 site config, at the repo root so snippet paths resolve from it
site/                         page sources (docs_dir)
site/hooks/llms_preprocess.py the tab-label hook, standard library only
site/coverage.toml            module-to-page map and explicit exclusions for the docs check
site/assets/                  logo, favicon, extra.css
site-tests/                   Playwright tests and the static server they use
site-build/                   output (site_dir), gitignored
upstream.toml                 state of each upstream change, read by the Status page generator
examples/                     the apps every snippet comes from
xtask/                        docs-check, gen-docs and the other repo tasks
```

`docs/plan/` is never published. With `docs_dir = "site"` Zensical does not read `docs/` at all, so there is nothing to exclude and no `exclude_docs` pattern that a later rename could break. `zensical.toml` stays at the repo root because `pymdownx.snippets.base_path` resolves against the working directory and has to reach `examples/` and `crates/`.

The config, trimmed to what matters:

```toml
[project]
site_name = "icedwright"
site_url = "https://sam-ruff.github.io/icedwright/"
site_description = "Playwright-style tests for iced 0.14 applications."
repo_url = "https://github.com/sam-ruff/icedwright"
edit_uri = "edit/main/site/"
docs_dir = "site"
site_dir = "site-build"
nav = [ ... ]   # the table below

[project.theme]
features = [
  "content.action.edit", "content.code.annotate", "content.code.copy",
  "content.tabs.link", "navigation.footer", "navigation.indexes",
  "navigation.path", "navigation.sections", "navigation.top",
  "navigation.tracking", "search.highlight", "toc.follow",
]

[project.plugins.llmstxt]
full_output = "llms-full.txt"
markdown_description = "Playwright-style tests for iced 0.14 applications."
preprocess = "site/hooks/llms_preprocess.py"

[project.plugins.llmstxt.sections]
# written by `cargo xtask gen-docs llms` from the built nav, because the plugin fails a strict
# build on a section entry with no page

[project.markdown_extensions]
admonition = {}
attr_list = {}
md_in_html = {}
toc.permalink = true
pymdownx.details = {}
pymdownx.highlight.pygments_lang_class = true
pymdownx.inlinehilite = {}
pymdownx.keys = {}
pymdownx.superfences = {}
pymdownx.tabbed.alternate_style = true
pymdownx.tabbed.combine_header_slug = true
pymdownx.snippets.base_path = ["examples", "crates"]
pymdownx.snippets.check_paths = true
pymdownx.snippets.dedent_subsections = true
```

`pymdownx.highlight.anchor_linenums` is left out too: it puts an empty link on every code line, which axe reports as serious. `site/assets/extra.css` darkens the accent so the active nav item meets 4.5:1 in both schemes, and `site/assets/extra.js` makes code blocks focusable so keyboard users can scroll them. The emoji, arithmatex, caret, mark, tilde and smartsymbols extensions that `zensical new` turns on are left out. The house style has no emojis, and smartsymbols would turn `--` in prose into a dash.

## Navigation

A new reader first wants to know what icedwright is and whether it suits their app, then one test passing, then the task in front of them, then something to look up. The nav follows that order. iced-cube's guide list (`site/src/lib/nav.ts` in that repo) is the model: short titles, one sentence each, few enough guides that each covers a whole task. The titles below are the ones the other plan files' "Docs" sections use as of round two, so no file needs a rename.

A page's file is its title in lower-case kebab form under its group's directory, so "Tasks and side effects" is `site/guides/tasks-and-side-effects.md`. The one-line description is also the page's `description` front matter.

Each entry is tagged with the roadmap.md milestone of the earliest feature the page documents (`review.md`, round three), so named tasks and the trace format are Core pages even though later milestones add sections to them. The tags are roadmap.md's headings, shortened in the table: Core; Tasks (Tasks, fakes and iced-cube); Snapshots (Visual snapshots and the matrix); Traces (Traces and studio); Audits (Audits and exploration); Remote (Remote and MCP). `site/milestones.toml` uses the full headings. The Upstream catch-up and AccessKit milestones add no pages; they change existing ones.

| Group | Page | Milestone | One line | Named by |
|---|---|---|---|---|
| Start here | Introduction (`index.md`) | Core | What icedwright is, a test in ten lines, and the `Cargo.toml` lines it needs. | this file |
| | How it works | Core | The semantic tree, the harness, the turn, virtual time and auto-waiting, in one page. | semantics.md, harness.md |
| | Your first test | Core | Test a todo app from `cargo add` to a passing run. | this file, beyond.md |
| Guides | Finding widgets | Core | Typed roles, names, labels, typed test ids, scoping, filters, strictness and locator errors. | locators.md |
| | Clicking and typing | Core | Every action, actionability, click separation, chords, layouts and IME. | actions.md |
| | Assertions | Core | `expect`, retrying, `not`, `during`, timeouts, messages and custom matchers. | assertions.md |
| | Time | Core | Timers, debounces, frames and `advance` on the virtual clock. | harness.md |
| | Annotating your app | Core | `semantic(...)`, `#[derive(TestId)]`, the probe's features and their release cost. iced-cube's feature is added in Tasks. | semantics.md, tooling.md |
| | Adopting icedwright in an existing app | Core | The production changes a test suite needs, and how small each one is. | owner, this file |
| | What the compiler checks | Core | Mistakes that do not compile, each shown with the real compiler error. | owner, this file |
| | Running in CI | Core | Headless runs and the determinism recipe; later milestones add sharding, artefacts and display tests. | ci-release.md, beyond.md, harness.md, tooling.md, testing.md |
| | Troubleshooting | Core | Clock leaks, blocking work, two probe versions; later milestones add their own rows. | harness.md, effects.md, testing.md |
| | Coming from iced_test | Core | `find`, `click`, `point_at` and `.is_err()` mapped to locators and `expect`. | locators.md, harness.md, effects.md |
| | Tasks and side effects | Core | `task_name!`, holds, failures and your own network trait; routes and system fakes are added in Tasks. | effects.md |
| | Multiple windows | Tasks | Finding, focusing and closing windows, and per-window scale factors. | harness.md, testing.md |
| | Snapshots | Snapshots | Semantic and visual snapshots, masks, fonts and `cargo icedwright review`. | snapshots.md, tooling.md |
| | Sizes, scale factors and themes | Snapshots | Window sizes, scale factors, light and dark, and the run matrix. | harness.md, beyond.md |
| | Debugging a failure | Traces | Traces, studio, the inspector and headed mode. | tooling.md |
| | Recording a test | Traces | Click through the app and get the test written for you. | tooling.md |
| | Accessibility audits | Audits | Missing names, contrast, target size and keyboard reach, checked in tests. | beyond.md |
| | Exploring and coverage | Audits | Property-based and model-based exploration, seeds, and which messages tests reached. | beyond.md |
| | Component tests | Audits | Test one widget or view on its own with `Mount`. | beyond.md |
| | Driving a running app | Remote | Attach to a real binary through the probe's remote endpoint, and its security. | remote.md |
| | Agents and MCP | Remote | Let an agent drive and inspect your app through `icedwright-mcp`. | remote.md |
| Reference | Harness | Core | `Harness`, `HarnessBuilder`, `HarnessConfig<P>`, `TestProgram`, `WindowRef`, `Handle` actions and devices. | harness.md, actions.md |
| | Locator | Core | `Locator`, `Handle`, `RoleKind`, the role types and their capability traits, scoping and filters. | locators.md, semantics.md |
| | Selectors | Core | The grammar, `sel!`, and every example parsed by a test. | locators.md |
| | Roles and states | Core | Every role type, its `Role` variant and capabilities, ARIA and AccessKit names, state names, and what inference sees. Generated. | semantics.md |
| | Expect | Core | Every matcher, the subject it applies to, and what it reads. Generated. | assertions.md |
| | Environment variables | Core | Every `ICEDWRIGHT_*` variable and its values. Generated. | harness.md, and the parts that add rows |
| | Errors | Core | Every error enum and diagnostic, with real messages. Generated. | harness.md, actions.md, assertions.md, effects.md, locators.md |
| | Compile errors | Core | Every compile-fail case, its source and the compiler's output. Generated. | this file, testing.md |
| | Tasks | Core | `task_name!` and the `SaveNote::task(future)` it generates, `TaskName`, `Fallible`, `external`, `Named`, the `control` feature, `Tasks`, `TaskRules`, `TaskInfo`; routes are added in Tasks. | effects.md |
| | Fakes | Tasks | `FakeClipboard`, `WindowRequest`, files, theme, IME, `Platform`, `fake::Calls`. | effects.md |
| | Test macro | Tasks | `#[icedwright::test]`, fixtures, `config`; Snapshots adds the matrix and its axes. | beyond.md |
| | Snapshots | Snapshots | Snapshot types and the template grammar with its state names. Partly generated. | snapshots.md, tooling.md |
| | Command line | Snapshots | `cargo icedwright` subcommands, starting with `review`. | tooling.md |
| | Trace format | Core | The `.iwtrace` layout, `Step` schema and normalisation rules; reading traces in studio is added in Traces. | tooling.md |
| | Remote protocol | Remote | Every typed request, response, notification and error code. | remote.md |
| | MCP tools | Remote | Every tool `icedwright-mcp` offers. Generated. | remote.md |
| Examples | one page per app in `examples/` | the milestone whose tests first use the app | What the app demonstrates and which guides use it. | testing.md |
| Project | Status | Core | Version, platforms, and what works before each upstream change lands. Partly generated. | ci-release.md, remote.md, roadmap.md |
| | Changelog | Core | Links to `CHANGELOG.md` on GitHub. | ci-release.md |
| | Contributing | Core | Hooks, commands, testing icedwright, display tests, and how releases happen. | testing.md, ci-release.md |

A topic smaller than a page is a section of the page that owns it: key names are a generated table in "Clicking and typing", the audit rule table is in "Accessibility audits", reading a failure is a section of "Assertions", and security of the remote endpoint is a section of "Driving a running app". A page that grows in a later milestone (Your first test gains its trace steps in Traces, for example) gains those sections in that milestone's changes.

Checked against every file's "Docs" section and roadmap.md's per-milestone page lists on this round: each page they name is in the table with the same milestone, including Core's Tasks and side effects, reference Tasks and reference Trace format.

### Only shipped milestones are built

The nav source is `site/nav.toml`, one entry per page with its group, title, file and milestone, in the order above. `site/milestones.toml` lists the milestones that have shipped, and a milestone's last change adds its name there. Before the first release nothing has shipped, so it also has a `preview` list: a previewed milestone's pages are built once their file exists, so the strict build checks them while they are written, and a missing previewed page is not an error. Every milestone whose features are built is previewed (Core through Remote and MCP, since all six were implemented before the first release), and each moves from `preview` to `shipped` when it ships. `cargo xtask gen-docs nav` writes two things from them, between markers in `zensical.toml`: the `nav` array with only shipped pages, and an `exclude_docs` block naming every page file of an unshipped milestone. Zensical then neither builds nor indexes those pages, so they appear in neither the site, the search index nor `llms.txt`.

That makes forward links impossible to ship. A shipped page that links to an unshipped one points at a file Zensical excluded, and `zensical build --strict` fails on the broken link, at every milestone. The docs check adds a clearer message for the same case (`ForwardLink { from, to, milestone }`), and also fails when a page under `site/` has no entry in `nav.toml`, because Zensical would build it and nobody could reach it. Work in progress on a later milestone's page can therefore be merged early without appearing on the site.

## Page templates

Both templates start with front matter holding `title` and `description`. The description is the one line in the nav table, and the Markdown export and search results use it.

A guide answers one task. It opens with the answer and a working sample, then explains, then lists what goes wrong:

````markdown
---
title: Time
description: Timers, debounces, frames and advance on the virtual clock.
---

A test of a half-second save debounce finishes without waiting half a real
second, because the harness runs the app on a paused tokio clock and moves it
forward only when every task is idle.

```rust
--8<-- "notes/tests/debounce.rs:advance"
```

## How the clock moves
Prose, one or two more snippets.

## Timers icedwright does not own
The caveat, with the error text the user sees.

## Related
Two or three links: the reference page and one neighbouring guide.
````

A hand-written reference page covers one public module. It opens with one sentence on what the module is for and a link to docs.rs, then has one section per public type or function, each with its signature in a code span, a sentence or two, and a snippet when the item needs one. It does not repeat rustdoc's method lists for every trait impl; docs.rs has those. It must mention, in backticks, every public item in its module, which the docs check enforces.

A generated reference page has a short hand-written introduction and a table between `<!-- generated:<name>:start -->` and `<!-- generated:<name>:end -->` markers that only the generator writes.

## Code samples come from `examples/`

Every fenced code block that is Rust is a single snippet line and nothing else:

````markdown
```rust
--8<-- "todo/tests/first_test.rs:add"
```
````

The file it names carries named sections as ordinary comments, which rustfmt leaves alone. The harness is synchronous, so a test is a plain `#[test]` returning `icedwright::Result`. `h.get_by_role(role::TextBox)` returns a `Handle<'_, P, role::TextBox>`, a `Locator` bound to the harness whose role type decides which actions exist: `fill` compiles because `TextBox: Editable`, and `check` would not. Actions take `&mut self`, so one handle can act twice. `expect` takes a handle by value and returns a `#[must_use]` expectation, so leaving off the `?` is a warning, which the workspace denies (`review.md`, "API shape" and "Idiomatic Rust and compile-time checking").

```rust
// --8<-- [start:add]
use icedwright::{Harness, chord, expect, role};

#[test]
fn adds_an_item() -> icedwright::Result {
    let mut h = Harness::new(todo::program())?;
    let mut field = h.get_by_role(role::TextBox).name("What needs doing?");
    field.fill("Buy milk")?;
    field.press(chord!(Enter))?;
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    Ok(())
}
// --8<-- [end:add]
```

An unannotated text input is named by its placeholder when it has no label (`semantics.md`), which is why `.name("What needs doing?")` finds it.

`base_path = ["examples", "crates"]` means a snippet can name a file under `examples/` or `crates/`, and the docs check narrows the second: a snippet into `crates/` must name a file under some crate's `tests/compile_fail/`. Every file under `examples/` belongs to an example package (`examples/<app>/src`, `tests` or `benches`) whose tests CI runs, so a sample on the site was compiled and run on the same commit. `dedent_subsections` strips the indentation of a section cut from inside a function body. Shell commands and TOML fragments for `Cargo.toml` may be written inline, because nothing compiles them; Rust may not. Selector strings, which locators.md's reference page shows by the dozen, live in `examples/todo/tests/selectors.rs` as a test that parses each one and checks its printed form, and the page includes them by snippet.

The examples are written to be read. A section shows one idea, includes the `use` lines a reader needs (in a separate `imports` section when the test itself is long), and has no helper the page does not explain.

## Generated reference pages

Every table on a page that mirrors data in code has one generator in `cargo xtask gen-docs`, so a page with several tables has several generators, each writing between its own markers. The docs check fails with `GeneratedOutOfDate { page }` when the committed page differs from what its generators would write. Each generator reads the table from the crate that owns it, through a public constant, or with `syn` from the source that defines it, so the page and the code cannot disagree.

| Page | Generator | Reads | Owner of the data |
|---|---|---|---|
| Roles and states (role table) | `gen-docs roles` | `Role::ALL` with each role type, ARIA and AccessKit names, capability traits and click target | semantics.md |
| Roles and states (capability table) | `gen-docs capabilities` | `Capabilities::NAMED`, with each trait's doc comment from `icedwright-types/src/role.rs` | semantics.md |
| Roles and states (state table) | `gen-docs states` | `yaml::STATE_NAMES`, with each state's doc comment from `icedwright-types/src/state.rs` | semantics.md |
| Clicking and typing (key-name table) | `gen-docs keys` | the chord grammar's modifier and key-name lists, the same ones `chord!` checks against | actions.md |
| Expect (matchers on a locator) | `gen-docs matchers` | the `matchers!` table and the `to_*` methods on `Expect`, read with `syn` from `crates/icedwright/src/expect` | assertions.md |
| Expect (matchers on the harness) | `gen-docs harness-matchers` | the `expect_*` methods on `Harness` and the matchers of the type each returns | assertions.md |
| Snapshots (template state names) | `gen-docs yaml` | `STATE_NAMES` | snapshots.md |
| Accessibility audits (rule table) | `gen-docs audit` | `Rule::ALL` and each rule's `RuleInfo` | beyond.md |
| MCP tools | `gen-docs mcp` | the insta snapshot of the `tools/list` result `icedwright-mcp`'s own test pins, since the server has no library to link | remote.md |
| Environment variables | `gen-docs env` | every `ICEDWRIGHT_*` name found with `syn` in the crates' non-test source, described in `site/env.toml`; a name in one and not the other is an error | harness.md |
| Errors (`Error`) | `gen-docs errors` | the variants of `Error` in `crates/icedwright/src/error.rs`, with their `#[error(..)]` messages and doc comments | harness.md and each error's owner |
| Errors (`HarnessError`) | `gen-docs harness-errors` | the variants of `HarnessError` in the same file | harness.md |
| Compile errors | `gen-docs compile-fail` | every `crates/*/tests/compile_fail/*.rs` and its `.stderr`, including feature subdirectories | testing.md, this file |
| `zensical.toml` nav and `exclude_docs` | `gen-docs nav` | `site/nav.toml` and `site/milestones.toml` | this file |
| `zensical.toml` llmstxt sections | `gen-docs llms` | the same, so `llms.txt` lists exactly the built pages | this file |
| Status (upstream table only; the platform table is hand-written from `ci-release.md`) | `gen-docs status` | `upstream.toml` | upstream.md, this file |

`cargo xtask gen-docs` with no argument runs them all. A generator writes only between its markers, so the page's prose stays hand-written.

## What the compiler checks

The API turns every mistake the type system can see into a compile error (`review.md`, "Idiomatic Rust and compile-time checking"). The guide "What the compiler checks" shows each one next to the error the compiler prints, so a reader learns what the message means before meeting it. Its cases, one short file each:

- Calling `check()` on a `Handle<_, _, role::Button>`, or `fill()` on anything that is not `Editable`. Gated methods carry a method-level `where R: Checkable`, so this is E0277 with the capability trait's `#[diagnostic::on_unimplemented]` message ("a `Button` handle cannot be checked; only roles that implement `Checkable` can"), which the `.stderr` shows.
- `get_by_test_id(Ids::Svae)`: a typo in a typed test id.
- `ui.tasks().resolve::<SaveNote>(42)` when `SaveNote` was declared with `task_name!(pub SaveNote: Result<Note, SaveError>)`. Core case, since named tasks and holds ship in Core.
- `sel!("role=buton")` and `chord!(Ctrl + Shfit + K)`: an unknown role and an unknown key.
- `expect(h.get_by_text("Saved")).to_be_visible();` with no `?`: the `#[must_use]` warning, shown as the error the workspace's `deny(warnings)` makes it.
- Passing a `std::time::Instant` where the harness wants its virtual `Instant`, and adding `Logical` to `Physical` pixels.
- A matrix axis value the macro does not know, a test parameter with no registered fixture, and allowing an audit rule id that does not exist.

Compile-fail cases have one home (`review.md`, round two): each crate's `tests/compile_fail/*.rs`, with the expected compiler output beside each as a `.stderr` file, run by that crate's single `compile_fail` test target. testing.md owns the layout and the table of guarantees. The guide includes a case from where it lives, for example `--8<-- "icedwright/tests/compile_fail/check_on_button.rs"` for the code and the matching `.stderr` as a `text` block. trybuild fails when the compiler's output differs from the committed `.stderr`, so the error shown on the site is the one the pinned toolchain prints today. `ci-release.md` pins that toolchain and runs every crate's target in one job.

The reference page "Compile errors" lists every case in every crate, generated from those directories, so a new case appears without anyone editing the page. The guide shows the dozen a user is most likely to meet and links the rest.

## The docs check

`cargo xtask docs-check` runs in the lint job and fails CI on any of these:

- A public module of a published crate is neither mapped to a page in `site/coverage.toml` nor listed there as an exclusion with a reason.
- A public item in a mapped module is not mentioned in backticks on its page.
- A generated page differs from what its generator would write.
- A snippet line names a file or section that does not exist, a section's `start` has no matching `end`, or a section name appears twice in one file.
- A section marker in `examples/` is not used by any page. An unused section is an example nobody reads, and it rots first.
- A Rust code block holds anything other than one snippet line. A block counts as Rust when it is tagged `rust` or `rs`, or untagged. Non-Rust blocks must say what they are (`sh`, `toml`, `text`, `yaml`).
- A page under `site/` is missing from `site/nav.toml`, or an entry points at no file.
- A shipped page links to a page of a milestone not yet in `site/milestones.toml`.
- A `zensical.toml` `nav` or `exclude_docs` block differs from what `gen-docs nav` would write.
- A crate's compile-time guarantee listed in testing.md's compile-time table has no case file in that crate's `tests/compile_fail/`.
- A page has no `description` front matter.
- An upstream `id` appears in `upstream.md` but not in `upstream.toml`, or the reverse.

Coverage is on by default. The check walks every crate whose `publish` is not `false`, from its `lib.rs` through `pub mod` declarations, and every public module it finds must be either mapped or excluded:

```toml
[[module]]
path = "icedwright_locator"
page = "reference/locator.md"

[[module]]
path = "icedwright::harness"
page = "reference/harness.md"

[[exclude]]
module = "icedwright::__private"
reason = "Used only by the code #[icedwright::test] generates."

[[exempt]]
item = "icedwright::harness::Harness::from_parts"
reason = "For component tests; documented on the Component tests guide."
```

An exclusion or an exemption needs a reason, and the check prints every one on each run so they stay visible.

The check parses Rust with `syn` (full features) rather than rustdoc JSON, which needs a nightly toolchain the runners do not install. From each module it collects `pub` functions, structs, enums, traits, type aliases, constants, `#[macro_export]` macros, named `pub use` re-exports and `pub` methods in inherent `impl` blocks of public types (as `Type::method`). Items under `#[doc(hidden)]` are skipped. A glob re-export (`pub use foo::*`) in a public module is an error, because the check cannot see what it exports.

```rust
pub trait Tree {
    fn read(&self, path: &Path) -> io::Result<String>;
    fn walk(&self, root: &Path) -> io::Result<Vec<PathBuf>>;
}

pub trait Generator {
    fn name(&self) -> &'static str;
    fn page(&self) -> &Path;
    fn render(&self) -> String;
}

pub struct DocsCheck<'a> {
    tree: &'a dyn Tree,
    generators: &'a [&'a dyn Generator],
    config: CoverageConfig,
}

impl<'a> DocsCheck<'a> {
    pub fn new(tree: &'a dyn Tree, generators: &'a [&'a dyn Generator], config: CoverageConfig) -> Self;
    pub fn run(&self) -> Report;
}

pub struct Report {
    pub problems: Vec<Problem>,
    pub exclusions: Vec<Exclusion>,
}

pub enum Problem {
    UnmappedModule { module: String },
    Unmentioned { item: String, page: PathBuf },
    GeneratedOutOfDate { page: PathBuf, generator: &'static str },
    MissingSnippet { page: PathBuf, line: usize, target: String },
    UnbalancedMarker { file: PathBuf, section: String },
    DuplicateMarker { file: PathBuf, section: String },
    UnusedMarker { file: PathBuf, section: String },
    InlineRust { page: PathBuf, line: usize },
    NotInNav { page: PathBuf },
    ForwardLink { from: PathBuf, to: PathBuf, milestone: String },
    UncoveredGuarantee { crate_name: String, row: String },
    NavTargetMissing { entry: String },
    MissingDescription { page: PathBuf },
    GlobReExport { module: String },
    UpstreamMismatch { id: String, missing_from: PathBuf },
}
```

The production `Tree` reads the disk and the production generators read the crates' tables. Tests pass an in-memory tree and stub generators. A failure prints one line per problem with the file and line, and what to do:

```text
error: module icedwright::fakes is public but site/coverage.toml neither maps nor excludes it
error: `Locator::nth` is public in icedwright_locator but site/reference/locator.md never mentions it
error: site/reference/roles-and-states.md is out of date; run `cargo xtask gen-docs roles`
error: site/guides/time.md:14 includes notes/tests/debounce.rs:advance, but that file has no section `advance`
```

## Writing docs as features land

A feature is not merged until its docs are. The change that adds a public module or item also maps it and mentions it (the check fails otherwise), the change that adds a row to a generated table reruns `gen-docs` (the check fails otherwise), and a change in behaviour a user can see also changes the guide that describes it, with the snippet that shows it in an example app. Reviewers check that last part; no tool can. `roadmap.md` lists the pages per milestone, so a milestone is not done while one of its pages is missing.

Each milestone also updates the Status page. That page is where caveats go first.

## The Status page and upstream changes

`site/status.md` is short: the version the site describes, a platform table, and a table of what works before each upstream iced or iced-cube change lands. That last table must agree with `upstream.md`, which lists every change icedwright asks for and the behaviour before and after it.

The plan file is prose and is not published, so the data lives once in `upstream.toml` at the repo root, one entry per change, with the same `id` upstream.md gives it and roadmap.md cites:

```toml
[[change]]
id = "clock"
title = "A replaceable clock behind iced_core::time::now()"
upstream = ""                 # the iced issue or PR link, once one exists
state = "proposed"            # proposed | open | merged | released
before = "Double and triple clicks on widgets that count clicks with iced's own clock are refused with an error. Tooltips with a delay fail hover; tooltips without one work."
after = "Multi-clicks and tooltip delays follow the virtual clock."
```

upstream.md keeps the reasoning; `upstream.toml` keeps the state and the two user-facing sentences. `cargo xtask gen-docs status` renders the table between its markers in `site/status.md`, and the docs check fails if the committed table is stale or if the ids in the two files differ. Changing a change's state is a one-line edit plus the generator, so the site and the plan cannot disagree.

## Markdown for agents

The `llmstxt` plugin writes `llms.txt` (an index grouped by the `sections` above), `llms-full.txt` (every page in order) and `index.md` beside every `index.html`, so the Markdown for `/guides/time/` is at `/guides/time/index.md`. Links inside the export are absolute URLs on `site_url`. Admonitions become GitHub-style `> [!NOTE]` quotes, which agents read well. The Introduction keeps one sentence linking `llms.txt` and `llms-full.txt`, as iced-cube's does.

The hook, `site/hooks/llms_preprocess.py`, is one function, `preprocess(html, output) -> str`, using only `re` from the standard library, because it runs inside Zensical's own Python. Ruff checks it in the lint job and in the pre-commit hook when a `.py` file is staged.

## Prose style

Pages follow the doc-writing house style. In short: the first sentence answers the page's question with a specific fact; sentences average about 20 words with real spread; `is` and `has` over `provides` and `serves as`; caveats in the top third after "but"; no closing summary; UK English; no emojis, em dashes or en dashes; sentence-case headings. Second person for the reader ("your app", "you get"). One term per concept, and the terms are the API's own: a `Locator` is the pure description, a `Handle` is a locator bound to a harness, and a selector is only the string syntax a locator prints as and parses from.

The iced-cube README is the benchmark for length. Its introduction is one paragraph, one command, one code block and three short sections. A page that runs past about 600 words is usually two pages.

Pages never name a particular application that uses icedwright. Every sample comes from `examples/`.

## Draft landing page

This is the text of `site/index.md`, less the front matter.

> icedwright tests iced 0.14 applications the way Playwright tests web pages. A test finds the Save button by its role and name, clicks it once it is visible and enabled, and waits for "Saved" to appear, while the app's tasks run on a virtual clock. The example notes app saves after half a second without typing, and its test checks that save without waiting half a second.
>
> ```rust
> --8<-- "notes/tests/autosave.rs:landing"
> ```
>
> Tests are plain `#[test]` functions. `h.get_by_role(role::Button).name("Save")` gives a handle on a widget in the running app, and its role decides at compile time what you can do with it: a button can be clicked, not filled. Each action blocks until it is done, and `expect` retries in virtual time. Test ids are an enum your app derives with `#[derive(TestId)]`, so a misspelt id does not compile.
>
> icedwright is early. It runs on iced 0.14 only, it is tested on Linux first, and the API will change before 1.0. iced reports little about its own widgets, so a plain iced button has no button role until you annotate it with one line, and a few behaviours wait on changes to iced itself. The [Status](status.md) page says what works today.
>
> ## Install
>
> ```toml
> [dependencies]
> icedwright-probe = "0.1"
>
> [dev-dependencies]
> icedwright = "0.0"
> icedwright-probe = { version = "0.1", features = ["semantics"] }
> ```
>
> The probe goes in your app for its annotations, and without features it is a pass-through. Turning on `semantics` only in dev-dependencies keeps the annotations out of release builds. If you only use the widgets icedwright can infer, `cargo add --dev icedwright` is enough.
>
> ## What it adds to iced_test
>
> `iced_test` finds widgets by exact text or id and leaves you to feed messages back into `update` by hand. icedwright runs the whole program (`update`, tasks, subscriptions and redraws) and gives widgets a role and a name, inferred from what iced already reports or set with a one-line annotation where it reports too little.
>
> | | iced_test 0.14 | icedwright |
> |---|---|---|
> | Find a widget | text, `widget::Id`, point or closure | role, name, label, placeholder, tooltip, test id, scoped and filtered |
> | Tasks | not run by the simulator | run on the harness's executor, and named tasks held, failed or reordered on request |
> | Time | real | virtual, moved forward only when the app is idle |
> | Assertions | one look at one frame | retried until they pass or time runs out |
> | When a test fails | an error | what was expected, what was found, and the nearest match |
>
> ## Where to go next
>
> [How it works](how-it-works.md) explains the semantic tree and the virtual clock in one page. [Your first test](first-test.md) goes from `cargo add` to a passing test. [Adopting icedwright in an existing app](guides/adopting-icedwright-in-an-existing-app.md) lists the small changes a real app needs. For AI agents, the documentation is also plain Markdown, indexed at [llms.txt](llms.txt) with everything in one file at [llms-full.txt](llms-full.txt).

## First guide outline

"Your first test" uses only what the first milestone ships: semantics, locators, the harness with virtual time, actions, `expect`, and trace recording as far as the path in a failure report. No studio or macro. It uses `examples/todo`, which has plain iced widgets and no annotations, because that is where a new user starts. Each step below is a heading on the page with one snippet and two or three sentences.

- Add the crate. `cargo add --dev icedwright`, and why iced must be pinned to 0.14.
- Look at the app. The todo app's `program()` and `view`, shown from `examples/todo/src/lib.rs`, with one sentence on why the app is a library crate with a `program` function (its tests build the program without running it).
- Write the test. A plain `#[test]`, `Harness::new(todo::program())`, a `Handle` from `h.get_by_role(role::TextBox).name(...)`, `fill`, `press(chord!(Enter))` and one `expect(...)?`. Each call blocks until it is done; `fill` waited for the field to be visible, enabled and still; `expect` retried in virtual time until the item appeared. Two sentences on the types: `fill` exists because a text box is `Editable`, and `chord!` checks the key name while compiling. A text input is the one control iced 0.14 reports well enough to find with no annotation, which is why the guide starts there.
- Forget the `?`. One sentence and the compiler's warning, included from `icedwright/tests/compile_fail/expect_without_question_mark.stderr`: an expectation that is not used does nothing, and the workspace turns the warning into an error.
- Run it. `cargo test`, and the actual output.
- Make it fail on purpose. Expect "Buy bread" instead and show the real failure report: what was expected, what was found, the nearest match ("Buy milk") and the path of the trace file, since trace recording ships in Core. The guide stops at the report; the Traces milestone, which ships studio, adds a step for opening that trace.
- Buttons need a role. A plain iced 0.14 `button` has no button role until it is annotated: it reports itself as a plain container (`iced_widget-0.14.2/src/button.rs:264`), so `h.get_by_role(role::Button).name("Delete")` finds nothing and the error says why. The step shows the one-line swap to `icedwright_probe::widget::button(...)`, the probe's `semantics` feature in dev-dependencies, and the test that then clicks Delete. It sits in the first guide because it is the first thing a user trips on.
- Next steps. Links to Finding widgets, What the compiler checks, Adopting icedwright in an existing app and Time.

## Adoption guide outline

"Adopting icedwright in an existing app" is for someone with a working iced 0.14 app and no tests, and says plainly that each step changes production code, which is the app owner's call. It is generic: every sample comes from `examples/notes`, which is shaped like a typical networked desktop app.

- What you can test with no changes. Text inputs, text and scrollables are inferred, so some tests work against the app as it is. A short list of what inference sees, linking "What iced widgets report".
- Expose the program. Split `main` into a `program(deps)` function returning the iced builder and a `run` that calls `.run()` on it, so tests can build the app with their own dependencies. This is the one structural change, and it is a few lines.
- Put the network behind your own trait. If the app calls a server, give the call sites a trait the app takes through `program(deps)`, and pass a fake from tests. icedwright holds and fails tasks, but it does not stop a real HTTP call inside one; your trait does. Links "Mocks, fakes and named tasks".
- Add the probe. `icedwright-probe` as a normal dependency, `semantics` in dev-dependencies, and what each feature adds to a release build (nothing without features).
- Annotate what inference misses. Buttons, checkboxes, sliders and custom widgets: `icedwright_probe::widget::button(...)`, `semantic(...)` with a role and name, or iced-cube's `icedwright` feature.
- Add test ids where names repeat. `#[derive(TestId)] enum Ids { Save, Search }` in the app, `.test_id(Ids::Save)` in the view and `get_by_test_id(Ids::Save)` in tests, so the view and the tests share one spelling the compiler checks; plain strings for ids built at run time; and when a scoped locator is better than either.
- Name the tasks a test needs to control. The app declares `task_name!(pub SaveNote: Result<Note, SaveError>)` next to the code that saves, and starts the task with `SaveNote::task(future)`, the one way to start a named task; the name's string comes from `module_path!()` and the identifier, so two names never clash. A test's `ui.tasks().resolve::<SaveNote>(value)` only accepts a value the app could really have received, and `fail::<SaveNote>(error)` only its error type.
- Keep time out of the app. Read time from redraw instants or a clock passed in; `Instant::now()` in app code cannot be intercepted. Recommend clippy's `disallowed-methods` in the app.
- What you end up with. A table of each change, the file it touches and its cost in a release build.

## Hosting and deploy

GitHub Pages, from the `site` job's output, as iced-cube does it. The `site` job uploads `site-build/` with `actions/upload-pages-artifact` on pushes to `main`, and a `pages` job on `[self-hosted, sophie]` deploys it with `actions/deploy-pages` once every gating job has passed. Pull requests build and test the site but never deploy it. There is no preview deploy per pull request; the Playwright report and the built site are uploaded as artefacts instead. `ci-release.md` has the jobs.

Docs are built from `main`, not from release tags. While icedwright is on 0.0.x every releasing commit on `main` cuts a release within the same pipeline, so `main` and the latest release differ by at most the commits that release nothing (`docs`, `test`, `ci`).

## How the site is tested

The `site` job runs, in order:

- `cargo xtask docs-check`, which includes the generated-page freshness check.
- `uvx zensical@0.1.4 build --strict --clean`, which fails on a missing snippet, a broken internal link or a missing anchor.
- lychee in offline mode over `site-build/`, which checks every link and asset in the HTML and the Markdown export, including links the strict build does not see, such as `llms.txt` entries and `extra.css` references. External links are checked by the scheduled job, because a third-party site being down would otherwise fail unrelated pull requests.
- Playwright in `site-tests/`, against `site-build/` served under `/icedwright/` by a 40-line Node static server, in two projects: desktop at 1440 by 900 and Pixel 7. Retries are 0.

The Playwright tests:

- Every page in `nav` loads with status 200, has one `h1`, and its title matches the nav entry.
- On a phone, the nav drawer opens from the header button and reaches every group; on desktop the sidebar shows all groups.
- At 360 and 390 CSS pixels wide, no page scrolls sideways (`document.documentElement.scrollWidth <= innerWidth`), and long code blocks and wide tables scroll inside themselves.
- The first code block on "Your first test" contains the exact text of the `add` section of `examples/todo/tests/first_test.rs`, read from disk by the test, so the include is proven end to end.
- Search for `get_by_role` returns "Finding widgets" first.
- "What the compiler checks" shows, for each case, a code block whose text equals the case's `.rs` file and a `text` block whose text equals its `.stderr` file, both read from disk by the test.
- The theme toggle switches between light and dark and the code block background changes with it.
- `llms.txt` links every page in `nav`; each linked `.md` file (rewritten from the production URL to the local server) returns 200, starts with `# `, contains no HTML tags, and keeps `` ```rust `` fences.
- Tab labels survive the Markdown export: "Running in CI" has Linux and Windows tabs, and its `.md` contains both labels.
- `@axe-core/playwright` reports no serious or critical violations on the Introduction and one guide, in both themes.

Each test waits on a condition (an element visible, a response finished) through Playwright's own auto-waiting, never a fixed delay.

## Tests

Unit tests for `xtask`, each against an in-memory `Tree` and stub generators:

- A published crate with a public module that `coverage.toml` neither maps nor excludes reports `UnmappedModule`; adding an `[[exclude]]` with a reason clears it and lists it in `Report::exclusions`; an exclusion with an empty reason is a config error.
- A crate with `publish = false` is not walked.
- A module with three public functions and a page mentioning two reports `Unmentioned` for the third, naming the page.
- A `pub fn` inside a private module, a `#[doc(hidden)]` item and a `pub(crate)` item are not collected.
- `pub use inner::Thing` makes `Thing` an item of the re-exporting module; `pub use inner::*` reports `GlobReExport`.
- A method in `impl Locator` is collected as `Locator::nth`; a method in `impl Trait for Locator` is not.
- A stub generator whose output differs from the text between its markers reports `GeneratedOutOfDate`; running it rewrites only the text between the markers, byte for byte elsewhere; a page with missing or doubled markers is an error naming the generator.
- Each real generator, on a fixed two-row input, writes the expected table (insta snapshot), so a format change is reviewed.
- A snippet naming a missing file, a missing section, a section with no `end`, and a section declared twice each give their own problem with the right line.
- A section no page uses gives `UnusedMarker`; the same section used by one page gives nothing.
- A `rust` block, an `rs` block and an untagged block, each with a snippet line plus one extra line, give `InlineRust`; a `sh` block with commands gives nothing.
- A page missing from `nav.toml`, an entry with no file, and a page with no `description` each report.
- With `milestones.toml` listing Core only, `gen-docs nav` writes a `nav` with only Core pages and an `exclude_docs` naming every other page; a Core page linking to a Tasks page gives `ForwardLink`; adding Tasks to `milestones.toml` clears it.
- A compile-time table row for a crate with no matching file in its `tests/compile_fail/` gives `UncoveredGuarantee`.
- An `id` in `upstream.md` with no `upstream.toml` entry, and the reverse, each give `UpstreamMismatch`.
- Paths in the report use forward slashes on Windows too, so the output is the same on both platforms.

End-to-end tests are the `site` job above. The example apps it needs:

- `examples/todo`: plain iced, no annotations. Its text input has the placeholder "What needs doing?". `tests/first_test.rs` holds the `add` and `fail` sections. The `fail` section is a passing test that takes the error from a failing `expect` and checks its text with `insta`; the page includes the `.snap` file as the output, so the failure report on the page cannot drift. `tests/selectors.rs` holds the selector examples.
- `examples/notes`: `tests/autosave.rs` holds the `landing` section (find the annotated Save button by role, type, expect "Saved" after the debounce), `tests/buttons.rs` holds the `probe-button` section for the first guide's last step, and its `src/` holds the `program` split, the network trait, the fake, the `#[derive(TestId)]` enum and (from Tasks) the `task_name!` declarations that the adoption guide shows.
- No example package for compile-fail cases: they live in each crate's `tests/compile_fail/`, and every case the guide shows exists there, as testing.md's table requires.

The example catalogue belongs to `testing.md`; this file only needs those contents.

## Docs

This part produces the site skeleton (`zensical.toml`, nav, theme, hook), the Introduction, How it works, Your first test, Adopting icedwright in an existing app, What the compiler checks, the Compile errors reference, Status and Contributing's docs section. The Changelog nav entry links to `CHANGELOG.md` on GitHub rather than copying it, because `base_path` deliberately reaches only `examples/` and `crates/`.

## Interfaces

- Every plan file's "Docs" section names only pages in the nav table above.
- testing.md: compile-fail cases live in each crate's `tests/compile_fail/*.rs` with `.stderr`, one `compile_fail` target per crate, and each row of its compile-time table names its case file, which the docs check verifies. Every owner of a compile-time check (role capabilities in semantics.md, actions.md and assertions.md, `TestId` in semantics.md, `task_name!` in effects.md, `sel!` and `chord!` in locators.md and actions.md, units in harness.md, matrix axes and fixtures in beyond.md, audit rule ids in beyond.md) adds its case there.
- roadmap.md: its milestone names are the tags in the nav table, and each milestone's page list matches the table.
- `testing.md` owns `examples/`. Each example app is a package with `publish = false`, its tests run in CI, and it contains what the "Tests" section above needs.
- Every published crate keeps its public API in named modules without glob re-exports; each new public module is mapped or excluded in `site/coverage.toml` in the change that adds it.
- Each generated page's data is a public constant or function in the owning crate: `Role::ALL`, `yaml::STATE_NAMES`, the inference contract expectations, the chord parser's key table, `MATCHERS`, `Rule::ALL`, the MCP tool definitions, `icedwright::env::VARS` and the error enums.
- `semantics.md`: a plain iced `button` is not inferred as a button, and `icedwright_probe::widget::button(...)` is the drop-in; the first guide teaches both.
- `harness.md`, `locators.md`, `actions.md`, `assertions.md`: the synchronous API, `icedwright::Result<T = ()>`, `Locator` and `Handle<'h, P, R>` with role types from `icedwright::role`, actions on `&mut self`, `chord!`, and `expect(handle)` taking the handle by value and returning a `#[must_use]` expectation. Every snippet in the guides uses those names.
- `upstream.md`: gives each change a stable `id`, mirrored in `upstream.toml`.
- `roadmap.md`: each milestone lists its pages by nav title; the first milestone ships "Your first test" without the trace step; the milestone that lands an upstream change updates its `state`.
- `ci-release.md` runs the `site` job on every pull request and deploys from `main`.
- `xtask` (README, "Crates") holds `docs-check` and `gen-docs` beside the determinism and release helpers.

## Open questions

- Versioned docs. Zensical supports mike, but mike deploys by pushing to a `gh-pages` branch, which replaces the Pages artefact deploy and needs `contents: write` on the deploy job. Recommended: no versions before 1.0, with the Status page naming the version the site describes; switch to mike with a `latest` alias at 1.0.
- A reference generated from rustdoc. It would remove the mention check but needs nightly and gives pages that read like rustdoc. Recommended: hand-written module pages with the mention check, generators for the tables, and docs.rs for the exhaustive listing.
- Hook in Python or a Rust post-build step. A Rust step would rewrite `site-build/**/index.md` after the build, but then `llms-full.txt` would need regenerating too. Recommended: the Python hook, since Zensical calls it before writing either file.
- Pull request previews. A preview deploy per pull request needs somewhere other than Pages to put it. Recommended: none; the Playwright report and the built site go up as artefacts.
- The size of the nav. About forty-five pages is a lot for a pre-1.0 library, but each was asked for by a part that ships it. Recommended: keep the list, and add each page only in the milestone that ships its feature, so the live site grows with the library.
