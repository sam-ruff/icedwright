import assert from "node:assert/strict";
import { test } from "node:test";
import { setListedLockVersions } from "./lib/manifest.mjs";
import { lockstepMembers, setLockVersions, setLockstepPins, setWorkspaceVersion } from "./set-version.mjs";

const root = `[workspace]
members = ["crates/*"]

[workspace.package]
version = "0.0.3"
edition = "2024"
rust-version = "1.98.1"

[workspace.dependencies]
icedwright-types = { path = "crates/icedwright-types", version = "0.1.3" }
icedwright-probe-macros = { path = "crates/icedwright-probe-macros", version = "=0.1.3" }
icedwright-probe = { path = "crates/icedwright-probe", version = "0.1.3" }
icedwright-protocol = { path = "crates/icedwright-protocol", version = "0.1.3" }
icedwright-semantics = { path = "crates/icedwright-semantics", version = "=0.0.3" }
icedwright-locator = { path = "crates/icedwright-locator", version = "=0.0.3" }
icedwright = { path = "crates/icedwright", version = "=0.0.3" }
icedwright-like = { version = "0.0.3" }
iced = "0.14"
`;

const lock = ["icedwright", "icedwright-like", "icedwright-locator", "icedwright-probe", "icedwright-probe-macros", "icedwright-protocol", "icedwright-semantics", "icedwright-types"]
  .map((name) => `[[package]]\nname = "${name}"\nversion = "${name.includes("probe") || name.includes("types") || name.includes("protocol") ? "0.1.3" : "0.0.3"}"\n`)
  .join("\n");

const lockstep = ["icedwright", "icedwright-locator", "icedwright-semantics"];

test("moves the workspace version and every lockstep pin", () => {
  const out = setLockstepPins(setWorkspaceVersion(root, "0.0.9"), "0.0.9");
  assert.match(out, /\[workspace\.package\]\nversion = "0\.0\.9"/);
  for (const name of lockstep) {
    assert.match(out, new RegExp(`^${name} = \\{ path = "crates/${name}", version = "=0\\.0\\.9" \\}$`, "m"));
  }
});

test("leaves the probe line and unrelated crates alone", () => {
  const out = setLockstepPins(setWorkspaceVersion(root, "0.0.9"), "0.0.9");
  assert.match(out, /icedwright-probe-macros = \{ path = "crates\/icedwright-probe-macros", version = "=0\.1\.3" \}/);
  assert.match(out, /icedwright-types = \{ path = "crates\/icedwright-types", version = "0\.1\.3" \}/);
  assert.match(out, /icedwright-like = \{ version = "0\.0\.3" \}/);
  assert.match(out, /rust-version = "1\.98\.1"/);
  assert.match(out, /^iced = "0\.14"$/m);
});

test("another workspace's lock moves the crates it lists and skips the rest", () => {
  const leaky = '[[package]]\nname = "examples-leaky"\nversion = "0.0.1"\n\n[[package]]\nname = "icedwright"\nversion = "0.0.3"\n';
  const out = setListedLockVersions(leaky, ["icedwright", "icedwright-studio"], "0.0.9");
  assert.match(out, /name = "icedwright"\nversion = "0\.0\.9"/);
  assert.match(out, /name = "examples-leaky"\nversion = "0\.0\.1"/);
  assert.doesNotMatch(out, /icedwright-studio/);
});

test("moves lockstep members in Cargo.lock only", () => {
  const out = setLockVersions(lock, lockstep, "0.0.9");
  for (const name of lockstep) assert.match(out, new RegExp(`name = "${name}"\\nversion = "0\\.0\\.9"`));
  assert.match(out, /name = "icedwright-like"\nversion = "0\.0\.3"/);
  assert.match(out, /name = "icedwright-probe"\nversion = "0\.1\.3"/);
});

test("lockstep members are those inheriting the workspace version, less the probe line", () => {
  const manifests = [
    ["crates/icedwright/Cargo.toml", '[package]\nname = "icedwright"\nversion.workspace = true\n'],
    ["crates/icedwright-types/Cargo.toml", '[package]\nname = "icedwright-types"\nversion = "0.1.3"\n'],
    ["xtask/Cargo.toml", '[package]\nname = "xtask"\nversion = "0.0.0"\n'],
  ];
  assert.deepEqual(lockstepMembers(manifests), ["icedwright"]);
});

test("a manifest without a workspace version throws", () => {
  assert.throws(() => setWorkspaceVersion('[workspace]\nmembers = []\n\n[workspace.package]\nedition = "2024"\n', "0.0.9"), /no \[workspace\.package\] version/);
  assert.throws(() => setWorkspaceVersion("[workspace]\n", "0.0.9"));
});

test("a member missing from Cargo.lock throws", () => {
  assert.throws(() => setLockVersions(lock, ["icedwright-missing"], "0.0.9"), /not found in Cargo\.lock/);
});
