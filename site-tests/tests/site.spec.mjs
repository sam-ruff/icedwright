import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";

const SITE_URL = "https://sam-ruff.github.io/icedwright/";

// The built nav, read from the block `cargo xtask gen-docs nav` writes into zensical.toml.
function navPages() {
  const config = readFileSync(new URL("../../zensical.toml", import.meta.url), "utf8");
  const block = config.split("# generated:nav:start")[1].split("exclude_docs")[0];
  return [...block.matchAll(/\{ "([^"]+)" = "([^":]+\.md)" \}/g)].map(([, title, file]) => ({
    title,
    file,
    path: file === "index.md" ? "" : file.replace(/(index)?\.md$/, "/").replace(/\/\/$/, "/"),
  }));
}

function navGroups() {
  const config = readFileSync(new URL("../../zensical.toml", import.meta.url), "utf8");
  const block = config.split("# generated:nav:start")[1].split("exclude_docs")[0];
  return [...block.matchAll(/^ {2}\{ "([^"]+)" = \[/gm)].map(([, group]) => group);
}

const pages = navPages();

test("the nav lists at least the introduction", () => {
  expect(pages.map((p) => p.file)).toContain("index.md");
});

for (const page of pages) {
  test(`${page.file} loads with one h1 and its nav title`, async ({ page: browser }) => {
    const response = await browser.goto(page.path);
    expect(response?.status()).toBe(200);
    await expect(browser.locator("article h1")).toHaveCount(1);
    await expect(browser).toHaveTitle(new RegExp(`^${page.title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} - icedwright$`));
  });

  for (const width of [360, 390]) {
    test(`${page.file} does not scroll sideways at ${width}px`, async ({ page: browser }) => {
      await browser.setViewportSize({ width, height: 800 });
      await browser.goto(page.path);
      await expect(browser.locator("article h1")).toBeVisible();
      const overflow = await browser.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(overflow).toBeLessThanOrEqual(0);
    });
  }
}

test("every nav group is reachable", async ({ page, isMobile }) => {
  await page.goto("");
  if (isMobile) {
    await page.locator('label.md-header__button[for="__drawer"]').click();
  }
  const sidebar = page.locator(".md-sidebar--primary");
  for (const group of navGroups()) {
    await expect(sidebar.getByText(group, { exact: true }).first()).toBeVisible();
  }
});

test("the theme toggle switches light and dark, and code blocks follow", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("");
  const body = page.locator("body");
  const code = page.locator(".md-typeset pre code").first();
  await expect(body).toHaveAttribute("data-md-color-scheme", "default");
  const lightBackground = await code.evaluate((element) => getComputedStyle(element).backgroundColor);
  await page.locator('label[title="Switch to dark mode"]').click();
  await expect(body).toHaveAttribute("data-md-color-scheme", "slate");
  await expect.poll(() => code.evaluate((element) => getComputedStyle(element).backgroundColor)).not.toBe(lightBackground);
});

test("llms.txt links every page, and each Markdown copy is clean", async ({ request }) => {
  const index = await request.get("llms.txt");
  expect(index.status()).toBe(200);
  const text = await index.text();
  for (const page of pages) {
    const markdown = `${SITE_URL}${page.path}index.md`.replace("/icedwright/index.md", "/icedwright/index.md");
    expect(text, `llms.txt should link ${page.file}`).toContain(page.path === "" ? `${SITE_URL}index.md` : markdown);
    const local = await request.get(`${page.path}index.md`);
    expect(local.status(), page.file).toBe(200);
    const body = await local.text();
    expect(body.startsWith("# "), `${page.file} should start with a heading`).toBe(true);
    expect(body, `${page.file} should hold no HTML tags`).not.toMatch(/<\/?(div|span|p|a|code|pre|table)\b/);
  }
});

test("rust fences keep their language in the Markdown export", async ({ request }) => {
  test.skip(!pages.some((p) => p.file === "reference/compile-errors.md"), "the compile errors page is not built");
  const body = await (await request.get("reference/compile-errors/index.md")).text();
  test.skip(!body.includes("```"), "no compile-fail cases yet");
  expect(body).toContain("```rust");
});

for (const scheme of ["light", "dark"]) {
  test(`the introduction has no serious accessibility problems in ${scheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("");
    await expect(page.locator("article h1")).toBeVisible();
    const results = await new AxeBuilder({ page }).analyze();
    const serious = results.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
    expect(serious.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => `${n.target.join(" ")}: ${n.failureSummary}`).join(", ")})`)).toEqual([]);
  });
}
