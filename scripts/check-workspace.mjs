// Checks the version rules of the two lines: lockstep crates inherit the workspace version and
// are pinned exactly, the four probe-line crates share one version of their own, nothing
// requires an older probe than the line's, siblings come through [workspace.dependencies],
// and the probe line is patched to its paths.
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { PROBE_LINE, compareVersions, entries, inheritsVersion, memberManifests, packageName, packageVersion, section, stringField } from "./lib/manifest.mjs";

const DEPENDENCY_TABLE = /^(?:target\..+\.)?(?:dependencies|dev-dependencies|build-dependencies)$/;

function tables(text) {
  return [...text.matchAll(/^\[([^\]]+)\][ \t]*$/gm)].map((match) => match[1]);
}

// `manifests` is a list of [path, text] for the crates under crates/, `others` the same for the
// other workspace members; `root` is Cargo.toml.
export function checkWorkspace(root, manifests, others = []) {
  const problems = [];
  const crates = manifests.map(([path, text]) => ({ path, text, name: packageName(text) })).filter((c) => c.name !== null);
  const names = new Set(crates.map((c) => c.name));
  const probe = crates.filter((c) => PROBE_LINE.includes(c.name));
  const lockstep = crates.filter((c) => !PROBE_LINE.includes(c.name));

  for (const c of lockstep) {
    if (!inheritsVersion(c.text)) problems.push(`${c.path}: a lockstep crate takes version.workspace = true instead of its own version`);
  }
  for (const c of probe) {
    if (inheritsVersion(c.text) || packageVersion(c.text) === null) problems.push(`${c.path}: a probe-line crate sets its own version`);
  }
  const probeVersions = new Map(probe.map((c) => [c.name, packageVersion(c.text)]).filter(([, v]) => v !== null));
  const distinct = [...new Set(probeVersions.values())];
  if (distinct.length > 1) {
    problems.push(`the probe-line crates must share one version, found ${[...probeVersions].map(([n, v]) => `${n} ${v}`).join(", ")}`);
  }
  const line = distinct.length === 1 ? distinct[0] : null;

  const workspaceVersion = stringField(entries(section(root, "workspace.package") ?? "").find((e) => e.key === "version")?.value ?? "", null);
  for (const entry of entries(section(root, "workspace.dependencies") ?? "")) {
    if (!names.has(entry.key)) continue;
    const requirement = stringField(entry.value, "version");
    if (requirement === null) {
      problems.push(`Cargo.toml: [workspace.dependencies] ${entry.key} needs a version requirement for publishing`);
      continue;
    }
    if (PROBE_LINE.includes(entry.key)) {
      if (line !== null && compareVersions(requirement.replace(/^[=^~]/, ""), line) < 0) {
        problems.push(`Cargo.toml: ${entry.key} is required at ${requirement}, below the probe line's ${line}`);
      }
      continue;
    }
    if (workspaceVersion !== null && requirement !== `=${workspaceVersion}`) {
      problems.push(`Cargo.toml: lockstep ${entry.key} must be pinned "=${workspaceVersion}", found "${requirement}"`);
    }
  }

  // A crate's normal dependencies on its siblings, to recognise a dev-dependency that closes a cycle.
  const normal = new Map(
    crates.map((c) => [
      c.name,
      new Set(
        tables(c.text)
          .filter((t) => /^(?:target\..+\.)?dependencies$/.test(t))
          .flatMap((t) => entries(section(c.text, t) ?? "").map((e) => e.key.replace(/\.workspace$/, ""))),
      ),
    ]),
  );

  for (const c of crates) {
    for (const table of tables(c.text).filter((t) => DEPENDENCY_TABLE.test(t))) {
      for (const entry of entries(section(c.text, table) ?? "")) {
        const dep = entry.key.replace(/\.workspace$/, "");
        if (!names.has(dep)) continue;
        // Cargo strips a path-only dev-dependency on publish, which is the only way to package
        // a crate whose tests use a sibling that depends on it.
        const closesCycle =
          /dev-dependencies$/.test(table) && stringField(entry.value, "version") === null && (normal.get(dep)?.has(c.name) ?? false);
        if (stringField(entry.value, "path") !== null && !closesCycle) {
          problems.push(`${c.path}: [${table}] takes ${dep} by path; use ${dep}.workspace = true`);
        }
        const requirement = stringField(entry.value, "version");
        if (PROBE_LINE.includes(dep) && requirement !== null && line !== null && compareVersions(requirement.replace(/^[=^~]/, ""), line) < 0) {
          problems.push(`${c.path}: requires ${dep} ${requirement}, below the probe line's ${line}`);
        }
      }
    }
  }

  // Members outside crates/ (xtask, the examples) are never published, but a version they write
  // by hand on a lockstep sibling is left behind when a release bumps the workspace.
  for (const [path, text] of others) {
    for (const table of tables(text).filter((t) => DEPENDENCY_TABLE.test(t))) {
      for (const entry of entries(section(text, table) ?? "")) {
        const dep = entry.key.replace(/\.workspace$/, "");
        if (!names.has(dep) || PROBE_LINE.includes(dep)) continue;
        if (stringField(entry.value, "version") !== null) {
          problems.push(`${path}: [${table}] pins ${dep} by hand; use ${dep}.workspace = true or a path alone`);
        }
      }
    }
  }

  const patched = new Set(entries(section(root, "patch.crates-io") ?? "").map((e) => e.key));
  for (const name of PROBE_LINE) {
    if (!patched.has(name)) problems.push(`Cargo.toml: [patch.crates-io] lacks ${name}, so in-repo iced-cube would pull a second copy`);
  }
  for (const name of patched) {
    if (/^iced(_|$)/.test(name)) problems.push(`Cargo.toml: [patch.crates-io] patches ${name}; icedwright must build on unmodified iced`);
  }
  return problems;
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const { readFileSync } = await import("node:fs");
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const members = memberManifests(root);
  const manifests = members.filter(([path]) => path.startsWith("crates/"));
  const others = members.filter(([path]) => !path.startsWith("crates/"));
  const problems = checkWorkspace(readFileSync(join(root, "Cargo.toml"), "utf8"), manifests, others);
  for (const problem of problems) console.error(`error: ${problem}`);
  if (problems.length > 0) process.exit(1);
  console.log("check-workspace: ok");
}
