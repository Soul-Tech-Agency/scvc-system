import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { anEntryReversal } from "../test/factories";
import { blockerText, entryIdentity } from "./entry-reversal";
import { harvestLabel } from "./refused-loads";
import { linkChips } from "./scale-removal";

const MODULE = join(import.meta.dirname, "..");
const NAME = "Safra 2025/26";

describe("a harvest's name inside a sentence", () => {
  it("says the word safra once when the name already has it", () => {
    expect(harvestLabel({ harvest_id: "h", harvest_name: NAME })).toBe(NAME);
    expect(entryIdentity(anEntryReversal({ harvest_name: NAME }))).toContain(" · Safra 2025/26 · ");
    const blocked = (harvest_name: string | null) =>
      blockerText({ kind: "closed_harvest", harvest_id: "h", harvest_name, month: null }, true);
    expect(blocked(NAME)).toMatch(/^A Safra 2025\/26 está fechada\./);
    expect(blocked(null)).toMatch(/^A safra desta entrada está fechada\./);
    const chips = (kind: "harvest_closing" | "closed_harvest") =>
      linkChips({ kind, reference: NAME, record_id: null, detail: null });
    expect(chips("harvest_closing")).toEqual(["Fechamento da Safra 2025/26"]);
    expect(chips("closed_harvest")).toEqual(["Safra 2025/26 fechada"]);
  });

  it("is never written right after the word safra, and quotes are curly, in the weighing screens", () => {
    const wrong = readdirSync(MODULE, { recursive: true, encoding: "utf8" })
      .filter((path) => /\.tsx?$/.test(path) && !/\.test\.tsx?$/.test(path))
      .filter((path) => /safra \$\{|[«»]/i.test(readFileSync(join(MODULE, path), "utf8")));
    expect(wrong).toEqual([]);
  });
});
