// Versions the probe line (icedwright-types, -probe-macros, -probe and -protocol) from
// conventional commits scoped to those crates since the last `probe-v*` tag.
//
//   probe-line.mjs bump   writes the next version, if any commit calls for one
//   probe-line.mjs tag    tags the release commit probe-v<version> when the line moved
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  OTHER_LOCKS,
  PROBE_LINE,
  packageVersion,
  replaceInSection,
  setDependencyVersion,
  setListedLockVersions,
  setLockVersion,
  setPackageVersion,
} from "./lib/manifest.mjs";

export const SCOPES = ["types", "probe-macros", "probe", "protocol"];
export const MANIFESTS = PROBE_LINE.map((name) => `crates/${name}/Cargo.toml`);
export const WRITES = [...MANIFESTS, "Cargo.toml", "Cargo.lock", ...OTHER_LOCKS];
const RELEASING = ["feat", "fix", "perf", "refactor"];
const TAG_PREFIX = "probe-v";

export function parseCommits(log) {
  return log
    .split("\u001e")
    .map((message) => message.trim())
    .filter((message) => message !== "")
    .map((message) => {
      const subject = message.split("\n")[0];
      const header = /^(\w+)(?:\(([^)]+)\))?(!)?: /.exec(subject);
      return {
        type: header?.[1] ?? null,
        scope: header?.[2] ?? null,
        breaking: Boolean(header?.[3]) || /^BREAKING[ -]CHANGE:/m.test(message),
      };
    });
}

export function bumpFor(commits) {
  const scoped = commits.filter((c) => SCOPES.includes(c.scope));
  if (scoped.some((c) => c.breaking)) return "breaking";
  if (scoped.some((c) => RELEASING.includes(c.type))) return "patch";
  return null;
}

export function nextVersion(version, bump) {
  const [major, minor, patch] = version.split(".").map(Number);
  if (bump === "patch") return `${major}.${minor}.${patch + 1}`;
  return major === 0 ? `0.${minor + 1}.0` : `${major + 1}.0.0`;
}

function lastTag(io) {
  const tag = io.git(["describe", "--tags", "--abbrev=0", "--match", `${TAG_PREFIX}*`]);
  return tag ? tag.trim() : null;
}

export function currentVersion(io) {
  const version = packageVersion(io.read(MANIFESTS[0]));
  if (version === null) throw new Error(`${MANIFESTS[0]} has no version`);
  return version;
}

export function applyVersion(io, version) {
  for (const path of MANIFESTS) io.write(path, setPackageVersion(io.read(path), version));
  const root = replaceInSection(io.read("Cargo.toml"), "workspace.dependencies", (body) =>
    PROBE_LINE.reduce((text, name) => setDependencyVersion(text, name, version), body),
  );
  io.write("Cargo.toml", root);
  io.write("Cargo.lock", PROBE_LINE.reduce((lock, name) => setLockVersion(lock, name, version), io.read("Cargo.lock")));
  for (const path of OTHER_LOCKS) {
    const lock = io.read(path);
    if (typeof lock === "string") io.write(path, setListedLockVersions(lock, PROBE_LINE, version));
  }
}

export function bump(io) {
  const tag = lastTag(io);
  if (tag === null) {
    io.log(`no ${TAG_PREFIX}* tag yet; the probe line is released by hand until its first tag exists`);
    return null;
  }
  const commits = parseCommits(io.git(["log", "--format=%B%x1e", `${tag}..HEAD`]) ?? "");
  const kind = bumpFor(commits);
  if (kind === null) {
    io.log("no probe-line release: no feat, fix, perf or refactor commit is scoped to the probe line");
    return null;
  }
  const from = currentVersion(io);
  const to = nextVersion(from, kind);
  applyVersion(io, to);
  io.log(`probe line ${from} -> ${to}`);
  return { from, to };
}

// Tags the current commit when the manifests carry a probe-line version with no tag yet.
export function tag(io) {
  const version = currentVersion(io);
  const name = `${TAG_PREFIX}${version}`;
  if ((io.git(["tag", "--list", name]) ?? "").trim() !== "") {
    io.log(`${name} already exists`);
    return null;
  }
  if (io.git(["tag", name]) === null) throw new Error(`could not create ${name}`);
  if (io.git(["push", io.remote, name]) === null) throw new Error(`could not push ${name}; the tag exists only in this checkout`);
  io.log(`tagged ${name}`);
  return name;
}

function diskIo(root) {
  const token = process.env.GITHUB_TOKEN;
  const repository = process.env.GITHUB_REPOSITORY;
  return {
    read: (path) => readFileSync(join(root, path), "utf8"),
    write: (path, text) => writeFileSync(join(root, path), text),
    git: (args) => {
      try {
        return execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
      } catch {
        return null;
      }
    },
    remote: token && repository ? `https://x-access-token:${token}@github.com/${repository}.git` : "origin",
    log: (message) => console.log(message),
  };
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const io = diskIo(join(dirname(fileURLToPath(import.meta.url)), ".."));
  const command = process.argv[2];
  try {
    if (command === "bump") bump(io);
    else if (command === "tag") tag(io);
    else {
      console.error("usage: probe-line.mjs bump|tag");
      process.exit(1);
    }
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
