import { describe, expect, it } from "vitest";

import { EMPTY_ITEM, applicationFormSchema, cleanNotes, type ApplicationFormInput } from "./application-schema";

const TODAY = "2025-11-20";

function input(overrides: Partial<ApplicationFormInput> = {}): ApplicationFormInput {
  return {
    harvest: "h",
    planting: "p",
    plantedArea: 2_420_000,
    startedOn: "2025-11-10",
    endedOn: "",
    appliedArea: 2_420_000,
    areaTyped: false,
    operation: "none",
    machine: "none",
    areaPerPump: null,
    notes: "",
    doseAreaUnit: "alqueire_paulista",
    items: [{ ...EMPTY_ITEM, product: "d", productUnit: "liter", doseUnit: "ml", dose: 100 }],
    ...overrides,
  };
}

function messages(values: ApplicationFormInput): string[] {
  const result = applicationFormSchema(TODAY).safeParse(values);
  return result.success ? [] : result.error.issues.map((issue) => issue.message);
}

describe("applicationFormSchema", () => {
  it("sends the suggested quantity when nothing was typed", () => {
    const result = applicationFormSchema(TODAY).parse(input({ notes: "  linha\n\nnova  " }));
    expect(result).toEqual({
      planting_id: "p",
      started_on: "2025-11-10",
      applied_area_m2: 2_420_000,
      notes: "linha nova",
      items: [{ product_id: "d", dose_per_area: 100, dose_area_unit: "alqueire_paulista", quantity: 10_000 }],
    });
  });

  it("refuses an area above the planted one, a product twice, and missing doses", () => {
    expect(
      messages(
        input({
          appliedArea: 2_420_001,
          items: [
            { ...EMPTY_ITEM, product: "d", dose: 100 },
            { ...EMPTY_ITEM, product: "d", dose: null },
          ],
        }),
      ),
    ).toEqual([
      "A área aplicada não pode passar da área plantada.",
      "Este produto já está na aplicação.",
      "Informe a dose.",
      "Informe a quantidade usada.",
    ]);
  });

  it("collapses control characters in the notes", () => {
    expect(cleanNotes("a\u0007\tb")).toBe("a b");
  });
});
