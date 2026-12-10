import { readFile } from "node:fs/promises";

import { describe, expect, it } from "vitest";

const html = await readFile(new URL("../dist/404.html", import.meta.url), "utf8");

describe("not-found page build output", () => {
  it("ships at the root so Cloudflare Pages answers unknown paths with a 404", () => {
    expect(html).toContain("<title>Page Not Found | Gitfleet</title>");
    expect(html).toContain("Page Not Found</h1>");
  });

  it("keeps the site skeleton and a way back home", () => {
    expect(html).toMatch(/<header[\s>][\s\S]*<main id="main-content"/);
    expect(html).toMatch(/<\/main>[\s\S]*<footer/);
    expect(html).toContain('href="/">Back To Home</a>');
  });
});
