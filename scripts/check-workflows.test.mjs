import assert from "node:assert/strict";
import { test } from "node:test";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { GUARD, checkDirectory, checkWorkflow } from "./check-workflows.mjs";
import { parseYaml } from "./lib/yaml.mjs";

const SHA = "3d3c42e5aac5ba805825da76410c181273ba90b1";

function workflow({ on = "push:\n    branches: [main]", runsOn = "[self-hosted, sophie]", uses = `actions/checkout@${SHA} # v7.0.1`, guard = "" } = {}) {
  return `name: CI
on:
  ${on}
permissions:
  contents: read
jobs:
  test:
    name: Test
${guard ? `    if: ${guard}\n` : ""}    runs-on: ${runsOn}
    steps:
      - uses: ${uses}
        with:
          persist-credentials: false
      - name: Test
        run: |
          cargo test # not a YAML comment
          echo done
`;
}

const check = (text, files = {}) => checkWorkflow("ci.yml", text, (path) => files[path] ?? null);

test("a self-hosted, pinned, push-only workflow passes", () => {
  assert.deepEqual(check(workflow()), []);
  assert.deepEqual(check(workflow({ runsOn: "[self-hosted, Windows, X64]" })), []);
});

test("a hosted runs-on fails naming the job", () => {
  const problems = check(workflow({ runsOn: "ubuntu-latest" }));
  assert.equal(problems.length, 1);
  assert.match(problems[0], /^ci\.yml: job test: runs-on must be a literal list/);
  assert.match(check(workflow({ runsOn: "[self-hosted, ubuntu-24.04]" }))[0], /GitHub-hosted/);
});

test("a runs-on expression fails", () => {
  assert.match(check(workflow({ runsOn: "${{ matrix.os }}" }))[0], /job test: runs-on must be a literal list/);
  assert.match(check(workflow({ runsOn: "[self-hosted, '${{ matrix.label }}']" }))[0], /job test: runs-on must not use expressions/);
});

test("a tag-pinned action fails", () => {
  const problems = check(workflow({ uses: "actions/checkout@v7" }));
  assert.equal(problems.length, 1);
  assert.match(problems[0], /job test step 1: actions\/checkout@v7 must be pinned to a full commit SHA/);
});

test("a pull-request job without the guard fails, and passes with it", () => {
  const on = "pull_request:\n  push:\n    branches: [main]";
  assert.match(check(workflow({ on }))[0], /job test: a pull request can start it/);
  assert.deepEqual(check(workflow({ on, guard: GUARD })), []);
  assert.deepEqual(check(workflow({ on, guard: "github.event_name == 'push' && github.ref == 'refs/heads/main'" })), []);
});

test("a guard that another condition can bypass fails", () => {
  const on = "pull_request:\n  push:\n    branches: [main]";
  for (const guard of [
    `always() || ${GUARD}`,
    `${GUARD} || always()`,
    `(${GUARD}) || github.actor == 'me'`,
    `(${GUARD}) || (github.actor == 'me')`,
  ]) {
    assert.match(check(workflow({ on, guard }))[0] ?? "", /job test: a pull request can start it/, guard);
  }
  assert.deepEqual(check(workflow({ on, guard: `\${{ ${GUARD} }}` })), []);
  assert.deepEqual(check(workflow({ on, guard: `(${GUARD}) && github.ref != 'refs/heads/x'` })), []);
  assert.deepEqual(check(workflow({ on, guard: `(${GUARD}) && (github.ref != 'refs/heads/x')` })), []);
  assert.deepEqual(check(workflow({ on, guard: `\${{ !cancelled() && (${GUARD}) }}` })), []);
});

test("a pull_request_target trigger fails", () => {
  const problems = check(workflow({ on: "pull_request_target:", guard: GUARD }));
  assert.ok(problems.some((p) => p.includes("pull_request_target")), problems.join("\n"));
});

test("a reusable workflow that hides a hosted runner fails", () => {
  const caller = `on:
  push:
jobs:
  weekly:
    uses: ./.github/workflows/windows.yml
`;
  const problems = check(caller, { ".github/workflows/windows.yml": workflow({ on: "workflow_call:", runsOn: "windows-latest" }) });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /^\.github\/workflows\/windows\.yml: job test: runs-on .* \(called from ci\.yml: job weekly\)$/);
});

test("a remote reusable workflow fails", () => {
  const caller = `on: push\njobs:\n  x:\n    uses: someone/repo/.github/workflows/a.yml@${SHA}\n`;
  assert.match(check(caller)[0], /only local reusable workflows/);
});

test("the YAML reader keeps block scalars and strips comments", () => {
  const doc = parseYaml(workflow());
  assert.deepEqual(doc.jobs.test["runs-on"], ["self-hosted", "sophie"]);
  assert.equal(doc.jobs.test.steps[0].uses, `actions/checkout@${SHA}`);
  assert.equal(doc.jobs.test.steps[1].run, "cargo test # not a YAML comment\necho done\n");
  assert.throws(() => parseYaml("a: &anchor 1\n"), /anchors/);
  assert.throws(() => parseYaml("a: { b: 1 }\n"), /flow mappings/);
});

test("the repository's own workflows pass", () => {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  assert.deepEqual(checkDirectory(root), []);
});
