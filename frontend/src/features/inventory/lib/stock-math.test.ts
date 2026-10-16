import { describe, expect, it } from "vitest";

import {
  costPerUnit,
  estimatedCost,
  harvestForEntry,
  harvestForExit,
  harvestNameSuggestion,
  isInProgress,
  sameOwner,
  suggestedName,
} from "./stock-math";

const old = { id: "h1", starts_on: "2024-09-01", ends_on: "2025-04-30" };
const current = { id: "h2", starts_on: "2025-09-01", ends_on: "2026-04-30" };

describe("costPerUnit", () => {
  it("divides the total by the quantity in the product's unit, half up", () => {
    expect(costPerUnit(1_830_000, 3_000_000, "liter")).toBe(610);
    expect(costPerUnit(1_000, 3_000, "kilogram")).toBe(333);
    expect(costPerUnit(500, 3, "unit")).toBe(167);
    expect(costPerUnit(0, 1_000, "liter")).toBe(0);
  });

  it("has nothing to show without a positive quantity or a cost", () => {
    expect(costPerUnit(null, 1_000, "liter")).toBeNull();
    expect(costPerUnit(100, null, "liter")).toBeNull();
    expect(costPerUnit(100, 0, "liter")).toBeNull();
  });

  it("stays exact for large numbers", () => {
    expect(costPerUnit(900_719_925_474_099, 1_000, "kilogram")).toBe(900_719_925_474_099);
  });
});

describe("estimatedCost", () => {
  it("takes the average cost out as the backend does, half up", () => {
    expect(estimatedCost({ quantity: 3_000_000, value: 1_830_000 }, 1_200_000)).toBe(732_000);
    expect(estimatedCost({ quantity: 3, value: 100 }, 1)).toBe(33);
    expect(estimatedCost({ quantity: 2, value: 1 }, 1)).toBe(1);
  });

  it("has nothing to estimate without a balance or a quantity", () => {
    expect(estimatedCost(null, 1)).toBeNull();
    expect(estimatedCost({ quantity: 0, value: 0 }, 1)).toBeNull();
    expect(estimatedCost({ quantity: 10, value: 10 }, null)).toBeNull();
  });
});

describe("harvest suggestions", () => {
  it("puts an entry in the harvest whose period contains the date", () => {
    expect(harvestForEntry([current, old], "2025-10-14")).toBe("h2");
    expect(harvestForEntry([current, old], "2025-06-01")).toBeNull();
  });

  it("takes an exit from the most recent harvest that has the whole quantity", () => {
    const available = (id: string | null) => (id === "h2" ? 500 : id === "h1" ? 2_000 : 0);
    expect(harvestForExit([old, current], available, "2025-10-14", 400)).toBe("h2");
    expect(harvestForExit([old, current], available, "2025-10-14", 1_000)).toBe("h1");
    expect(harvestForExit([old, current], available, "2025-10-14", 5_000)).toBeNull();
    expect(harvestForExit([old, current], available, "2024-08-01", 400)).toBeNull();
  });

  it("tells whether a day falls inside a harvest", () => {
    expect(isInProgress(current, "2025-09-01")).toBe(true);
    expect(isInProgress(current, "2026-04-30")).toBe(true);
    expect(isInProgress(current, "2026-05-01")).toBe(false);
  });
});

describe("sameOwner", () => {
  it("compares the same CPF or the CNPJ root", () => {
    expect(sameOwner("52998224725", "529.982.247-25")).toBe(true);
    expect(sameOwner("11222333000181", "11222333000262")).toBe(true);
    expect(sameOwner("12ABC345000101", "12abc345000299")).toBe(true);
    expect(sameOwner("11222333000181", "44555666000100")).toBe(false);
    expect(sameOwner("52998224725", "11222333000181")).toBe(false);
  });
});

describe("names", () => {
  it("cuts the word at the first parenthesis", () => {
    expect(suggestedName("UAN (solução de ureia e nitrato de amônio)")).toBe("UAN");
    expect(suggestedName("Diesel S10")).toBe("Diesel S10");
  });

  it("suggests the harvest name from the crop and the years", () => {
    expect(harvestNameSuggestion("Soja", "2025-09-01", "2026-04-30")).toBe("Soja 2025/26");
    expect(harvestNameSuggestion("Milho", "2025-02-01", "2025-07-31")).toBe("Milho 2025");
    expect(harvestNameSuggestion("Capim Panicum (mombaça, tanzânia)", "2025-01-01", "2025-12-31")).toBe(
      "Capim Panicum 2025",
    );
  });
});
