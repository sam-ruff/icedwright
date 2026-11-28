// Lists the workspace crates whose `publish` is not false, one per line, for CI loops.
// With --check-lists it runs `cargo package --list` for each and checks the packaged files.
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { isPublishable, workspaceMembers } from "./publish.mjs";

const REQUIRED = ["LICENSE-MIT", "LICENSE-APACHE"];

export function listProblems(name, files) {
  const problems = REQUIRED.filter((file) => !files.includes(file)).map((file) => `${name}: the package lacks ${file}`);
  for (const file of files) {
    if (/(^|\/)PRIVATE\.md$/.test(file) || file.startsWith("docs/plan/") || file.startsWith("examples/")) {
      problems.push(`${name}: the package must not contain ${file}`);
    }
  }
  return problems;
}

export function publishable(metadata) {
  return workspaceMembers(metadata)
    .filter(isPublishable)
    .map((pkg) => pkg.name)
    .sort();
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const cargo = (args) => execFileSync("cargo", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
  const names = publishable(JSON.parse(cargo(["metadata", "--locked", "--format-version", "1", "--no-deps"])));
  if (!process.argv.includes("--check-lists")) {
    for (const name of names) console.log(name);
  } else {
    const problems = names.flatMap((name) => listProblems(name, cargo(["package", "--locked", "--list", "-p", name]).split("\n").filter(Boolean)));
    for (const problem of problems) console.error(problem);
    process.exit(problems.length === 0 ? 0 : 1);
  }
}
