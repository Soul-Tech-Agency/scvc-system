import { describe, expect, it } from "vitest";

import { aHarvest } from "@/test/factories";

import { filterOptions } from "./option-combobox";
import { pickHarvestInProgress } from "./planting-picker";

describe("pickHarvestInProgress", () => {
  const soy = aHarvest({ id: "soy", starts_on: "2025-09-01", ends_on: "2026-04-30" });
  const corn = aHarvest({ id: "corn", starts_on: "2026-01-01", ends_on: "2026-08-31" });

  it("takes the one in progress that started last", () => {
    expect(pickHarvestInProgress([soy, corn], "2026-02-01")?.id).toBe("corn");
    expect(pickHarvestInProgress([soy, corn], "2025-10-01")?.id).toBe("soy");
  });

  it("takes the latest when none is in progress", () => {
    expect(pickHarvestInProgress([soy, corn], "2027-01-01")?.id).toBe("corn");
  });
});

describe("filterOptions", () => {
  it("also matches the option's keywords", () => {
    const options = [{ value: "a", label: "Talhão A", keywords: "Paraúna" }, { value: "b", label: "Talhão B" }];
    expect(filterOptions(options, "parauna").map((option) => option.value)).toEqual(["a"]);
  });
});
