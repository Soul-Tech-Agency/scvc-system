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
    expect(issues({ category: null, subcategory: null, unit: null, package_grams: null, name: "" })).toEqual({
      category: "Escolha a categoria.",
      name: "Informe o nome.",
    });
  });

  it("names the type by the category", () => {
    expect(issues({ category: "grain", subcategory: null, unit: "kilogram", package_grams: null, name: "Soja" })).toEqual({
      subcategory: "Escolha a cultura.",
    });
    expect(subcategoryMessage("fuel")).toBe("Escolha o combustível.");
    expect(subcategoryMessage("fertilizer")).toBe("Escolha o tipo.");
  });

  it("accepts only a unit the category or the type allows", () => {
    expect(issues({ category: "grain", subcategory: "soybean", unit: "liter", package_grams: null, name: "Soja" })).toEqual({
      unit: "Escolha a unidade.",
    });
    expect(issues({ category: "fuel", subcategory: "diesel_s10", unit: "kilogram", package_grams: null, name: "Diesel" })).toEqual({
      unit: "Escolha a unidade.",
    });
    expect(issues({ category: "seed", subcategory: "soybean", unit: null, package_grams: 0, name: "Semente" })).toEqual({
      unit: "Escolha a unidade.",
    });
  });

  it("sends no type for Outros and trims the name", () => {
    expect(
      productCreateSchema.parse({
        category: "other",
        subcategory: "x",
        unit: "unit",
        package_grams: null,
        name: "  Lona  ",
      }),
    ).toEqual({ category: "other", subcategory: null, unit: "unit", package_grams: null, name: "Lona" });
    expect(
      productCreateSchema.parse({
        category: "fuel",
        subcategory: "diesel_s10",
        unit: "liter",
        package_grams: null,
        name: "Diesel S10",
      }),
    ).toEqual({ category: "fuel", subcategory: "diesel_s10", unit: "liter", package_grams: null, name: "Diesel S10" });
  });

  it("mirrors the backend's name guard", () => {
    expect(
      issues({ category: "other", subcategory: null, unit: "unit", package_grams: null, name: "a".repeat(201) }),
    ).toEqual({
      name: "O nome deve ter no máximo 200 caracteres.",
    });
    expect(productRenameSchema.safeParse({ name: " ", package_grams: null }).success).toBe(false);
  });

  it("checks the weight of the package only for seeds in kg", () => {
    const seed = { category: "seed", subcategory: "soybean", unit: "kilogram", name: "Semente" };
    const decimals = { invalid: "Use até 3 casas decimais." };

    expect(issues({ ...seed, package_grams: 0 })).toEqual({
      package_grams: "Informe um peso maior que zero, ou deixe em branco.",
    });
    expect(issues({ ...seed, package_grams: decimals, name: "" })).toEqual({
      package_grams: "Use até 3 casas decimais.",
      name: "Informe o nome.",
    });
    expect(productCreateSchema.parse({ ...seed, package_grams: 20_500 }).package_grams).toBe(20_500);
    expect(productCreateSchema.parse({ ...seed, package_grams: null }).package_grams).toBeNull();
    expect(productCreateSchema.parse({ ...seed, unit: "unit", package_grams: decimals }).package_grams).toBeNull();
    expect(productRenameSchema.safeParse({ name: "Semente", package_grams: 0 }).error?.issues[0]?.message).toBe(
      "Informe um peso maior que zero, ou deixe em branco.",
    );
    expect(productRenameSchema.parse({ name: "Semente", package_grams: null })).toEqual({
      name: "Semente",
      package_grams: null,
    });
  });
});
