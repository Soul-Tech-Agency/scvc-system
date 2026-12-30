import { describe, expect, it } from "vitest";

import { NO_MANUAL_DISCOUNTS } from "../lib/manual-discounts";
import {
  OWN_STOCK,
  duplicateCheckBody,
  hasTypedAny,
  keptForAnother,
  manualTicketBody,
  manualTicketDefaults,
  manualTicketIssues,
  needsWeightConfirmation,
  reasonTextIssue,
  singleLine,
  type ManualTicketInput,
} from "./manual-ticket-schema";

const NOW = Date.parse("2026-12-15T15:00:00Z");

function filled(overrides: Partial<ManualTicketInput> = {}): ManualTicketInput {
  return {
    ...manualTicketDefaults("2026-12-15"),
    direction: "inbound",
    product_id: "p1",
    producer: "pj",
    gross_weight_kg: 32_500,
    tare_weight_kg: 14_500,
    second_time: "09:12",
    tractor_plate: "ABC1D23",
    ...overrides,
  };
}

function messages(values: ManualTicketInput): string[] {
  return manualTicketIssues(values, NOW).map((issue) => `${issue.path}: ${issue.message}`);
}

describe("manualTicketIssues", () => {
  it("limits the source document to 60 characters", () => {
    expect(messages(filled({ source_document: "a".repeat(60) }))).toEqual([]);
    expect(messages(filled({ source_document: "a".repeat(61) }))).toEqual([
      "source_document: Use no máximo 60 caracteres.",
    ]);
  });

  it("accepts a ticket with only the weights, the plate, the product, the owner and the date", () => {
    expect(messages(filled())).toEqual([]);
  });

  it("asks for every required question", () => {
    expect(messages(manualTicketDefaults("2026-12-15"))).toEqual([
      "direction: Escolha o sentido.",
      "product_id: Escolha o produto.",
      "producer: Escolha o produtor ou o estoque da companhia.",
      "tractor_plate: Informe a placa do cavalo.",
      "gross_weight_kg: Informe o peso bruto.",
      "tare_weight_kg: Informe a tara.",
      "second_time: Informe a data e a hora da 2ª pesagem.",
    ]);
  });

  it("takes a plate with no letter or number as missing", () => {
    expect(messages(filled({ tractor_plate: " - " }))).toEqual(["tractor_plate: Informe a placa do cavalo."]);
  });

  it("asks for the text of Outro, never for the reason", () => {
    expect(messages(filled({ reason: "" }))).toEqual([]);
    expect(messages(filled({ reason: "other" }))).toEqual(["reason_text: Explique o motivo."]);
  });

  it("applies the weight limits", () => {
    expect(messages(filled({ gross_weight_kg: 100_001 }))).toEqual([
      "gross_weight_kg: O peso bruto não pode passar de 100.000 kg.",
    ]);
    expect(messages(filled({ gross_weight_kg: 100 }))).toEqual([
      "gross_weight_kg: O peso bruto não pode ser menor que a tara.",
    ]);
    expect(messages(filled({ tare_weight_kg: 0 }))).toEqual(["tare_weight_kg: A tara deve ser maior que zero."]);
  });

  it("checks the percentages only on an entry", () => {
    const manual_discounts = { moisture: "101", impurity: "1,2345", burnt: "a", broken: "", damaged: "2" };
    expect(messages(filled({ manual_discounts }))).toEqual([
      "manual_discounts.moisture: Use um percentual de 0 a 100.",
      "manual_discounts.impurity: Use até 3 casas decimais.",
      "manual_discounts.burnt: Use um percentual de 0 a 100.",
    ]);
    expect(messages(filled({ manual_discounts, direction: "outbound" }))).toEqual([]);
    expect(
      messages(filled({ manual_discounts: { ...NO_MANUAL_DISCOUNTS, moisture: "60", impurity: "40,001" } })),
    ).toEqual(["manual_discounts: Os descontos somam mais de 100% do peso líquido."]);
  });

  it("refuses a future weighing, a lone half of the 1ª, and a 2ª before the 1ª", () => {
    expect(messages(filled({ second_time: "12:01" }))).toEqual([
      "second_date: A data da pesagem não pode ser depois de agora.",
    ]);
    expect(messages(filled({ first_time: "08:00" }))).toEqual(["first_date: Informe a data e a hora juntas."]);
    expect(messages(filled({ first_date: "2026-12-15", first_time: "10:00" }))).toEqual([
      "second_date: A 2ª pesagem não pode ser antes da 1ª.",
    ]);
  });

  it("checks the text of Outro", () => {
    expect(reasonTextIssue("  ")).toBe("Explique o motivo.");
    expect(reasonTextIssue("curto")).toBe("Use pelo menos 10 caracteres.");
    expect(reasonTextIssue("a".repeat(10_001))).toBe("Use no máximo 10.000 caracteres.");
    expect(reasonTextIssue("balança\u0007 quebrada")).toBe(
      "O motivo não pode ter quebra de linha nem caracteres de controle.",
    );
    expect(reasonTextIssue("  balança quebrada  ")).toBeNull();
    expect(singleLine("linha um\nlinha dois")).toBe("linha um linha dois");
  });

  it("refuses a sixth trailer plate and ignores blank slots", () => {
    const five = ["A1", "A2", "A3", "A4", "A5"].map((value) => ({ value }));
    expect(messages(filled({ trailer_plates: [...five, { value: "" }] }))).toEqual([]);
    expect(messages(filled({ trailer_plates: [...five, { value: "A6" }] }))).toEqual([
      "trailer_plates: Informe no máximo 5 placas da carreta.",
    ]);
  });

  it("asks for confirmation from 60.000 kg up to the limit", () => {
    expect(needsWeightConfirmation(59_999)).toBe(false);
    expect(needsWeightConfirmation(60_000)).toBe(true);
    expect(needsWeightConfirmation(100_001)).toBe(false);
  });
});

