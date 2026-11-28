// Publishes every publishable workspace crate that is not yet on crates.io at its manifest
// version, with one `cargo publish --workspace`, which orders the uploads by dependency.
// Crates already at their version are excluded, so running it again resumes a failed release.
import { execFileSync, spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const INDEX = "https://index.crates.io";

export function indexPath(name) {
  const lower = name.toLowerCase();
  if (lower.length <= 2) return `${lower.length}/${lower}`;
  if (lower.length === 3) return `3/${lower[0]}/${lower}`;
  return `${lower.slice(0, 2)}/${lower.slice(2, 4)}/${lower}`;
}

export function isPublishable(pkg) {
  return pkg.publish === null || pkg.publish === undefined || (Array.isArray(pkg.publish) && pkg.publish.length > 0);
}

export function workspaceMembers(metadata) {
  const members = new Set(metadata.workspace_members);
  return metadata.packages.filter((pkg) => members.has(pkg.id));
}

// Versions of a crate on the index, or null when crates.io has never heard of it.
async function publishedVersions(fetch, name) {
  const response = await fetch(`${INDEX}/${indexPath(name)}`);
  if (response.status === 404) return null;
  if (response.status !== 200) throw new Error(`the crates.io index answered ${response.status} for ${name}; nothing was published`);
  const text = await response.text();
  return new Set(
    text
      .split("\n")
      .filter((line) => line.trim() !== "")
      .map((line) => JSON.parse(line).vers),
  );
}

export async function plan({ metadata, fetch }) {
  const members = workspaceMembers(metadata);
  const exclude = members.filter((pkg) => !isPublishable(pkg)).map((pkg) => pkg.name);
  const publish = [];
  for (const pkg of members.filter(isPublishable)) {
    const versions = await publishedVersions(fetch, pkg.name);
    if (versions === null) {
      throw new Error(
        `${pkg.name} is not on crates.io yet. Trusted publishing only works for a crate that exists, so first ` +
          `publish ${pkg.name} ${pkg.version} by hand, then add a trusted publisher for repository ` +
          "sam-ruff/icedwright, workflow release.yml, environment crates-io. Nothing was published.",
      );
    }
    if (versions.has(pkg.version)) exclude.push(pkg.name);
    else publish.push(pkg.name);
  }
  return { publish, exclude: exclude.sort() };
}

export async function publish({ metadata, fetch, run, log }) {
  const { publish: pending, exclude } = await plan({ metadata, fetch });
  if (pending.length === 0) {
    log("every publishable crate is already on crates.io at its version");
    return 0;
  }
  log(`publishing ${pending.join(", ")}`);
  return run("cargo", ["publish", "--locked", "--workspace", ...exclude.flatMap((name) => ["--exclude", name])]);
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }),
  );
  const status = await publish({
    metadata,
    fetch: (url) => fetch(url, { headers: { "User-Agent": "icedwright-release (github.com/sam-ruff/icedwright)" } }),
    run: (command, args) => spawnSync(command, args, { cwd: root, stdio: "inherit" }).status ?? 1,
    log: (message) => console.log(message),
  }).catch((error) => {
    console.error(error.message);
    return 1;
  });
  process.exit(status);
}
