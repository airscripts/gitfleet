import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";

import { describe, expect, it } from "vitest";

import { githubRepoApiUrl } from "@/data/site";

const headers = await readFile(new URL("../dist/_headers", import.meta.url), "utf8");

const pages = await Promise.all(
  ["index.html", "404.html"].map((name) =>
    readFile(new URL(`../dist/${name}`, import.meta.url), "utf8"),
  ),
);

function headersFor(path: string): Map<string, string> {
  const lines = headers.split("\n");
  const start = lines.indexOf(path);
  const found = new Map<string, string>();

  for (const line of lines.slice(start + 1)) {
    if (!line.startsWith("  ")) {
      break;
    }

    const separator = line.indexOf(":");

    found.set(line.slice(0, separator).trim(), line.slice(separator + 1).trim());
  }

  return found;
}

function directives(policy: string): Map<string, string[]> {
  const found = new Map<string, string[]>();

  for (const directive of policy.split(";")) {
    const [name, ...sources] = directive.trim().split(/\s+/);

    if (name) {
      found.set(name, sources);
    }
  }

  return found;
}

// Data blocks such as the terminal tips are never run, so the policy does not apply to them.
function inlineScripts(html: string): string[] {
  const scripts = [...html.matchAll(/<script([^>]*)>([\s\S]*?)<\/script>/g)];

  return scripts
    .filter(([, attributes]) => !/\ssrc=|type="application\/json"/.test(attributes ?? ""))
    .map(([, , body]) => body ?? "");
}

function origins(html: string, pattern: RegExp): string[] {
  return [...html.matchAll(pattern)]
    .map(([, address]) => address ?? "")
    .filter((address) => address.startsWith("https://"))
    .map((address) => new URL(address).origin);
}

const everyPath = headersFor("/*");
const policy = directives(everyPath.get("Content-Security-Policy") ?? "");

describe("Cloudflare Pages headers", () => {
  it("ships strict transport security for every path", () => {
    expect(headers).toMatch(/^\/\*\n {2}Strict-Transport-Security: max-age=63072000$/m);
  });

  it("caches fingerprinted assets as immutable", () => {
    expect(headers).toMatch(
      /^\/_astro\/\*\n {2}Cache-Control: public, max-age=31536000, immutable$/m,
    );
  });

  it("ships the browser hardening headers for every path", () => {
    expect(everyPath.get("X-Content-Type-Options")).toBe("nosniff");
    expect(everyPath.get("X-Frame-Options")).toBe("DENY");
    expect(everyPath.get("Referrer-Policy")).toBe("strict-origin-when-cross-origin");
    expect(everyPath.get("Permissions-Policy")).toBe("camera=(), microphone=(), geolocation=()");
  });
});

describe("content security policy", () => {
  it("defaults to the site itself and locks the document down", () => {
    expect(policy.get("default-src")).toEqual(["'self'"]);
    expect(policy.get("base-uri")).toEqual(["'self'"]);
    expect(policy.get("form-action")).toEqual(["'self'"]);
    expect(policy.get("object-src")).toEqual(["'none'"]);
    expect(policy.get("frame-ancestors")).toEqual(["'none'"]);
  });

  it("allows inline scripts by hash only", () => {
    const allowed = policy.get("script-src") ?? [];
    const scripts = pages.flatMap(inlineScripts);

    expect(allowed).toContain("'self'");
    expect(allowed).not.toContain("'unsafe-inline'");
    expect(allowed).not.toContain("'unsafe-eval'");
    expect(scripts.length).toBeGreaterThan(0);

    for (const script of scripts) {
      const hash = createHash("sha256").update(script).digest("base64");

      expect(allowed).toContain(`'sha256-${hash}'`);
    }
  });

  it("allows every script file and stylesheet that the pages load", () => {
    const scriptSources = policy.get("script-src") ?? [];
    const styleSources = policy.get("style-src") ?? [];

    for (const html of pages) {
      expect(origins(html, /<script[^>]*\ssrc="([^"]+)"/g)).toEqual([]);

      for (const origin of origins(html, /<link rel="stylesheet" href="([^"]+)"/g)) {
        expect(styleSources).toContain(origin);
      }
    }

    expect(scriptSources).toContain("'self'");
    expect(styleSources).toContain("'self'");
    expect(styleSources).toContain("https://fonts.googleapis.com");
  });

  it("keeps the pages free of inline styles, which the policy would block", () => {
    expect(policy.get("style-src")).not.toContain("'unsafe-inline'");

    for (const html of pages) {
      expect(html).not.toMatch(/<style[\s>]/);
      expect(html).not.toMatch(/\sstyle="/);
    }
  });

  it("allows the font files, images, and the star count request", () => {
    expect(policy.get("font-src")).toEqual(["https://fonts.gstatic.com"]);
    expect(policy.get("img-src")).toEqual(["'self'", "data:"]);
    expect(policy.get("connect-src")).toEqual([new URL(githubRepoApiUrl).origin]);
  });
});
