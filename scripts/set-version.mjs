// Sets the lockstep version: `[workspace.package] version`, every lockstep `=` pin in
// `[workspace.dependencies]`, and each lockstep member in Cargo.lock. The probe line keeps
// its own version, which probe-line.mjs moves.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  OTHER_LOCKS,
  PROBE_LINE,
  entries,
  inheritsVersion,
  memberManifests,
  packageName,
  replaceInSection,
  section,
  setDependencyVersion,
  setListedLockVersions,
  setLockVersion,
  stringField,
} from "./lib/manifest.mjs";

export const WRITES = ["Cargo.toml", "Cargo.lock", ...OTHER_LOCKS];

export function setWorkspaceVersion(manifest, version) {
  const body = section(manifest, "workspace.package");
  if (body === null || !/^version\s*=\s*"/m.test(body)) throw new Error("no [workspace.package] version found");
  return replaceInSection(manifest, "workspace.package", (b) => b.replace(/^(version\s*=\s*)"[^"]*"/m, `$1"${version}"`));
}

// Rewrites the `=` pins of lockstep crates; probe-line entries and caret requirements stay.
export function setLockstepPins(manifest, version) {
  const body = section(manifest, "workspace.dependencies");
  if (body === null) return manifest;
  const pinned = entries(body)
    .filter((e) => !PROBE_LINE.includes(e.key))
    .filter((e) => stringField(e.value, "version")?.startsWith("="))
    .map((e) => e.key);
  return replaceInSection(manifest, "workspace.dependencies", (b) =>
    pinned.reduce((text, name) => setDependencyVersion(text, name, version), b),
  );
}

export function setLockVersions(lock, names, version) {
  return names.reduce((text, name) => setLockVersion(text, name, version), lock);
}

// Members that take `version.workspace = true`, which are the ones Cargo.lock lists at the
// workspace version.
export function lockstepMembers(manifests) {
  return manifests
    .filter(([, text]) => inheritsVersion(text))
    .map(([, text]) => packageName(text))
    .filter((name) => name !== null && !PROBE_LINE.includes(name));
}

export function setVersion(root, version) {
  const manifestPath = join(root, "Cargo.toml");
  const lockPath = join(root, "Cargo.lock");
  const manifest = setLockstepPins(setWorkspaceVersion(readFileSync(manifestPath, "utf8"), version), version);
  const members = lockstepMembers(memberManifests(root));
  const lock = setLockVersions(readFileSync(lockPath, "utf8"), members, version);
  writeFileSync(manifestPath, manifest);
  writeFileSync(lockPath, lock);
  for (const other of OTHER_LOCKS.map((path) => join(root, path)).filter((path) => existsSync(path))) {
    writeFileSync(other, setListedLockVersions(readFileSync(other, "utf8"), members, version));
  }
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const version = process.argv[2];
  if (!/^\d+\.\d+\.\d+(-[\w.]+)?$/.test(version ?? "")) {
    console.error("usage: set-version.mjs <semver>");
    process.exit(1);
  }
  setVersion(join(dirname(fileURLToPath(import.meta.url)), ".."), version);
  console.log(`lockstep crates set to ${version}`);
}
