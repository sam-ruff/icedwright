---
title: Selectors
description: The grammar, sel!, and every example parsed by a test.
---

# Selectors

A selector is the string form of a `Locator`: `role=button[name="Delete"]` is `get_by_role(role::Button).name("Delete")`. Every locator prints as one, and every selector parses back into the same locator, so traces, error messages, the inspector, the recorder and the remote protocol all speak it. In Rust, write selectors with `sel!`, which checks the string when the test compiles; parse strings that arrive at run time with `str::parse::<Locator>()`.

## Every form, tested

Each line below is a selector next to the builder calls it equals. A test in `examples/todo` parses each string, checks it equals both the `sel!` form and the builder form, prints it and parses the print again, and checks all three find the same nodes in the running app:

```rust
--8<-- "todo/tests/selectors.rs:selectors"
```

## Grammar

```text
selector    = step { " >> " step }
step        = scope | refine | pick

scope       = engine { attribute }
engine      = "page"
            | "role=" role-name
            | ("text" | "label" | "placeholder" | "tooltip") "=" text
            | ("test-id" | "id") "=" string
            | "type=" string
attribute   = "[" attr-name [ "=" attr-value ] "]"
attr-name   = "name" | "description" | "level" | "include-hidden" | state-name
attr-value  = text | "true" | "false" | "mixed" | integer

refine      = ("has-text" | "has-not-text") "=" text
            | ("has" | "has-not" | "and" | "or") "=" group
            | ("right-of" | "left-of" | "above" | "below") "=" group
            | "near=" group [ "," number ]
            | "visible=" ("true" | "false")
            | "as-role=" role-name { attribute }
group       = "(" selector ")"

pick        = "first" | "last" | "nth=" integer

text        = string { "c" | "i" | "w" } | regex | bare
regex       = "/" source "/" { "i" | "m" | "s" | "x" | "w" }
```

A selector, and every group inside one, starts with a scope step, so `first` or `has-text=..` on its own is a parse error. Role names are the selector names in [Roles and states](roles-and-states.md), and AccessKit names are accepted as aliases. State attributes use the same names as YAML snapshots, so `[expanded=false]` means the same in a selector, a snapshot and a template, and `[disabled]` with no value means `[disabled=true]`. Constraints after `as-role=` apply to the narrowed node. `page` is the root of each current match's window, so a selector starting with it is the window roots, and `page[name="Settings"]` is the window titled Settings.

A quoted string with no flag is the same as a bare `&str` in Rust: the whole text, case-sensitive, whitespace normalised. Each flag changes one thing: `c` is contains, `i` ignores case, `w` preserves whitespace. Playwright's `s` flag is refused, because quoted strings are already exact. A bare value (`text=Sign in`, `[name=Delete]`) is accepted so people can type selectors into the inspector; it ends at `>>`, a bracket or `)`, and the printer always quotes. Regexes match anywhere unless anchored, and take `w` as quoted strings do.

The printer writes attributes in a fixed order (`name`, `description`, states, `level`, `include-hidden`), flags in the order `c`, `i`, `w`, and never shortens `nth=0` to `first`. A selector is not type-checked for capabilities at run time: `role=button[checked=true]` parses and never matches, and the diagnosis says buttons have no checked state.

## `sel!`

`sel!("..")` parses the literal while compiling, checks every regex, and expands to builder calls, so nothing is parsed when the test runs. Its type follows the last scope step: `Locator<role::Button>` for `role=button`, `Locator<role::CheckBox>` after `as-role=checkbox`, `Locator<role::Window>` for `page`, `Locator<AnyRole>` otherwise. A mistake is a compile error with a caret under the problem:

```text
--8<-- "icedwright-macros/tests/compile_fail/sel_unknown_role.stderr"
```

A run-time string goes through `FromStr` and comes back as `Locator<AnyRole>`; `try_into_role` recovers the role type. Both forms drive the app the same way:

```rust
--8<-- "todo/tests/selectors.rs:parsed"
```

## The parser

The `icedwright_locator::selector` module holds the one parser that both `sel!` and `FromStr` call. `parse(input)` returns a `SelectorAst` or a `ParseError`, which carries the input, the byte `offset` and `len` of the problem, what was `expected` there and a message, and prints with a caret line. Unknown roles and attribute names get a "Did you mean" suggestion.

`SelectorAst` is plain data: its `steps` are `AstStep` values (a scope with an `AstEngine` and `AstAttribute` constraints, a has-text, has, and, or, a layout `AstRelation`, visible, as-role, or a pick). Text values are `AstText`, holding an `AstTextKind` (`Whole`, `Contains` or `Regex`), the literal or regex source, and its flags. `SelectorAst::result_role()` gives the role of the result, which is how `sel!` picks its type, and `SelectorAst::regexes()` lists every regex for checking. The AST is public for tools; tests use `sel!` and `Locator`.