describe("hasTypedAny", () => {
  it("finds a value typed in one of the fields, and takes the starting values as empty", () => {
    const names = ["manual_discounts", "harvest_id", "trailer_plates", "carrier"] as const;
    expect(hasTypedAny(filled({ reason: "paper_ticket" }), names)).toBe(false);
    expect(hasTypedAny(filled({ manual_discounts: { ...NO_MANUAL_DISCOUNTS, moisture: "4" } }), names)).toBe(true);
    expect(hasTypedAny(filled({ harvest_id: "h1" }), names)).toBe(true);
    expect(hasTypedAny(filled({ trailer_plates: [{ value: "" }] }), names)).toBe(true);
    expect(hasTypedAny(filled({ carrier: "c1" }), names)).toBe(true);
  });
});

describe("manualTicketBody", () => {
  it("builds the ADR's body with optional parts left out", () => {
    expect(
      manualTicketBody(
        filled({
          reason: "other",
          reason_text: "  balança sem energia ",
          source_document: " 8841 ",
          tractor_plate: "abc-1d23",
          trailer_plates: [{ value: "def2g34" }, { value: "" }],
          customer: "c1",
          harvest_id: "h1",
        }),
        { weightConfirmed: true, withHarvest: true },
      ),
    ).toEqual({
      direction: "inbound",
      product_id: "p1",
      partners: { producer: "pj", customer: "c1" },
      own_stock: false,
      harvest_id: "h1",
      gross_weight_kg: 32_500,
      tare_weight_kg: 14_500,
      second_weighing_at: "2026-12-15T09:12:00-03:00",
      tractor_plate: "ABC1D23",
      trailer_plates: ["DEF2G34"],
      reason: "other",
      reason_text: "balança sem energia",
      source_document: "8841",
      weight_confirmed: true,
    });
  });

  it("leaves the reason out when none was chosen", () => {
    expect(manualTicketBody(filled({ reason_text: "sobra" }), { weightConfirmed: false, withHarvest: true })).toEqual({
      direction: "inbound",
      product_id: "p1",
      partners: { producer: "pj" },
      own_stock: false,
      harvest_id: null,
      gross_weight_kg: 32_500,
      tare_weight_kg: 14_500,
      second_weighing_at: "2026-12-15T09:12:00-03:00",
      tractor_plate: "ABC1D23",
      weight_confirmed: false,
    });
  });

  it("builds nothing without the plate", () => {
    expect(manualTicketBody(filled({ tractor_plate: "" }), { weightConfirmed: false, withHarvest: true })).toBeNull();
  });

  it("sends the percentages typed on an entry, never the kilograms, and none on an exit", () => {
    const manual_discounts = { ...NO_MANUAL_DISCOUNTS, moisture: "1,50", impurity: "0" };
    const options = { weightConfirmed: false, withHarvest: false };
    expect(manualTicketBody(filled({ manual_discounts }), options)?.manual_discounts).toEqual({ moisture: "1.5" });
    expect(manualTicketBody(filled({ manual_discounts, direction: "outbound" }), options)).not.toHaveProperty(
      "manual_discounts",
    );
  });

  it("sends own stock without a producer and drops a harvest that is not shown", () => {
    const body = manualTicketBody(filled({ producer: OWN_STOCK, harvest_id: "h1" }), {
      weightConfirmed: false,
      withHarvest: false,
    });
    expect(body).toMatchObject({ own_stock: true, partners: {}, harvest_id: null });
  });

  it("keeps direction, product, reason and day for another ticket", () => {
    const next = keptForAnother(filled({ reason: "paper_ticket", second_date: "2026-12-14" }), "2026-12-15");
    expect(next).toMatchObject({
      direction: "inbound",
      product_id: "p1",
      reason: "paper_ticket",
      second_date: "2026-12-14",
      second_time: "",
      producer: null,
      tractor_plate: "",
      gross_weight_kg: null,
    });
  });

  it("checks duplicates only with a plate and a valid time", () => {
    expect(duplicateCheckBody(filled({ tractor_plate: "" }))).toBeNull();
    expect(duplicateCheckBody(filled({ tractor_plate: "abc1d23" }))).toEqual({
      tractor_plate: "ABC1D23",
      direction: "inbound",
      second_weighing_at: "2026-12-15T09:12:00-03:00",
    });
  });
});
