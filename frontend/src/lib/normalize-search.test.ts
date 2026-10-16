import { describe, expect, it } from "vitest";

import { SEARCH_MAX_LENGTH, cleanSearch, normalizeSearch } from "./normalize-search";

describe("cleanSearch", () => {
  it("turns control characters into a space, collapses repeated spaces, and trims", () => {
    expect(cleanSearch("João\nSilva")).toBe("João Silva");
    expect(cleanSearch("  soja\u0000 milho\u007f ")).toBe("soja milho");
    expect(cleanSearch("soja\t\t  milho")).toBe("soja milho");
    expect(cleanSearch("joao    silva")).toBe("joao silva");
  });

  it("turns a blank text into no search", () => {
    expect(cleanSearch("   \t\n")).toBe("");
  });

  it("keeps at most 200 characters, counting each letter once", () => {
    expect(SEARCH_MAX_LENGTH).toBe(200);
    expect(cleanSearch("a".repeat(250))).toHaveLength(200);
    expect(Array.from(cleanSearch("😀".repeat(250)))).toHaveLength(200);
  });

  it("does not end with a space after the cut", () => {
    expect(cleanSearch(`${"a".repeat(199)} b`)).toBe("a".repeat(199));
  });

  it("keeps accents and capitals, which only normalizeSearch removes", () => {
    expect(cleanSearch(" João ")).toBe("João");
    expect(normalizeSearch(" João ")).toBe("joao");
  });
});
