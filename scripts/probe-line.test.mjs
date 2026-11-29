import assert from "node:assert/strict";
import { test } from "node:test";
import { MANIFESTS, bump, parseCommits, tag } from "./probe-line.mjs";

const ROOT = `[workspace.package]
version = "0.0.4"

[workspace.dependencies]
icedwright-types = { path = "crates/icedwright-types", version = "0.1.3" }
icedwright-probe-macros = { path = "crates/icedwright-probe-macros", version = "=0.1.3" }
icedwright-probe = { path = "crates/icedwright-probe", version = "0.1.3" }
icedwright-protocol = { path = "crates/icedwright-protocol", version = "0.1.3" }
icedwright-semantics = { path = "crates/icedwright-semantics", version = "=0.0.4" }
`;

const LOCK = ["icedwright-types", "icedwright-probe-macros", "icedwright-probe", "icedwright-protocol", "icedwright-semantics"]
  .map((name) => `[[package]]\nname = "${name}"\nversion = "${name === "icedwright-semantics" ? "0.0.4" : "0.1.3"}"\n`)
  .join("\n");

function fakeIo({ log = "", tags = ["probe-v0.1.3"], refuse = [] } = {}) {
  const files = new Map([
    ["Cargo.toml", ROOT],
    ["Cargo.lock", LOCK],
    ...MANIFESTS.map((path) => [path, `[package]\nname = "${path.split("/")[1]}"\nversion = "0.1.3"\nedition.workspace = true\n`]),
  ]);
  const git = [];
  const io = {
    files,
    git: (args) => {
      git.push(args.join(" "));
      if (refuse.includes(args[0])) return null;
      if (args[0] === "describe") return tags.length > 0 ? `${tags.at(-1)}\n` : null;
      if (args[0] === "log") return log;
      if (args[0] === "tag" && args[1] === "--list") return tags.includes(args[2]) ? `${args[2]}\n` : "";
      if (args[0] === "tag") tags.push(args[1]);
      return "";
    },
    calls: git,
    read: (path) => files.get(path),
    write: (path, text) => files.set(path, text),
    remote: "origin",
    log: () => {},
  };
  return io;
}

const commits = (...messages) => messages.map((m) => `${m}\u001e`).join("\n");

function assertLine(io, version) {
  for (const path of MANIFESTS) assert.match(io.files.get(path), new RegExp(`^version = "${version}"$`, "m"), path);
  const root = io.files.get("Cargo.toml");
  assert.match(root, new RegExp(`icedwright-probe-macros = \\{ path = "crates/icedwright-probe-macros", version = "=${version}" \\}`));
  for (const name of ["icedwright-types", "icedwright-probe", "icedwright-protocol"]) {
    assert.match(root, new RegExp(`${name} = \\{ path = "crates/${name}", version = "${version}" \\}`));
  }
  assert.match(root, /icedwright-semantics = \{ path = "crates\/icedwright-semantics", version = "=0\.0\.4" \}/);
  for (const name of ["icedwright-types", "icedwright-probe-macros", "icedwright-probe", "icedwright-protocol"]) {
    assert.match(io.files.get("Cargo.lock"), new RegExp(`name = "${name}"\\nversion = "${version}"`));
  }
  assert.match(io.files.get("Cargo.lock"), /name = "icedwright-semantics"\nversion = "0\.0\.4"/);
}

test("no scoped commits leaves every file untouched and tag does nothing", () => {
  const io = fakeIo({ log: commits("feat(locator): add nth", "docs: typo") });
  const before = new Map(io.files);
  assert.equal(bump(io), null);
  assert.deepEqual(io.files, before);
  assert.equal(tag(io), null);
  assert.ok(!io.calls.some((c) => c.startsWith("push")));
});

test("a scoped fix moves the whole line by a patch", () => {
  const io = fakeIo({ log: commits("fix(protocol): read the handshake once") });
  assert.deepEqual(bump(io), { from: "0.1.3", to: "0.1.4" });
  assertLine(io, "0.1.4");
});

test("a breaking scoped commit moves the line to the next minor", () => {
  const io = fakeIo({ log: commits("feat(types)!: rename Role::Link") });
  assert.deepEqual(bump(io), { from: "0.1.3", to: "0.2.0" });
  assertLine(io, "0.2.0");
});

test("a BREAKING CHANGE footer on a probe commit counts", () => {
  const io = fakeIo({ log: commits("feat(probe): new annotation\n\nBREAKING CHANGE: semantic() takes a Role") });
  assert.equal(bump(io).to, "0.2.0");
});

test("an unscoped feat gives no probe bump", () => {
  const io = fakeIo({ log: commits("feat: harness boots faster", "feat(harness)!: rename settle") });
  assert.equal(bump(io), null);
});

test("tag creates the tag once when the line moved, and is a no-op when it exists", () => {
  const io = fakeIo({ log: commits("fix(protocol): x") });
  bump(io);
  assert.equal(tag(io), "probe-v0.1.4");
  assert.ok(io.calls.includes("push origin probe-v0.1.4"));
  assert.equal(tag(io), null);
  assert.equal(io.calls.filter((c) => c === "push origin probe-v0.1.4").length, 1);
});

test("a tag that cannot be pushed fails instead of reporting success", () => {
  const io = fakeIo({ log: commits("fix(protocol): x"), refuse: ["push"] });
  bump(io);
  assert.throws(() => tag(io), /could not push probe-v0\.1\.4/);
});

test("a tag that cannot be made fails before anything is pushed", () => {
  const io = fakeIo({ log: commits("fix(protocol): x"), refuse: ["tag"] });
  bump(io);
  assert.throws(() => tag(io), /could not create probe-v0\.1\.4/);
  assert.ok(!io.calls.some((c) => c.startsWith("push")));
});

test("without any probe-line tag nothing is bumped", () => {
  const io = fakeIo({ log: commits("fix(protocol): x"), tags: [] });
  assert.equal(bump(io), null);
});

test("commit parsing reads type, scope and breaking marks", () => {
  assert.deepEqual(parseCommits(commits("feat(probe-macros)!: x", "fix: y\n\nBREAKING-CHANGE: z", "Merge branch")), [
    { type: "feat", scope: "probe-macros", breaking: true },
    { type: "fix", scope: null, breaking: true },
    { type: null, scope: null, breaking: false },
  ]);
});
