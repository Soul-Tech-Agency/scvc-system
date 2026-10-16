import { describe, expect, it } from "vitest";

import {
  productCreateSchema,
  productRenameSchema,
  subcategoryMessage,
  type ProductCreateInput,
} from "./product-schema";

function issues(values: ProductCreateInput) {
  const result = productCreateSchema.safeParse(values);
  return result.success
    ? {}
    : Object.fromEntries(result.error.issues.map((issue) => [issue.path.join("."), issue.message]));
}

describe("product schema", () => {
  it("reports every missing choice at once", () => {
    expect(issues({ category: null, subcategory: null, unit: null, name: "" })).toEqual({
      category: "Escolha a categoria.",
      name: "Informe o nome.",
    });
  });

  it("names the type by the category", () => {
    expect(issues({ category: "grain", subcategory: null, unit: "kilogram", name: "Soja" })).toEqual({
      subcategory: "Escolha a cultura.",
    });
    expect(subcategoryMessage("fuel")).toBe("Escolha o combustível.");
    expect(subcategoryMessage("fertilizer")).toBe("Escolha o tipo.");
  });

  it("accepts only a unit the category or the type allows", () => {
    expect(issues({ category: "grain", subcategory: "soybean", unit: "liter", name: "Soja" })).toEqual({
      unit: "Escolha a unidade.",
    });
    expect(issues({ category: "fuel", subcategory: "diesel_s10", unit: "kilogram", name: "Diesel" })).toEqual({
      unit: "Escolha a unidade.",
    });
    expect(issues({ category: "seed", subcategory: "soybean", unit: null, name: "Semente" })).toEqual({
      unit: "Escolha a unidade.",
    });
  });

  it("sends no type for Outros and trims the name", () => {
    expect(
      productCreateSchema.parse({ category: "other", subcategory: "x", unit: "unit", name: "  Lona  " }),
    ).toEqual({ category: "other", subcategory: null, unit: "unit", name: "Lona" });
    expect(
      productCreateSchema.parse({ category: "fuel", subcategory: "diesel_s10", unit: "liter", name: "Diesel S10" }),
    ).toEqual({ category: "fuel", subcategory: "diesel_s10", unit: "liter", name: "Diesel S10" });
  });

  it("mirrors the backend's name guard", () => {
    expect(issues({ category: "other", subcategory: null, unit: "unit", name: "a".repeat(201) })).toEqual({
      name: "O nome deve ter no máximo 200 caracteres.",
    });
    expect(productRenameSchema.safeParse({ name: " " }).success).toBe(false);
  });
});
