import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { aKeptExit } from "../test/old-exits";
import { manualReverseSentences } from "./manual-reversal";
import { keptText } from "./old-exits";

const MODULE = join(import.meta.dirname, "..");
const NAME = "Safra 2025/26";

describe("a harvest's name inside a sentence", () => {
  it("says the word safra once when the name already has it", () => {
    expect(manualReverseSentences("exit", { used_in_harvest_name: NAME }, null, true)).toContain(
      "O custo sai da Safra 2025/26.",
    );
    const closed = (closed_harvest_name: string | null) =>
      keptText(aKeptExit({ reason: "closed_harvest", closed_harvest_name }));
    expect(closed(NAME)).toBe("A Safra 2025/26 está fechada.");
    expect(closed(null)).toBe("A safra removida está fechada.");
  });

  it("is never written right after the word safra, and quotes are curly, in the inventory screens", () => {
    const wrong = readdirSync(MODULE, { recursive: true, encoding: "utf8" })
      .filter((path) => /\.tsx?$/.test(path) && !/\.test\.tsx?$/.test(path))
      .filter((path) => /safra \$\{|[«»]/i.test(readFileSync(join(MODULE, path), "utf8")));
    expect(wrong).toEqual([]);
  });
});
