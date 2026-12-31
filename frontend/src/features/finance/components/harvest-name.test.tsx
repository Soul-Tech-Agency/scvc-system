import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it, vi } from "vitest";

import { noCandidateText } from "./contract-link-dialog";
import { rejectionText } from "./harvest-closing-page";
import { noContractText } from "./sale-price-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const FINANCE = join(import.meta.dirname, "..");

describe("a harvest's name inside a sentence", () => {
  it("says the word safra once when the name already has it", () => {
    expect(noCandidateText({ product_name: "Soja", harvest_name: "Safra 2025/26" })).toBe(
      "Nenhum contrato aberto de Soja na Safra 2025/26 com quantidade livre.",
    );
    expect(rejectionText("harvest_not_found", "Soja", "Safra 2025/26")).toBe(
      "A Safra 2025/26 não existe mais no estoque.",
    );
    expect(noContractText("Ana", "Soja 2025/26")).toBe("Nenhum contrato aberto de Ana para a safra Soja 2025/26.");
    expect(noContractText("Ana", null)).toBe("Nenhum contrato aberto de Ana para a Safra removida.");
  });

  it("is never written right after the word safra in the finance screens", () => {
    const repeated = readdirSync(FINANCE, { recursive: true, encoding: "utf8" })
      .filter((path) => /\.tsx?$/.test(path) && !/\.test\.tsx?$/.test(path))
      .filter((path) => /safra \$\{/i.test(readFileSync(join(FINANCE, path), "utf8")));
    expect(repeated).toEqual([]);
  });
});
