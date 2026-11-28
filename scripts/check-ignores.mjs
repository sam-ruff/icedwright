// Fails on any `#[ignore]` whose reason does not start with `display:`, so the display job's
// `--run-ignored only` runs display tests and nothing else.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const ROOTS = ["crates", "examples", "xtask"];
const SKIPPED = new Set(["target", "node_modules", ".git"]);
// The reason may sit in a string literal of generated code, with its quotes escaped.
const IGNORE = /#\[\s*(?:cfg_attr\s*\([^\]]*?,\s*)?ignore\b\s*(?:=\s*(?:"((?:[^"\\]|\\.)*)"|\\"((?:[^"\\]|\\[^"])*)\\"))?/g;

export function checkSource(file, source) {
  const problems = [];
  for (const match of source.matchAll(IGNORE)) {
    const reason = match[1] ?? match[2];
    if (reason !== undefined && reason.startsWith("display:")) continue;
    const line = source.slice(0, match.index).split("\n").length;
    const what = reason === undefined ? "has no reason" : `has the reason "${reason}"`;
    problems.push(`${file}:${line}: #[ignore] ${what}; only display tests are ignored, as #[ignore = "display: <why>"]`);
  }
  return problems;
}

function rustFiles(dir, out = []) {
  for (const name of readdirSync(dir)) {
    if (SKIPPED.has(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) rustFiles(path, out);
    else if (name.endsWith(".rs")) out.push(path);
  }
  return out;
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const files = ROOTS.flatMap((dir) => {
    try {
      return rustFiles(join(root, dir));
    } catch {
      return [];
    }
  });
  const problems = files.flatMap((file) => checkSource(relative(root, file).split("\\").join("/"), readFileSync(file, "utf8")));
  for (const problem of problems) console.error(`error: ${problem}`);
  if (problems.length > 0) process.exit(1);
  console.log("check-ignores: ok");
}
