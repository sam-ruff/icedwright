import assert from "node:assert/strict";
import { test } from "node:test";
import { indexPath, publish } from "./publish.mjs";

const LOCKSTEP = ["icedwright", "icedwright-semantics", "icedwright-locator", "icedwright-check"];
const PROBE = ["icedwright-types", "icedwright-probe-macros", "icedwright-probe", "icedwright-protocol"];

function metadata({ unpublished = ["examples-todo", "xtask"] } = {}) {
  const packages = [
    ...LOCKSTEP.map((name) => ({ id: name, name, version: "0.0.7", publish: null })),
    ...PROBE.map((name) => ({ id: name, name, version: "0.1.4", publish: null })),
    ...unpublished.map((name) => ({ id: name, name, version: "0.0.7", publish: [] })),
  ];
  return { packages, workspace_members: packages.map((p) => p.id) };
}

// An index where every crate exists with the given versions already published.
function fakeFetch(published = {}, { missing = [], failing = [] } = {}) {
  const calls = [];
  const fetch = async (url) => {
    calls.push(url);
    const name = url.split("/").at(-1);
    if (failing.includes(name)) return { status: 503, text: async () => "" };
    if (missing.includes(name)) return { status: 404, text: async () => "" };
    const versions = ["0.0.1", ...(published[name] ?? [])];
    return { status: 200, text: async () => versions.map((vers) => JSON.stringify({ name, vers })).join("\n") };
  };
  return { fetch, calls };
}

function fakeRun() {
  const calls = [];
  return { calls, run: (command, args) => (calls.push([command, ...args].join(" ")), 0) };
}

const log = () => {};

test("nothing published yet gives one publish excluding only unpublished members", async () => {
  const { fetch } = fakeFetch();
  const { run, calls } = fakeRun();
  assert.equal(await publish({ metadata: metadata(), fetch, run, log }), 0);
  assert.deepEqual(calls, ["cargo publish --locked --workspace --exclude examples-todo --exclude xtask"]);
});

test("crates already at their version are excluded", async () => {
  const done = Object.fromEntries(["icedwright-types", "icedwright-probe-macros", "icedwright-protocol", "icedwright-semantics"].map((n) => [n, [n.includes("semantics") ? "0.0.7" : "0.1.4"]]));
  const { fetch } = fakeFetch(done);
  const { run, calls } = fakeRun();
  await publish({ metadata: metadata(), fetch, run, log });
  assert.equal(
    calls[0],
    "cargo publish --locked --workspace --exclude examples-todo --exclude icedwright-probe-macros --exclude icedwright-protocol --exclude icedwright-semantics --exclude icedwright-types --exclude xtask",
  );
});

test("a probe already on the index is excluded while the lockstep crates are not", async () => {
  const { fetch } = fakeFetch({ "icedwright-probe": ["0.1.4"] });
  const { run, calls } = fakeRun();
  await publish({ metadata: metadata({ unpublished: [] }), fetch, run, log });
  assert.equal(calls[0], "cargo publish --locked --workspace --exclude icedwright-probe");
});

test("everything published runs nothing and succeeds", async () => {
  const all = Object.fromEntries([...LOCKSTEP.map((n) => [n, ["0.0.7"]]), ...PROBE.map((n) => [n, ["0.1.4"]])]);
  const { fetch } = fakeFetch(all);
  const { run, calls } = fakeRun();
  assert.equal(await publish({ metadata: metadata(), fetch, run, log }), 0);
  assert.deepEqual(calls, []);
});

test("a crate missing from the index stops with its name before cargo runs", async () => {
  const { fetch } = fakeFetch({}, { missing: ["icedwright-check"] });
  const { run, calls } = fakeRun();
  await assert.rejects(publish({ metadata: metadata(), fetch, run, log }), /icedwright-check is not on crates\.io yet.*trusted publisher/s);
  assert.deepEqual(calls, []);
});

test("an index error stops without running cargo", async () => {
  const { fetch } = fakeFetch({}, { failing: ["icedwright-locator"] });
  const { run, calls } = fakeRun();
  await assert.rejects(publish({ metadata: metadata(), fetch, run, log }), /answered 503 for icedwright-locator/);
  assert.deepEqual(calls, []);
});

test("index paths follow the sparse index layout", () => {
  assert.equal(indexPath("a"), "1/a");
  assert.equal(indexPath("ab"), "2/ab");
  assert.equal(indexPath("abc"), "3/a/abc");
  assert.equal(indexPath("icedwright-Probe"), "ic/ed/icedwright-probe");
});

test("only workspace members are considered", async () => {
  const meta = metadata({ unpublished: [] });
  meta.packages.push({ id: "serde", name: "serde", version: "1.0.0", publish: null });
  const { fetch, calls } = fakeFetch();
  await publish({ metadata: meta, fetch, run: fakeRun().run, log });
  assert.ok(!calls.some((url) => url.endsWith("/serde")));
});
