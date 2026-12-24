import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import {
  blockAfter,
  contrastRatio,
  parseTokens,
  toHex,
  type Oklch,
} from "@/test/color";

const css = readFileSync(join(import.meta.dirname, "globals.css"), "utf8");
const packageJson = readFileSync(
  join(import.meta.dirname, "..", "..", "package.json"),
  "utf8",
);

const lightTokens = parseTokens(blockAfter(css, ":root {"));
const darkTokens = parseTokens(
  blockAfter(blockAfter(css, "@media screen and (prefers-color-scheme: dark) {"), ":root"),
);

type Pair = readonly [foreground: string, background: string, minimum: number];

const TEXT = 4.5;
const NON_TEXT = 3;

const PAIRS: readonly Pair[] = [
  ["foreground", "background", TEXT],
  ["card-foreground", "card", TEXT],
  ["popover-foreground", "popover", TEXT],
  ["muted-foreground", "background", TEXT],
  ["muted-foreground", "muted", TEXT],
  ["muted-foreground", "card", TEXT],
  ["muted-foreground", "secondary", TEXT],
  ["muted-foreground", "sidebar", TEXT],
  ["primary-foreground", "primary", TEXT],
  ["secondary-foreground", "secondary", TEXT],
  ["accent-foreground", "accent", TEXT],
  ["foreground", "accent", TEXT],
  ["destructive-foreground", "destructive", TEXT],
  ["success-foreground", "success", TEXT],
  ["warning-foreground", "warning", TEXT],
  ["info-foreground", "info", TEXT],
  ["destructive", "destructive-soft", TEXT],
  ["success", "success-soft", TEXT],
  ["warning", "warning-soft", TEXT],
  ["info", "info-soft", TEXT],
  ["paper-foreground", "paper", TEXT],
  ["destructive", "background", TEXT],
  ["destructive", "card", TEXT],
  ["destructive", "muted", TEXT],
  ["primary", "background", TEXT],
  ["primary", "card", TEXT],
  ["grain-foreground", "grain", TEXT],
  ["sidebar-foreground", "sidebar", TEXT],
  ["sidebar-accent-foreground", "sidebar-accent", TEXT],
  ["sidebar-primary-foreground", "sidebar-primary", TEXT],
  ["input", "background", NON_TEXT],
  ["input", "card", NON_TEXT],
  ["ring", "background", NON_TEXT],
  ["ring", "card", NON_TEXT],
  ["sidebar-ring", "sidebar", NON_TEXT],
];

const CHARTS = ["chart-1", "chart-2", "chart-3", "chart-4", "chart-5"];

function token(tokens: Record<string, Oklch>, name: string): Oklch {
  const value = tokens[name];
  if (!value) throw new Error(`Token --${name} is not defined`);
  return value;
}

describe("theme wiring", () => {
  it("answers to the system color scheme on screen only, and prints light", () => {
    expect(css).toContain(
      "@custom-variant dark (@media screen and (prefers-color-scheme: dark));",
    );
    expect(css).toMatch(/color-scheme:\s*light dark;/);
    expect(css).toMatch(/@media print \{\s*:root \{\s*color-scheme: light;/);
    expect(css).not.toMatch(/\.dark\b/);
  });

  it("does not depend on a theme switcher", () => {
    expect(packageJson).not.toContain("next-themes");
  });

  it("defines every light token again for dark", () => {
    const missing = Object.keys(lightTokens).filter(
      (name) => !(name in darkTokens) && name !== "radius",
    );
    expect(missing).toEqual([]);
  });

  it("maps every token to a Tailwind color", () => {
    const themeBlock = blockAfter(css, "@theme inline {");
    const unmapped = Object.keys(lightTokens).filter(
      (name) => !themeBlock.includes(`--color-${name}: var(--${name});`),
    );
    expect(unmapped).toEqual([]);
  });

  it("sets IBM Plex as the sans, heading, and mono families", () => {
    const themeBlock = blockAfter(css, "@theme inline {");
    expect(themeBlock).toContain("--font-sans: var(--font-plex-sans);");
    expect(themeBlock).toContain("--font-heading: var(--font-plex-sans);");
    expect(themeBlock).toContain("--font-mono: var(--font-plex-mono);");
  });

  it("turns off animation under reduced motion", () => {
    const reduced = blockAfter(css, "@media (prefers-reduced-motion: reduce) {");
    expect(reduced).toContain("animation-duration: 0.01ms !important;");
    expect(reduced).toContain("transition-duration: 0.01ms !important;");
  });
});

describe("app icon", () => {
  const icon = readFileSync(join(import.meta.dirname, "icon.svg"), "utf8");

  it("uses the brand colors of the light theme", () => {
    expect(icon).toContain(`fill="${toHex(token(lightTokens, "primary"))}"`);
    expect(icon).toContain(`fill="${toHex(token(lightTokens, "grain"))}"`);
    expect(icon).toContain(`fill="${toHex(token(lightTokens, "primary-foreground"))}"`);
  });
});

describe("color conversion used by the contrast tests", () => {
  it("matches the color a browser resolved for dark --destructive", () => {
    expect(toHex(token(darkTokens, "destructive"))).toBe("#fd736d");
  });
});

describe.each([
  ["light", lightTokens],
  ["dark", darkTokens],
] as const)("contrast in %s mode", (_mode, tokens) => {
  it.each(PAIRS)("%s on %s reaches %f:1", (foreground, background, minimum) => {
    const ratio = contrastRatio(
      token(tokens, foreground),
      token(tokens, background),
    );
    expect(ratio).toBeGreaterThanOrEqual(minimum);
  });

  it.each(CHARTS)("%s marks reach 3:1 on the page and on cards", (name) => {
    const mark = token(tokens, name);
    expect(contrastRatio(mark, token(tokens, "background"))).toBeGreaterThanOrEqual(NON_TEXT);
    expect(contrastRatio(mark, token(tokens, "card"))).toBeGreaterThanOrEqual(NON_TEXT);
  });
});
