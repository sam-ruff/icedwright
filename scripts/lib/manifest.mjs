// Line-level reading and editing of Cargo manifests and Cargo.lock. The release scripts change
// single values in place and must leave every other byte alone, so they work on text rather
// than on a parsed and re-serialised document.
import { readdirSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

export const PROBE_LINE = ["icedwright-types", "icedwright-probe-macros", "icedwright-probe", "icedwright-protocol"];

function escape(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

// The byte range of a `[header]` table, from after its header line to the next table header.
export function sectionRange(text, header) {
  const start = new RegExp(`^\\[${escape(header)}\\][ \\t]*(#.*)?$`, "m").exec(text);
  if (!start) return null;
  const bodyStart = start.index + start[0].length;
  const next = /^\[/m.exec(text.slice(bodyStart + 1));
  const bodyEnd = next ? bodyStart + 1 + next.index : text.length;
  return [bodyStart, bodyEnd];
}

export function section(text, header) {
  const range = sectionRange(text, header);
  return range ? text.slice(range[0], range[1]) : null;
}

export function replaceInSection(text, header, transform) {
  const range = sectionRange(text, header);
  if (!range) throw new Error(`no [${header}] table`);
  return text.slice(0, range[0]) + transform(text.slice(range[0], range[1])) + text.slice(range[1]);
}

// `key = value` entries of a table body, joining values that span lines (arrays, inline tables).
export function entries(body) {
  const out = [];
  let current = null;
  let depth = 0;
  for (const line of body.split("\n")) {
    const trimmed = line.trim();
    if (current) {
      current.value += `\n${trimmed}`;
    } else {
      if (trimmed === "" || trimmed.startsWith("#")) continue;
      const match = /^("[^"]+"|[A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(trimmed);
      if (!match) continue;
      current = { key: match[1].replace(/"/g, ""), value: match[2] };
      depth = 0;
    }
    for (const c of trimmed.replace(/"(?:[^"\\]|\\.)*"/g, "")) {
      if (c === "[" || c === "{") depth += 1;
      if (c === "]" || c === "}") depth -= 1;
    }
    if (depth <= 0) {
      out.push(current);
      current = null;
    }
  }
  return out;
}

// A string field of an inline table, or the value itself when it is a plain string.
export function stringField(value, field) {
  if (field === null) {
    const plain = /^"([^"]*)"/.exec(value.trim());
    return plain ? plain[1] : null;
  }
  const match = new RegExp(`(?:^|[{,\\s])${escape(field)}\\s*=\\s*"([^"]*)"`).exec(value);
  return match ? match[1] : null;
}

export function packageVersion(manifest) {
  const body = section(manifest, "package");
  if (body === null) return null;
  const entry = entries(body).find((e) => e.key === "version");
  return entry ? stringField(entry.value, null) : null;
}

export function packageName(manifest) {
  const body = section(manifest, "package");
  if (body === null) return null;
  const entry = entries(body).find((e) => e.key === "name");
  return entry ? stringField(entry.value, null) : null;
}

export function inheritsVersion(manifest) {
  const body = section(manifest, "package") ?? "";
  return entries(body).some(
    (e) => (e.key === "version.workspace" && e.value.trim() === "true") || (e.key === "version" && /workspace\s*=\s*true/.test(e.value)),
  );
}

// Replaces `version = "..."` in the `[package]` table.
export function setPackageVersion(manifest, version) {
  if (packageVersion(manifest) === null) throw new Error("no [package] version found");
  return replaceInSection(manifest, "package", (body) => body.replace(/^(version\s*=\s*)"[^"]*"/m, `$1"${version}"`));
}

// Replaces the `version` field of one dependency line, keeping any `=` or `^` prefix.
export function setDependencyVersion(body, name, version) {
  const pattern = new RegExp(`^(${escape(name)}\\s*=\\s*\\{[^}\\n]*\\bversion\\s*=\\s*")([=^~]?)[^"]*(")`, "m");
  if (!pattern.test(body)) throw new Error(`no version for ${name} in [workspace.dependencies]`);
  return body.replace(pattern, `$1$2${version}$3`);
}

export function setLockVersion(lock, name, version) {
  const pattern = new RegExp(`(\\[\\[package\\]\\]\\nname = "${escape(name)}"\\nversion = )"[^"]*"`);
  if (!pattern.test(lock)) throw new Error(`${name} not found in Cargo.lock`);
  return lock.replace(pattern, `$1"${version}"`);
}

// Lock files of the separate workspaces that take the crates by path, so a version bump must
// move them as well.
export const OTHER_LOCKS = ["examples/leaky/Cargo.lock"];

// Like setLockVersion for each name, skipping names this lock does not list.
export function setListedLockVersions(lock, names, version) {
  return names
    .filter((name) => lock.includes(`[[package]]\nname = "${name}"\n`))
    .reduce((text, name) => setLockVersion(text, name, version), lock);
}

// Member manifests of the workspace: crates/*, examples/* and xtask, as [relative path, text].
export function memberManifests(root) {
  const out = [];
  for (const dir of ["crates", "examples"]) {
    const base = join(root, dir);
    if (!existsSync(base)) continue;
    for (const name of readdirSync(base).sort()) {
      const path = join(dir, name, "Cargo.toml");
      if (existsSync(join(root, path))) out.push([path, readFileSync(join(root, path), "utf8")]);
    }
  }
  if (existsSync(join(root, "xtask/Cargo.toml"))) out.push(["xtask/Cargo.toml", readFileSync(join(root, "xtask/Cargo.toml"), "utf8")]);
  return out;
}

export function compareVersions(a, b) {
  const pa = a.split(/[.-]/).slice(0, 3).map(Number);
  const pb = b.split(/[.-]/).slice(0, 3).map(Number);
  for (let i = 0; i < 3; i += 1) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) - (pb[i] ?? 0);
  }
  return 0;
}
