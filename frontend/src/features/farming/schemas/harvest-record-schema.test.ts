import { describe, expect, it } from "vitest";

import { harvestRecordFormSchema, type HarvestRecordFormInput } from "./harvest-record-schema";

const TODAY = "2026-04-10";

function input(overrides: Partial<HarvestRecordFormInput> = {}): HarvestRecordFormInput {
  return {
    harvest: "h1",
    planting: "p1",
    harvestedOn: "2026-04-02",
    destination: null,
    ticketCode: " 48213 ",
    ticket: null,
    netWeight: 18_000_000,
    netUnit: "kg",
    finalWeight: 17_460_000,
    finalUnit: "kg",
    notes: "  carga\n boa ",
    ...overrides,
  };
}

function messages(overrides: Partial<HarvestRecordFormInput>): Record<string, string> {
  const result = harvestRecordFormSchema(TODAY).safeParse(input(overrides));
  if (result.success) return {};
  return Object.fromEntries(result.error.issues.map((issue) => [String(issue.path[0]), issue.message]));
}

describe("harvestRecordFormSchema", () => {
  it("builds the body in grams with trimmed code and cleaned notes", () => {
    expect(harvestRecordFormSchema(TODAY).parse(input())).toEqual({
      planting_id: "p1",
      harvested_on: "2026-04-02",
      destination_id: null,
      ticket_code: "48213",
      ticket: null,
      net_grams: 18_000_000,
      final_grams: 17_460_000,
      notes: "carga boa",
    });
  });

  it("accepts exactly 100 t and refuses more", () => {
    expect(messages({ netWeight: 100_000_000, finalWeight: 100_000_000 })).toEqual({});
    expect(messages({ netWeight: 100_000_001, finalWeight: 1 })).toEqual({
      netWeight: "O peso não pode passar de 100 toneladas.",
    });
  });

  it("keeps a net weight saved above 100 t editable, but takes no other above it", () => {
    const schema = harvestRecordFormSchema(TODAY, { savedNetGrams: 110_000_000 });
    expect(schema.safeParse(input({ netWeight: 110_000_000, finalWeight: 104_000_000 })).success).toBe(true);
    expect(schema.safeParse(input({ netWeight: 105_000_000, finalWeight: 104_000_000 })).success).toBe(false);
  });

  it("refuses zero, a missing weight, a final above the net, and a future date", () => {
    expect(messages({ netWeight: 0, finalWeight: null })).toEqual({
      netWeight: "O peso deve ser maior que zero.",
      finalWeight: "Informe o peso.",
    });
    expect(messages({ finalWeight: 18_000_001 })).toEqual({
      finalWeight: "O peso final não pode passar do peso líquido.",
    });
    expect(messages({ harvestedOn: "2026-04-11" })).toEqual({ harvestedOn: "A data não pode ser no futuro." });
  });

  it("refuses a ticket code or notes above 200 characters", () => {
    expect(messages({ ticketCode: "a".repeat(201) })).toEqual({ ticketCode: "Use no máximo 200 caracteres." });
    expect(messages({ notes: "a".repeat(10_001) })).toEqual({ notes: "Use no máximo 10.000 caracteres." });
  });
});
