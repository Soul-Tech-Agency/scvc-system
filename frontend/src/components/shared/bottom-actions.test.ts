import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

const src = join(import.meta.dirname, "..", "..");
const AT_THE_BOTTOM = /(?<![\w-])(?:[\w-]+:)*bottom-0(?![\w-])/;
const STAYS_IN_VIEW = /(?<![\w-])(?:[\w-]+:)*(?:sticky|fixed)(?![\w-])/;

function elementsAtTheBottom(folder: string) {
  return readdirSync(join(src, folder), { recursive: true, encoding: "utf8" })
    .filter((file) => file.endsWith(".tsx") && !file.endsWith(".test.tsx"))
    .flatMap((file) => {
      const source = readFileSync(join(src, folder, file), "utf8");
      return source
        .split(/(?=<[A-Za-z])/)
        .filter((element) => AT_THE_BOTTOM.test(element) && STAYS_IN_VIEW.test(element))
        .map((element) => ({ file: join(folder, file), element }));
    });
}

describe("bars at the bottom of a page", () => {
  it("all carry data-bottom-actions, so the bottom bar never stacks with them", () => {
    const found = [...elementsAtTheBottom("features"), ...elementsAtTheBottom("components/shared")].filter(
      ({ file, element }) =>
        !element.startsWith("<SheetFooter") && !file.endsWith("bottom-bar.tsx") && !file.endsWith("chart-preview-panel.tsx"),
    );

    expect(found.length).toBeGreaterThan(10);
    expect(found.filter(({ element }) => !element.includes("data-bottom-actions")).map(({ file }) => file)).toEqual([]);
    expect(found.filter(({ element }) => element.includes("max-sm:bottom-0")).map(({ file }) => file)).toEqual([]);
  });
});
