import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { blockAfter, contrastRatio, parseTokens, toHex, type Oklch } from "@/test/color";

const css = readFileSync(join(import.meta.dirname, "globals.css"), "utf8");

const lightTokens = parseTokens(blockAfter(css, ":root {"));
const darkTokens = parseTokens(
  blockAfter(blockAfter(css, "@media screen and (prefers-color-scheme: dark) {"), ":root"),
);

type Rgb = [number, number, number];

const TEXT = 4.5;
const NON_TEXT = 3;
const INPUT_TINT = 0.3;

function token(tokens: Record<string, Oklch>, name: string): Oklch {
  const value = tokens[name];
  if (!value) throw new Error(`Token --${name} is not defined`);
  return value;
}

function toRgb(color: Oklch): Rgb {
  const hex = toHex(color);
  return [1, 3, 5].map((start) => Number.parseInt(hex.slice(start, start + 2), 16)) as Rgb;
}

function over(top: Rgb, alpha: number, base: Rgb): Rgb {
  return top.map((channel, index) => channel * alpha + base[index] * (1 - alpha)) as Rgb;
}

function relativeLuminance(color: Rgb): number {
  const [red, green, blue] = color.map((channel) => {
    const value = channel / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function ratio(first: Rgb, second: Rgb): number {
  const [lighter, darker] = [relativeLuminance(first), relativeLuminance(second)].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
}

const MODES = [
  ["light", lightTokens],
  ["dark", darkTokens],
] as const;

describe.each(MODES)("text on the popover and dialog surface in %s mode", (_mode, tokens) => {
  it.each(["foreground", "muted-foreground", "destructive", "success", "warning", "info", "primary"])(
    "%s reaches 4.5:1",
    (name) => {
      const popover = token(tokens, name === "foreground" ? "popover-foreground" : name);
      expect(contrastRatio(popover, token(tokens, "popover"))).toBeGreaterThanOrEqual(TEXT);
    },
  );

  it("the focus ring and the input border reach 3:1", () => {
    expect(contrastRatio(token(tokens, "ring"), token(tokens, "popover"))).toBeGreaterThanOrEqual(NON_TEXT);
    expect(contrastRatio(token(tokens, "input"), token(tokens, "popover"))).toBeGreaterThanOrEqual(NON_TEXT);
  });
});

describe("text on a field's tinted surface (bg-input/30 in dark mode)", () => {
  const surface = (base: string, layers = 1) => {
    const input = toRgb(token(darkTokens, "input"));
    let color = toRgb(token(darkTokens, base));
    for (let layer = 0; layer < layers; layer += 1) color = over(input, INPUT_TINT, color);
    return color;
  };

  it("keeps the text of a field on the page at 4.5:1", () => {
    expect(ratio(toRgb(token(darkTokens, "foreground")), surface("background"))).toBeGreaterThanOrEqual(TEXT);
    expect(ratio(toRgb(token(darkTokens, "muted-foreground")), surface("background"))).toBeGreaterThanOrEqual(TEXT);
    expect(ratio(toRgb(token(darkTokens, "destructive")), surface("background"))).toBeGreaterThanOrEqual(TEXT);
  });

  it("keeps the placeholder of a field on a dialog at 4.5:1", () => {
    expect(ratio(toRgb(token(darkTokens, "muted-foreground")), surface("popover"))).toBeGreaterThanOrEqual(TEXT);
  });

  it("keeps the typed text of an invalid field on a dialog or popover at 4.5:1 (the field does not tint its text red)", () => {
    expect(ratio(toRgb(token(darkTokens, "foreground")), surface("popover"))).toBeGreaterThanOrEqual(TEXT);
  });

  it("keeps muted text of a select inside an input group at 4.5:1 (the select adds no tint of its own)", () => {
    expect(ratio(toRgb(token(darkTokens, "muted-foreground")), surface("background", 1))).toBeGreaterThanOrEqual(TEXT);
  });
});

describe("the amber marker and the chart amber, changed with the sidebar", () => {
  it.each(MODES)("the active marker of the sidebar reaches 3:1 on the sidebar and on the active item in %s mode", (_mode, tokens) => {
    expect(contrastRatio(token(tokens, "sidebar-primary"), token(tokens, "sidebar"))).toBeGreaterThanOrEqual(NON_TEXT);
    expect(contrastRatio(token(tokens, "sidebar-primary"), token(tokens, "sidebar-accent"))).toBeGreaterThanOrEqual(NON_TEXT);
  });

  it.each(MODES)("the amber chart mark reaches 3:1 on the page, the card, and the popover in %s mode", (_mode, tokens) => {
    for (const surface of ["background", "card", "popover"]) {
      expect(contrastRatio(token(tokens, "chart-2"), token(tokens, surface))).toBeGreaterThanOrEqual(NON_TEXT);
    }
  });

  it("keeps the brand grain for the brand mark, apart from the darker marker of the light sidebar", () => {
    expect(token(lightTokens, "grain")[0]).toBeGreaterThan(token(lightTokens, "sidebar-primary")[0]);
    expect(token(lightTokens, "chart-2")[0]).toBeLessThan(token(lightTokens, "grain")[0]);
  });
});

describe.each(MODES)("the look of an app in %s mode", (_mode, tokens) => {
  it.each([
    ["primary", "accent"],
    ["secondary-foreground", "secondary"],
    ["foreground", "secondary"],
    ["muted-foreground", "card"],
    ["foreground", "card"],
  ])("%s on %s reaches 4.5:1", (text, surface) => {
    expect(contrastRatio(token(tokens, text), token(tokens, surface))).toBeGreaterThanOrEqual(TEXT);
  });

  it("the outline of an active filter reaches 3:1 on its own fill and on the page", () => {
    expect(contrastRatio(token(tokens, "primary"), token(tokens, "accent"))).toBeGreaterThanOrEqual(NON_TEXT);
    expect(contrastRatio(token(tokens, "primary"), token(tokens, "background"))).toBeGreaterThanOrEqual(NON_TEXT);
  });
});

describe("the shape of the surfaces", () => {
  it("keeps an edge where shadows are not drawn: high contrast and paper", () => {
    const surface = blockAfter(css, "@utility surface {");
    expect(surface).toContain("border: 1px solid transparent");
    expect(blockAfter(surface, "@media print {")).toContain("border-color: var(--border)");
  });

  it("shows the focus in high contrast, where the ring is not drawn", () => {
    const forced = blockAfter(css, "@media (forced-colors: active) {");
    expect(blockAfter(forced, ":focus-visible {")).toContain("outline: 2px solid Highlight");
  });

  it("draws the dark card with a line, not with a shadow that cannot be seen", () => {
    expect(css).toMatch(/--elevation-card: 0 0 0 1px color-mix\(in oklch, var\(--border\)/);
  });
});

const NARROWED_DIALOG = /<DialogContent\b(?:(?!\s<\/?[A-Za-z])[\s\S])*?max-sm:(max-)?w-\[/;

describe("dialogs on the phone", () => {
  it("reads the whole opening tag, past the arrows of its handlers", () => {
    const tag = (className: string) =>
      `<DialogContent onOpenAutoFocus={(event) => event.preventDefault()} className="${className}">\n  <DialogHeader>`;
    expect(tag("max-sm:w-[20rem]")).toMatch(NARROWED_DIALOG);
    expect(tag("sm:max-w-md")).not.toMatch(NARROWED_DIALOG);
    expect(`${tag("sm:max-w-md")}<p className="max-sm:w-[20rem]" />`).not.toMatch(NARROWED_DIALOG);
  });

  it("lets every dialog reach both edges: no screen narrows its own", () => {
    const source = join(import.meta.dirname, "..");
    const narrowed = readdirSync(source, { recursive: true, encoding: "utf8" })
      .filter((path) => path.endsWith(".tsx") && !path.endsWith(".test.tsx"))
      .filter((path) => NARROWED_DIALOG.test(readFileSync(join(source, path), "utf8")));
    expect(narrowed).toEqual([]);
  });
});
