import assert from "node:assert/strict";
import { test } from "node:test";
import { checkSource } from "./check-ignores.mjs";

test("an ignore with no reason fails", () => {
  const problems = checkSource("a.rs", "#[test]\n#[ignore]\nfn a() {}\n");
  assert.equal(problems.length, 1);
  assert.match(problems[0], /^a\.rs:2: #\[ignore\] has no reason/);
});

test("an ignore with another reason fails", () => {
  const problems = checkSource("a.rs", '#[test]\n#[ignore = "slow"]\nfn a() {}\n');
  assert.equal(problems.length, 1);
  assert.match(problems[0], /has the reason "slow"/);
});

test("a display reason passes", () => {
  assert.deepEqual(checkSource("a.rs", '#[test]\n#[ignore = "display: opens a window"]\nfn a() {}\n'), []);
});

test("an ignore inside cfg_attr is checked too", () => {
  assert.equal(checkSource("a.rs", '#[cfg_attr(windows, ignore = "flaky")]\nfn a() {}\n').length, 1);
  assert.deepEqual(checkSource("a.rs", '#[cfg_attr(unix, ignore = "display: needs weston")]\nfn a() {}\n'), []);
});

test("an ignore written into generated code is checked through its escaped quotes", () => {
  assert.deepEqual(checkSource("a.rs", 'let s = "#[ignore = \\"display: starts the app\\"]";\n'), []);
  const problems = checkSource("a.rs", 'let s = "#[ignore = \\"slow\\"]";\n');
  assert.equal(problems.length, 1);
  assert.match(problems[0], /has the reason "slow"/);
});

test("the word ignore elsewhere is not an attribute", () => {
  assert.deepEqual(checkSource("a.rs", 'let ignore = 1;\n// #ignore this\nlet s = "ignore";\n'), []);
});
