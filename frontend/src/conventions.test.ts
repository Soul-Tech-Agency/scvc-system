import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

import { describe, expect, it } from "vitest";

const SRC = import.meta.dirname;
const ROOT = join(SRC, "..");

function filesUnder(directory: string): string[] {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name);
    return statSync(path).isDirectory() ? filesUnder(path) : [path];
  });
}

const sources = filesUnder(SRC).filter(
  (path) =>
    /\.(ts|tsx)$/.test(path) &&
    !/\.test\.(ts|tsx)$/.test(path) &&
    !path.includes(`${join("src", "test")}`) &&
    !path.endsWith(join("lib", "api", "schema.ts")),
);

const appSources = sources.filter(
  (path) => !path.includes(join("components", "ui")),
);

function offenders(files: string[], pattern: RegExp): string[] {
  return files
    .filter((path) => pattern.test(readFileSync(path, "utf8")))
    .map((path) => relative(ROOT, path));
}

describe("conventions in the code", () => {
  it("uses colors only from the theme tokens", () => {
    const hardCoded =
      /#[0-9a-fA-F]{3,8}\b|\b(?:rgb|rgba|hsl|hsla|oklch|lab|lch)\(|\[#|\b(?:bg|text|border|ring|fill|stroke|from|to|via)-(?:white|black|slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)(?:-\d{2,3})?\b/;

    expect(offenders(appSources, hardCoded)).toEqual([]);
  });

  it("uses no arbitrary pixel sizes outside the generated components", () => {
    const arbitrary = /\b(?:w|h|min-w|max-w|min-h|max-h|size|gap|p|px|py|m|mx|my|top|left|right|bottom|text)-\[\d+(?:px|rem)\]/;

    expect(offenders(appSources, arbitrary)).toEqual([]);
  });

  it("never injects raw HTML", () => {
    expect(offenders(sources, /dangerouslySetInnerHTML/)).toEqual([]);
  });

  it("keeps no inline comments", () => {
    const comment = /^\s*\/\/(?!\s*@ts-)|\{\/\*|\/\*\*?[^*]/m;

    expect(
      offenders(
        sources.filter((path) => !path.endsWith(join("components", "ui", "sidebar.tsx"))),
        comment,
      ),
    ).toEqual([]);
  });

  it("touches localStorage only for the active company", () => {
    const storageUsers = offenders(sources, /localStorage/).filter(
      (path) => !path.endsWith(join("lib", "active-company.ts")),
    );

    expect(storageUsers).toEqual([]);
  });

  it("has NEXT_PUBLIC_API_URL as the only public environment variable", () => {
    const names = new Set<string>();
    for (const path of [...sources, join(ROOT, "next.config.ts")]) {
      for (const match of readFileSync(path, "utf8").matchAll(/NEXT_PUBLIC_[A-Z0-9_]+/g)) {
        names.add(match[0]);
      }
    }
    for (const match of readFileSync(join(ROOT, ".env.example"), "utf8").matchAll(
      /^(NEXT_PUBLIC_[A-Z0-9_]+|[A-Z][A-Z0-9_]*)=/gm,
    )) {
      names.add(match[1]);
    }

    expect([...names]).toEqual(["NEXT_PUBLIC_API_URL"]);
  });

  it("starts every logged-in page fresh on a new navigation", () => {
    const pages = sources.filter(
      (path) => path.includes(join("app", "(app)")) && path.endsWith("page.tsx"),
    );
    const stale = pages
      .filter((path) => {
        const text = readFileSync(path, "utf8");
        const wrapped = text.match(/^ {2}return (?:\(\n {4})?<FreshPage>/gm)?.length ?? 0;
        const rendered = text.match(/^ {2}return [(<]/gm)?.length ?? 0;
        return rendered === 0 || wrapped !== rendered;
      })
      .map((path) => relative(ROOT, path));

    expect(pages.length).toBeGreaterThan(0);
    expect(stale).toEqual([]);
  });

  it("fetches data only through the typed client", () => {
    const rawFetch = /(?<![\w.])fetch\(/;

    expect(offenders(appSources, rawFetch)).toEqual([]);
  });
});
