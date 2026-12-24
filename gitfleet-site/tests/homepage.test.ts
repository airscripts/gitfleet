import { readFile } from "node:fs/promises";

import { describe, expect, it } from "vitest";

const html = await readFile(new URL("../dist/index.html", import.meta.url), "utf8");

describe("homepage build output", () => {
  it("uses the expected document metadata", () => {
    expect(html).toContain("<title>Gitfleet</title>");
    expect(html).toContain(
      'content="Gitfleet is a provider-neutral CLI for managing repositories across GitHub, GitLab, Forgejo, and Gitea."',
    );
  });

  it("points link previews at an absolute cover address", () => {
    const cover = "https://gitfleet.airscript.it/cover.png";

    expect(html).toContain(`<meta property="og:image" content="${cover}">`);
    expect(html).toContain(`<meta name="twitter:image" content="${cover}">`);
  });

  it("renders the GITFLEET banner as font-independent SVG geometry", () => {
    expect(html).toContain('class="ascii-title"');
    expect(html).toContain('data-ascii-banner="vector"');
    expect(html).toContain('viewBox="0 0 496 96"');
    expect(html).not.toContain("lengthAdjust");
    expect(html).toContain("██████");
  });

  it("renders the primary navigation and calls to action", () => {
    expect(html).toContain('href="https://github.com/airscripts/gitfleet/tree/main/gitfleet-docs"');
    expect(html).toContain('href="https://github.com/airscripts/gitfleet/releases"');
    expect(html).toContain('href="https://github.com/airscripts/gitfleet"');
    expect(html).toContain("Download Releases");
    expect(html).toContain("Star On GitHub");
  });

  it("keeps terminal output empty until the client script starts typing", () => {
    expect(html).toContain("<span data-terminal-tip></span>");
    expect(html).toContain('<script id="terminal-tips" type="application/json">');
    expect(html).toContain("airscript@gitfleet:~$");
  });

  it("keeps the star count empty until the client script fills it", () => {
    expect(html).toContain("<span data-star-count></span>");
    expect(html).toContain("data-star-link");
  });

  it("exposes landmarks and a skip link for keyboard navigation", () => {
    expect(html).toContain('href="#main-content">Skip to content</a>');
    expect(html).toMatch(/<header[\s>][\s\S]*<main id="main-content"/);
    expect(html).toMatch(/<\/main>[\s\S]*<footer/);
  });

  it("keeps the theme toggle in the footer link group", () => {
    const sponsorIndex = html.indexOf("Sponsor</a>");
    const toggleIndex = html.indexOf("data-theme-toggle", sponsorIndex);

    expect(sponsorIndex).toBeGreaterThan(-1);
    expect(toggleIndex).toBeGreaterThan(sponsorIndex);
    expect(html).not.toContain("fixed bottom-");
  });
});
