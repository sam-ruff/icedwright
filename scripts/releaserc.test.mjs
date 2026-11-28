import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { WRITES as PROBE_LINE_WRITES } from "./probe-line.mjs";
import { WRITES as SET_VERSION_WRITES } from "./set-version.mjs";

const root = new URL("..", import.meta.url);
const releaserc = JSON.parse(readFileSync(new URL(".releaserc.json", root), "utf8"));
const pkg = JSON.parse(readFileSync(new URL("package.json", root), "utf8"));
const plugins = releaserc.plugins.map((plugin) => (Array.isArray(plugin) ? plugin : [plugin, {}]));

test("every plugin and preset is a dev dependency", () => {
  const dependencies = Object.keys(pkg.devDependencies ?? {});
  for (const [name, options] of plugins) {
    assert.ok(dependencies.includes(name), `${name} is not in package.json devDependencies`);
    if (options.preset) assert.ok(dependencies.includes(`conventional-changelog-${options.preset}`), `preset ${options.preset} is missing`);
  }
  assert.ok(dependencies.includes("semantic-release"));
});

test("the git plugin commits exactly the files the version scripts write, and the changelog", () => {
  const [, git] = plugins.find(([name]) => name === "@semantic-release/git");
  const expected = new Set(["CHANGELOG.md", ...SET_VERSION_WRITES, ...PROBE_LINE_WRITES]);
  assert.deepEqual(new Set(git.assets), expected);
  assert.equal(git.assets.length, expected.size);
});

test("the exec plugin runs the workspace scripts", () => {
  const [, exec] = plugins.find(([name]) => name === "@semantic-release/exec");
  assert.match(exec.prepareCmd, /node scripts\/set-version\.mjs \$\{nextRelease\.version\} && node scripts\/probe-line\.mjs bump/);
  assert.equal(exec.publishCmd, "node scripts/publish.mjs");
  assert.equal(exec.successCmd, "node scripts/probe-line.mjs tag");
});
