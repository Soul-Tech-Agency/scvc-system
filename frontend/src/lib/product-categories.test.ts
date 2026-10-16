import { describe, expect, it } from "vitest";

import {
  CROPS,
  PRODUCT_CATEGORIES,
  allowedUnits,
  categoryLabel,
  cropLabel,
  isGrain,
  productCategoryText,
  subcategoryLabel,
} from "./product-categories";

describe("product categories", () => {
  it("bundles the 14 categories in the order of the screens", () => {
    expect(PRODUCT_CATEGORIES.map((category) => category.label)).toEqual([
      "Grãos",
      "Sementes",
      "Fertilizantes",
      "Corretivos de solo",
      "Defensivos agrícolas",
      "Biológicos e inoculantes",
      "Rações e nutrição animal",
      "Saúde animal",
      "Combustíveis",
      "Lubrificantes",
      "Embalagens",
      "Peças e manutenção",
      "EPI",
      "Outros",
    ]);
  });

  it("bundles the 42 crops of the backend, without an Outros", () => {
    expect(CROPS).toHaveLength(42);
    expect(CROPS.some((crop) => crop.value === "other")).toBe(false);
  });

  it("ends every sub-item list but the crops with Outros", () => {
    for (const category of PRODUCT_CATEGORIES) {
      if (category.subcategories === CROPS || category.subcategories.length === 0) continue;
      expect(category.subcategories.at(-1)).toEqual({ value: "other", label: "Outros" });
    }
  });

  it("names the categories, sub-items, and crops, and shows an unknown code as the code", () => {
    expect(categoryLabel("fuel")).toBe("Combustíveis");
    expect(subcategoryLabel("fuel", "diesel_s10")).toBe("Diesel S10");
    expect(subcategoryLabel("grain", "soybean")).toBe("Soja");
    expect(cropLabel("corn")).toBe("Milho");
    expect(categoryLabel("livestock")).toBe("livestock");
    expect(subcategoryLabel("fuel", "hydrogen")).toBe("hydrogen");
    expect(cropLabel("hemp")).toBe("hemp");
  });

  it("writes a product's category and type for a list", () => {
    expect(productCategoryText("fuel", "diesel_s10")).toBe("Combustíveis · Diesel S10");
    expect(productCategoryText("other", null)).toBe("Outros");
    expect(productCategoryText(null, null)).toBeNull();
  });

  it("tells grain apart", () => {
    expect(isGrain("grain")).toBe(true);
    expect(isGrain("seed")).toBe(false);
    expect(isGrain(null)).toBe(false);
  });

  it("gives the units a category or a fuel allows", () => {
    expect(allowedUnits("grain", "soybean")).toEqual(["kilogram"]);
    expect(allowedUnits("seed", "corn")).toEqual(["kilogram", "unit"]);
    expect(allowedUnits("fuel", "diesel_s10")).toEqual(["liter"]);
    expect(allowedUnits("fuel", "lpg")).toEqual(["kilogram"]);
    expect(allowedUnits("fuel", "other")).toEqual(["kilogram", "liter", "unit"]);
    expect(allowedUnits("other", null)).toEqual(["kilogram", "liter", "unit"]);
    expect(allowedUnits("livestock", null)).toEqual([]);
  });
});
