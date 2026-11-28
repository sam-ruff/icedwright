import assert from "node:assert/strict";
import { test } from "node:test";
import { listProblems, publishable } from "./publishable.mjs";

test("lists members whose publish is not false, sorted", () => {
  const packages = [
    { id: "b", name: "icedwright-types", publish: null },
    { id: "a", name: "icedwright", publish: null },
    { id: "c", name: "examples-todo", publish: [] },
    { id: "d", name: "serde", publish: null },
  ];
  assert.deepEqual(publishable({ packages, workspace_members: ["a", "b", "c"] }), ["icedwright", "icedwright-types"]);
});

test("a package needs both licence files and nothing private", () => {
  assert.deepEqual(listProblems("x", ["Cargo.toml", "LICENSE-MIT", "LICENSE-APACHE", "src/lib.rs"]), []);
  assert.deepEqual(listProblems("x", ["Cargo.toml", "LICENSE-MIT"]), ["x: the package lacks LICENSE-APACHE"]);
  assert.deepEqual(listProblems("x", ["LICENSE-MIT", "LICENSE-APACHE", "PRIVATE.md", "docs/plan/a.md", "examples/todo/src/lib.rs"]), [
    "x: the package must not contain PRIVATE.md",
    "x: the package must not contain docs/plan/a.md",
    "x: the package must not contain examples/todo/src/lib.rs",
  ]);
});
