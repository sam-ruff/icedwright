import assert from "node:assert/strict";
import { test } from "node:test";
import { checkWorkspace } from "./check-workspace.mjs";

const PROBE = ["icedwright-types", "icedwright-probe-macros", "icedwright-probe", "icedwright-protocol"];

function root({ probeRequirement = "0.1.3", patch = PROBE } = {}) {
  return `[workspace]
members = ["crates/*"]

[workspace.package]
version = "0.0.4"

[workspace.dependencies]
icedwright-types = { path = "crates/icedwright-types", version = "${probeRequirement}" }
icedwright-probe-macros = { path = "crates/icedwright-probe-macros", version = "=0.1.3" }
icedwright-probe = { path = "crates/icedwright-probe", version = "0.1.3" }
icedwright-protocol = { path = "crates/icedwright-protocol", version = "0.1.3" }
icedwright-semantics = { path = "crates/icedwright-semantics", version = "=0.0.4" }
icedwright = { path = "crates/icedwright", version = "=0.0.4" }
iced = "0.14"

[patch.crates-io]
${patch.map((name) => `${name} = { path = "crates/${name}" }`).join("\n")}
`;
}

function manifests(overrides = {}) {
  const probe = (name, version = "0.1.3") => `[package]\nname = "${name}"\nversion = "${version}"\nedition.workspace = true\n`;
  const lockstep = (name, deps = "icedwright-types.workspace = true\n") =>
    `[package]\nname = "${name}"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\n${deps}`;
  const all = {
    "icedwright-types": probe("icedwright-types"),
    "icedwright-probe-macros": probe("icedwright-probe-macros"),
    "icedwright-probe": probe("icedwright-probe"),
    "icedwright-protocol": probe("icedwright-protocol"),
    "icedwright-semantics": lockstep("icedwright-semantics"),
    icedwright: lockstep("icedwright", "icedwright-semantics.workspace = true\niced.workspace = true\n"),
    ...overrides,
  };
  return Object.entries(all).map(([name, text]) => [`crates/${name}/Cargo.toml`, text]);
}

test("a consistent workspace passes", () => {
  assert.deepEqual(checkWorkspace(root(), manifests()), []);
});

test("a lockstep crate with its own version fails", () => {
  const problems = checkWorkspace(root(), manifests({ "icedwright-semantics": '[package]\nname = "icedwright-semantics"\nversion = "0.0.4"\n' }));
  assert.deepEqual(problems, ["crates/icedwright-semantics/Cargo.toml: a lockstep crate takes version.workspace = true instead of its own version"]);
});

test("a probe-line crate without its own version fails", () => {
  const problems = checkWorkspace(root(), manifests({ "icedwright-protocol": '[package]\nname = "icedwright-protocol"\nversion.workspace = true\n' }));
  assert.ok(problems.includes("crates/icedwright-protocol/Cargo.toml: a probe-line crate sets its own version"), problems.join("\n"));
});

test("probe-line crates at different versions fail", () => {
  const problems = checkWorkspace(root(), manifests({ "icedwright-probe": '[package]\nname = "icedwright-probe"\nversion = "0.1.2"\n' }));
  assert.ok(problems.some((p) => p.startsWith("the probe-line crates must share one version")), problems.join("\n"));
});

test("a requirement below the probe line fails", () => {
  const problems = checkWorkspace(root({ probeRequirement: "0.1.2" }), manifests());
  assert.deepEqual(problems, ["Cargo.toml: icedwright-types is required at 0.1.2, below the probe line's 0.1.3"]);
});

test("a sibling taken by path fails", () => {
  const deps = 'icedwright-semantics = { path = "../icedwright-semantics" }\n';
  const problems = checkWorkspace(root(), manifests({ icedwright: `[package]\nname = "icedwright"\nversion.workspace = true\n\n[dev-dependencies]\n${deps}` }));
  assert.deepEqual(problems, ["crates/icedwright/Cargo.toml: [dev-dependencies] takes icedwright-semantics by path; use icedwright-semantics.workspace = true"]);
});

test("a path-only dev-dependency that closes a cycle passes", () => {
  const macros = `[package]\nname = "icedwright-probe-macros"\nversion = "0.1.3"\n\n[dev-dependencies]\nicedwright-probe = { path = "../icedwright-probe" }\n`;
  const probe = `[package]\nname = "icedwright-probe"\nversion = "0.1.3"\n\n[dependencies]\nicedwright-probe-macros.workspace = true\n`;
  const problems = checkWorkspace(root(), manifests({ "icedwright-probe-macros": macros, "icedwright-probe": probe }));
  assert.deepEqual(problems, []);
});

test("a path-only dev-dependency without a cycle still fails", () => {
  const macros = `[package]\nname = "icedwright-probe-macros"\nversion = "0.1.3"\n\n[dev-dependencies]\nicedwright-probe = { path = "../icedwright-probe" }\n`;
  const problems = checkWorkspace(root(), manifests({ "icedwright-probe-macros": macros }));
  assert.deepEqual(problems, ["crates/icedwright-probe-macros/Cargo.toml: [dev-dependencies] takes icedwright-probe by path; use icedwright-probe.workspace = true"]);
});

test("a missing patch entry fails", () => {
  const problems = checkWorkspace(root({ patch: PROBE.slice(0, 3) }), manifests());
  assert.deepEqual(problems, ["Cargo.toml: [patch.crates-io] lacks icedwright-protocol, so in-repo iced-cube would pull a second copy"]);
});

test("a patch for an iced crate fails", () => {
  const problems = checkWorkspace(root({ patch: [...PROBE, "iced_core"] }), manifests());
  assert.deepEqual(problems, ["Cargo.toml: [patch.crates-io] patches iced_core; icedwright must build on unmodified iced"]);
});

test("xtask or an example pinning a lockstep sibling by hand fails", () => {
  const xtask = ["xtask/Cargo.toml", '[package]\nname = "xtask"\n\n[dependencies]\nicedwright = { version = "0.0.4", path = "../crates/icedwright" }\n'];
  const problems = checkWorkspace(root(), manifests(), [xtask]);
  assert.deepEqual(problems, ["xtask/Cargo.toml: [dependencies] pins icedwright by hand; use icedwright.workspace = true or a path alone"]);
});

test("an example taking a lockstep sibling by path alone or from the workspace passes", () => {
  const example = ["examples/todo/Cargo.toml", '[package]\nname = "todo"\n\n[dev-dependencies]\nicedwright.workspace = true\nicedwright-probe = { version = "0.1.0", path = "../../crates/icedwright-probe" }\n'];
  assert.deepEqual(checkWorkspace(root(), manifests(), [example]), []);
});

test("a lockstep pin that is not exact fails", () => {
  const loose = root().replace('icedwright = { path = "crates/icedwright", version = "=0.0.4" }', 'icedwright = { path = "crates/icedwright", version = "0.0.4" }');
  const problems = checkWorkspace(loose, manifests());
  assert.deepEqual(problems, ['Cargo.toml: lockstep icedwright must be pinned "=0.0.4", found "0.0.4"']);
});
