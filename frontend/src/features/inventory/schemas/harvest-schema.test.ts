import { describe, expect, it } from "vitest";

import { harvestCreateSchema, harvestUpdateSchema } from "./harvest-schema";

function issues(schema: typeof harvestCreateSchema | typeof harvestUpdateSchema, values: unknown) {
  const result = schema.safeParse(values);
  return result.success
    ? {}
    : Object.fromEntries(result.error.issues.map((issue) => [issue.path.join("."), issue.message]));
}

describe("harvest schema", () => {
  it("asks for every field", () => {
    expect(issues(harvestCreateSchema, { crop: null, starts_on: "", ends_on: "", name: "" })).toEqual({
      crop: "Escolha a cultura.",
      starts_on: "Informe a data de início.",
      ends_on: "Informe a data final.",
      name: "Informe o nome.",
    });
  });

  it("checks the dates and their order", () => {
    expect(
      issues(harvestCreateSchema, { crop: "soybean", starts_on: "01/09", ends_on: "2026-02-30", name: "Soja" }),
    ).toEqual({
      starts_on: "Data inválida. Use dd/mm/aaaa.",
      ends_on: "Data inválida. Use dd/mm/aaaa.",
    });
    expect(
      issues(harvestUpdateSchema, { starts_on: "2026-04-30", ends_on: "2025-09-01", name: "Soja" }),
    ).toEqual({ ends_on: "A data final não pode ser antes da inicial." });
  });

  it("returns the trimmed values", () => {
    expect(
      harvestCreateSchema.parse({ crop: "soybean", starts_on: "2025-09-01", ends_on: "2025-09-01", name: " Soja 2025 " }),
    ).toEqual({ crop: "soybean", starts_on: "2025-09-01", ends_on: "2025-09-01", name: "Soja 2025" });
  });

  it("sends the type on register only when chosen, and null when cleared in edit", () => {
    const base = { crop: "corn", starts_on: "2026-01-01", ends_on: "2026-08-31", name: "Milho" };
    expect(harvestCreateSchema.parse({ ...base, season: "none" })).not.toHaveProperty("season");
    expect(harvestCreateSchema.parse({ ...base, season: "second" })).toHaveProperty("season", "second");
    const edit = { starts_on: base.starts_on, ends_on: base.ends_on, name: base.name };
    expect(harvestUpdateSchema.parse({ ...edit, season: "none" })).toHaveProperty("season", null);
    expect(harvestUpdateSchema.parse({ ...edit, season: "third" })).toHaveProperty("season", "third");
  });
});
