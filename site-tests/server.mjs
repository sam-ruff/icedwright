// Serves site-build/ under /icedwright/, the path GitHub Pages gives the site.
import { createReadStream, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../site-build/", import.meta.url));
const PREFIX = "/icedwright/";
const PORT = Number(process.env.PORT ?? 4173);
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".md": "text/markdown; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
  ".xml": "application/xml",
};

function resolve(url) {
  const path = decodeURIComponent(new URL(url, "http://localhost").pathname);
  if (!path.startsWith(PREFIX)) return null;
  const file = normalize(join(ROOT, path.slice(PREFIX.length)));
  if (!file.startsWith(ROOT.replace(/[\\/]$/, "") + sep) && file !== ROOT) return null;
  try {
    return statSync(file).isDirectory() ? join(file, "index.html") : file;
  } catch {
    return null;
  }
}

createServer((request, response) => {
  const file = resolve(request.url ?? "/");
  try {
    if (file === null || !statSync(file).isFile()) throw new Error("not found");
  } catch {
    response.writeHead(404, { "Content-Type": "text/plain" }).end("not found");
    return;
  }
  response.writeHead(200, { "Content-Type": TYPES[extname(file)] ?? "application/octet-stream" });
  createReadStream(file).pipe(response);
}).listen(PORT, "127.0.0.1", () => console.log(`serving ${ROOT} at http://127.0.0.1:${PORT}${PREFIX}`));
