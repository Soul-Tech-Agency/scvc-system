import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { PAGE_COLORS } from "@/lib/brand";
import { blockAfter, parseTokens, toHex } from "@/test/color";

import manifest from "./manifest";

const css = readFileSync(join(import.meta.dirname, "globals.css"), "utf8");
const root = join(import.meta.dirname, "..", "..");

describe("the installed app", () => {
  it("opens at the home, full screen, in the page's colors", () => {
    const light = parseTokens(blockAfter(css, ":root {"));
    const dark = parseTokens(blockAfter(blockAfter(css, "@media screen and (prefers-color-scheme: dark) {"), ":root"));

    expect(PAGE_COLORS).toEqual({ light: toHex(light.background), dark: toHex(dark.background) });
    expect(manifest()).toMatchObject({
      start_url: "/",
      scope: "/",
      display: "standalone",
      background_color: PAGE_COLORS.light,
      theme_color: PAGE_COLORS.light,
    });
  });

  it("has every icon in the size it says", () => {
    for (const { src, sizes } of manifest().icons ?? []) {
      const file = join(root, "public", src);
      expect(existsSync(file)).toBe(true);
      const png = readFileSync(file);
      expect(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`).toBe(sizes);
    }
  });
});
