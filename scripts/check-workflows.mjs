// Fails any workflow that could reach a GitHub-hosted runner or run untrusted code: a runs-on
// that is not a literal self-hosted list, an action not pinned to a full commit SHA, a job a
// pull request can start without the same-repository guard, or a pull_request_target trigger.
// Local reusable workflows are followed, so a called workflow cannot hide a hosted runner.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseYaml } from "./lib/yaml.mjs";

export const GUARD = "github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository";
const HOSTED = /^(ubuntu|windows|macos)-/i;
const PINNED = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_./-]+@[0-9a-f]{40}$/;

function triggers(on) {
  if (typeof on === "string") return [on];
  if (Array.isArray(on)) return on;
  if (on && typeof on === "object") return Object.keys(on);
  return [];
}

function expression(text) {
  return String(text ?? "")
    .replace(/^\s*\$\{\{/, "")
    .replace(/\}\}\s*$/, "")
    .replace(/\s+/g, " ")
    .trim();
}

// Splits `text` at `operator` where it is outside parentheses and quotes.
function topLevel(text, operator) {
  const parts = [];
  let depth = 0;
  let quoted = false;
  let start = 0;
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i];
    if (c === "'") quoted = !quoted;
    if (quoted) continue;
    if (c === "(") depth += 1;
    if (c === ")") depth -= 1;
    if (depth === 0 && text.startsWith(operator, i)) {
      parts.push(text.slice(start, i).trim());
      start = i + operator.length;
      i += operator.length - 1;
    }
  }
  parts.push(text.slice(start).trim());
  return parts;
}

// `text` without parentheses that wrap all of it.
function unwrap(text) {
  const inner = text.trim();
  if (!inner.startsWith("(")) return inner;
  let depth = 0;
  let quoted = false;
  for (let i = 0; i < inner.length; i += 1) {
    const c = inner[i];
    if (c === "'") quoted = !quoted;
    if (quoted) continue;
    if (c === "(") depth += 1;
    if (c === ")") depth -= 1;
    if (depth === 0) return i === inner.length - 1 ? unwrap(inner.slice(1, -1)) : inner;
  }
  return inner;
}

// Guarded when the guard, or a push-only test, must hold: it is the whole condition or one of
// its top-level `&&` terms, so no `||` can get round it.
function guarded(condition) {
  const text = unwrap(expression(condition));
  if (text === GUARD) return true;
  if (topLevel(text, "||").length > 1) return false;
  return topLevel(text, "&&").some((term) => {
    const inner = unwrap(term);
    return inner === GUARD || inner === "github.event_name == 'push'";
  });
}

export function checkRunsOn(where, runsOn) {
  if (!Array.isArray(runsOn)) return [`${where}: runs-on must be a literal list such as [self-hosted, sophie], found ${JSON.stringify(runsOn)}`];
  if (runsOn.some((label) => typeof label !== "string" || label.includes("${{"))) return [`${where}: runs-on must not use expressions`];
  if (runsOn.some((label) => HOSTED.test(label))) return [`${where}: runs-on names a GitHub-hosted runner`];
  const labels = new Set(runsOn);
  const linux = labels.has("sophie");
  const windows = labels.has("Windows") && labels.has("X64");
  if (!labels.has("self-hosted") || !(linux || windows)) {
    return [`${where}: runs-on must be [self-hosted, sophie] or [self-hosted, Windows, X64], found [${runsOn.join(", ")}]`];
  }
  return [];
}

export function checkUses(where, uses) {
  if (uses.startsWith("./")) return [];
  if (uses.startsWith("docker://")) return /@sha256:[0-9a-f]{64}$/.test(uses) ? [] : [`${where}: ${uses} must be pinned by digest`];
  return PINNED.test(uses) ? [] : [`${where}: ${uses} must be pinned to a full commit SHA, with the version in a comment`];
}

// `load(path)` returns the text of a local workflow, for following reusable calls.
export function checkWorkflow(file, text, load, seen = new Set()) {
  seen.add(file);
  const doc = parseYaml(text, file);
  const problems = [];
  const on = triggers(doc?.on);
  if (on.includes("pull_request_target")) problems.push(`${file}: pull_request_target runs fork code with secrets; use pull_request`);
  const fromPullRequests = on.includes("pull_request") || on.includes("pull_request_target");
  for (const [name, job] of Object.entries(doc?.jobs ?? {})) {
    const where = `${file}: job ${name}`;
    if (fromPullRequests && !guarded(job.if)) problems.push(`${where}: a pull request can start it, so it needs the guard: if: ${GUARD}`);
    if (typeof job.uses === "string") {
      if (!job.uses.startsWith("./")) {
        problems.push(`${where}: calls ${job.uses}; only local reusable workflows can be checked for their runners`);
        continue;
      }
      const called = job.uses.replace(/^\.\//, "").replace(/@.*$/, "");
      if (seen.has(called)) continue;
      const calledText = load(called);
      if (calledText === null) {
        problems.push(`${where}: calls ${called}, which does not exist`);
        continue;
      }
      problems.push(...checkWorkflow(called, calledText, load, seen).map((p) => `${p} (called from ${where})`));
      continue;
    }
    problems.push(...checkRunsOn(where, job["runs-on"]));
    for (const [index, step] of (job.steps ?? []).entries()) {
      if (typeof step?.uses === "string") problems.push(...checkUses(`${where} step ${step.name ?? index + 1}`, step.uses));
    }
  }
  return problems;
}

export function checkDirectory(root) {
  const dir = join(root, ".github/workflows");
  const load = (path) => {
    try {
      return readFileSync(join(root, path), "utf8");
    } catch {
      return null;
    }
  };
  return readdirSync(dir)
    .filter((name) => /\.ya?ml$/.test(name))
    .sort()
    .flatMap((name) => {
      const path = `.github/workflows/${name}`;
      return checkWorkflow(path, load(path), load);
    });
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const problems = checkDirectory(join(dirname(fileURLToPath(import.meta.url)), ".."));
  for (const problem of problems) console.error(`error: ${problem}`);
  if (problems.length > 0) process.exit(1);
  console.log("check-workflows: ok");
}
