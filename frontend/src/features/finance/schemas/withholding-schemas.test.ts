import { describe, expect, it } from "vitest";

import { HARVEST_ID, PRODUCER_ID, SOY_ID, sacks } from "../test/factories";
import { INSTALLMENT_MESSAGES } from "./installments-schema";
import { purchaseFormSchema, EMPTY_PRICE, type PurchaseFormInput } from "./purchase-schema";
import { purchaseWithholdingSchema } from "./purchase-withholding-schema";
import { changedSettings, producerWithholdingDefaults, producerWithholdingSchema } from "./producer-withholding-schema";
import { dueDayOf, withholdingTaxFormSchema, type WithholdingTaxFormInput } from "./withholding-tax-schema";

const TODAY = "2026-03-10";
const funrural = { tax_id: "f", name: "Funrural", rate: "1.63" };

function issues(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [issue.path.join("."), issue.message]));
}

function taxInput(overrides: Partial<WithholdingTaxFormInput> = {}): WithholdingTaxFormInput {
  return {
    name: " Funrural ",
    rate: "1.63",
    rateReason: "",
    withheldByDefault: "true",
    payee: "p1",
    dueDay: "20",
    dueDayAdjustment: "previous_business_day",
    active: true,
    stopReason: "",
    ...overrides,
  };
}

function purchaseInput(overrides: Partial<PurchaseFormInput> = {}): PurchaseFormInput {
  return {
    ...EMPTY_PRICE,
    producer: PRODUCER_ID,
    product: SOY_ID,
    harvest: HARVEST_ID,
    quantity: sacks(500),
    unit: "sc",
    date: TODAY,
    time: "11:00",
    producerNote: "here",
    noWithholdingConfirmed: false,
    pricing: "spot",
    boardPrice: "bp1",
    boardPricePrice: 6_000,
    premium: 0,
    payment: "single",
    installments: [{ due_on: TODAY, amount: null }],
    withholdings: null,
    usualTaxes: [],
    withholdingReason: "",
    ...overrides,
  };
}

describe("withholdingTaxFormSchema", () => {
  const schema = withholdingTaxFormSchema({ payeeRequired: true });

  it("builds the tax with the rate as a decimal string (AC-1)", () => {
    expect(schema.parse(taxInput())).toEqual({
      name: "Funrural",
      rate: "1.63",
      withheld_by_default: true,
      payee_id: "p1",
      due_day: 20,
      due_day_adjustment: "previous_business_day",
      active: true,
    });
    expect(schema.parse(taxInput({ withheldByDefault: "false", rate: "2" })).withheld_by_default).toBe(false);
    expect(schema.parse(taxInput({ dueDayAdjustment: "none" })).due_day_adjustment).toBe("none");
  });

  it("asks for each field with the spec's words", () => {
    const result = schema.safeParse(
      taxInput({ name: "  ", rate: null, withheldByDefault: null, payee: null, dueDay: "" }),
    );
    expect(issues(result)).toEqual({
      name: "Informe o nome do imposto.",
      rate: "Informe o percentual.",
      withheldByDefault: "Escolha como as compras novas começam.",
      payee: "Escolha a quem o imposto é pago.",
      dueDay: "Informe um dia de 1 a 31.",
    });
  });

  it("refuses a rate of 0, above 100, or with more than two places, and a day out of 1 to 31", () => {
    const range = "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";
    expect(issues(schema.safeParse(taxInput({ rate: "0" }))).rate).toBe(range);
    expect(issues(schema.safeParse(taxInput({ rate: "100.01" }))).rate).toBe(range);
    expect(issues(schema.safeParse(taxInput({ rate: { invalid: range } }))).rate).toBe(range);
    expect(issues(schema.safeParse(taxInput({ dueDay: "0" }))).dueDay).toBe("Informe um dia de 1 a 31.");
    expect(issues(schema.safeParse(taxInput({ dueDay: "32" }))).dueDay).toBe("Informe um dia de 1 a 31.");
    expect(issues(schema.safeParse(taxInput({ name: "a".repeat(201) }))).name).toBe("Use no máximo 200 caracteres.");
    expect(dueDayOf("31")).toBe(31);
    expect(dueDayOf("1")).toBe(1);
  });

  it("asks why the rate changed, only when it did", () => {
    const edit = withholdingTaxFormSchema({ payeeRequired: true, savedRate: "1.63" });
    expect(edit.parse(taxInput())).not.toHaveProperty("rate_reason");
    expect(issues(edit.safeParse(taxInput({ rate: "1.5" })))).toEqual({
      rateReason: "Diga por que o percentual mudou.",
    });
    expect(edit.parse(taxInput({ rate: "1.5", rateReason: "Nova lei do Funrural" }))).toMatchObject({
      rate: "1.50",
      rate_reason: "Nova lei do Funrural",
    });
  });

  it("asks why the tax stops being withheld, only when it does", () => {
    const on = { withheld_by_default: true, active: true };
    const edit = withholdingTaxFormSchema({ payeeRequired: true, saved: on });
    expect(edit.parse(taxInput())).not.toHaveProperty("withholding_reason");
    for (const stopped of [{ active: false }, { withheldByDefault: "false" }] as const) {
      expect(issues(edit.safeParse(taxInput(stopped)))).toEqual({
        stopReason: "Diga por que o imposto deixa de ser retido.",
      });
      expect(edit.parse(taxInput({ ...stopped, stopReason: " Lei nova dispensou " })).withholding_reason).toBe(
        "Lei nova dispensou",
      );
    }
    const turnedOn = withholdingTaxFormSchema({
      payeeRequired: true,
      saved: { withheld_by_default: false, active: false },
    });
    expect(turnedOn.parse(taxInput())).not.toHaveProperty("withholding_reason");
  });

  it("does not ask for the payee when the member cannot choose one", () => {
    const result = withholdingTaxFormSchema({ payeeRequired: false }).parse(taxInput({ payee: null }));
    expect(result.payee_id).toBeNull();
  });
});

describe("purchaseFormSchema with taxes", () => {
  const schema = purchaseFormSchema(() => Date.parse(`${TODAY}T23:00:00-03:00`));

  it("sends the checked taxes, empty when none, and nothing when they were not shown", () => {
    expect(schema.parse(purchaseInput({ withholdings: [funrural] })).withholding_tax_ids).toEqual(["f"]);
    expect(schema.parse(purchaseInput({ withholdings: [] })).withholding_tax_ids).toEqual([]);
    expect(schema.parse(purchaseInput()).withholding_tax_ids).toBeUndefined();
  });

  it("asks why a usual tax is left out, except without a note", () => {
    const leftOut = purchaseInput({ withholdings: [], usualTaxes: [funrural] });
    expect(issues(schema.safeParse(leftOut))).toEqual({
      withholdingReason: "Diga por que esta compra fica sem o imposto.",
    });
    expect(schema.parse({ ...leftOut, withholdingReason: "Produtor isento por liminar" })).toMatchObject({
      withholding_tax_ids: [],
      withholding_reason: "Produtor isento por liminar",
    });
    expect(
      schema.parse({ ...leftOut, producerNote: "without", noWithholdingConfirmed: true }),
    ).not.toHaveProperty("withholding_reason");
  });

  it("asks whether there is a note, and tells the note yet to come apart", () => {
    expect(issues(schema.safeParse(purchaseInput({ producerNote: null })))).toEqual({
      producerNote: "Diga se a compra tem nota do produtor.",
    });
    expect(schema.parse(purchaseInput({ producerNote: "coming", withholdings: [funrural] }))).toMatchObject({
      producer_note: "note_to_come",
      withholding_tax_ids: ["f"],
    });
  });

  it("withholds nothing without a note, once confirmed, with the parcelas on the gross", () => {
    const without = purchaseInput({
      producerNote: "without",
      withholdings: [funrural],
      payment: "installments",
      installments: [{ due_on: TODAY, amount: 3_000_000 }],
    });
    expect(issues(schema.safeParse(without))).toEqual({
      noWithholdingConfirmed: "Confirme que não haverá retenção de Funrural.",
    });
    expect(schema.parse({ ...without, noWithholdingConfirmed: true })).toMatchObject({
      producer_note: "without_note",
      withholding_tax_ids: [],
      installments: [{ due_on: TODAY, amount: 3_000_000 }],
    });
  });

  it("refuses rates that reach 100% together (AC-8)", () => {
    const result = schema.safeParse(
      purchaseInput({
        withholdings: [
          { tax_id: "a", name: "A", rate: "60" },
          { tax_id: "b", name: "B", rate: "40" },
        ],
      }),
    );
    expect(issues(result).withholdings).toBe("Os impostos retidos somam 100% ou mais do valor da compra.");
  });

  it("makes the installments add up to the net value (AC-7)", () => {
    const wrong = schema.safeParse(
      purchaseInput({
        withholdings: [funrural],
        payment: "installments",
        installments: [
          { due_on: "2026-04-10", amount: 1_500_000 },
          { due_on: "2026-05-10", amount: 1_500_000 },
        ],
      }),
    );
    expect(issues(wrong)["installments.root"]).toBe(INSTALLMENT_MESSAGES.sum(2_951_100));
    const right = schema.parse(
      purchaseInput({
        withholdings: [funrural],
        payment: "installments",
        installments: [
          { due_on: "2026-04-10", amount: 1_475_550 },
          { due_on: "2026-05-10", amount: 1_475_550 },
        ],
      }),
    );
    expect(right.installments).toHaveLength(2);
  });
});

describe("purchaseWithholdingSchema", () => {
  const unanswered = { producerNote: null, noWithholdingConfirmed: false, withholdingReason: "" };

  it("sends the note only when it changed, and no tax without a note once confirmed", () => {
    const schema = purchaseWithholdingSchema({ gross: 3_000_000, split: true, savedNote: "with_note", expected: [funrural] });
    const input = {
      producerNote: "without_note" as const,
      noWithholdingConfirmed: true,
      withholdings: [funrural],
      withholdingReason: "",
      installments: [{ due_on: "2026-04-10", amount: 3_000_000 }],
    };
    expect(schema.parse(input)).toEqual({
      producer_note: "without_note",
      withholding_tax_ids: [],
      installments: [{ due_on: "2026-04-10", amount: 3_000_000 }],
    });
    expect(issues(schema.safeParse({ ...input, noWithholdingConfirmed: false }))).toEqual({
      noWithholdingConfirmed: "Confirme que não haverá retenção de Funrural.",
    });
    expect(
      schema.parse({
        ...input,
        producerNote: "with_note",
        installments: [{ due_on: "2026-04-10", amount: 2_951_100 }],
      }),
    ).toEqual({ withholding_tax_ids: ["f"], installments: [{ due_on: "2026-04-10", amount: 2_951_100 }] });
  });

  it("sends the whole list of taxes and, only with several parcelas, the new ones", () => {
    const single = purchaseWithholdingSchema({ gross: 3_000_000, split: false, savedNote: null, expected: [] });
    expect(single.parse({ ...unanswered, withholdings: [], installments: [] })).toEqual({ withholding_tax_ids: [] });
    const split = purchaseWithholdingSchema({ gross: 3_000_000, split: true, savedNote: null, expected: [] });
    expect(
      split.parse({
        ...unanswered,
        withholdings: [],
        installments: [
          { due_on: "2026-04-10", amount: 1_500_000 },
          { due_on: "2026-05-10", amount: 1_500_000 },
        ],
      }),
    ).toEqual({
      withholding_tax_ids: [],
      installments: [
        { due_on: "2026-04-10", amount: 1_500_000 },
        { due_on: "2026-05-10", amount: 1_500_000 },
      ],
    });
  });

  it("asks why a tax leaves, and sends the reason only then", () => {
    const schema = purchaseWithholdingSchema({ gross: 3_000_000, split: false, savedNote: null, expected: [funrural] });
    const input = { ...unanswered, withholdings: [], installments: [] };
    expect(issues(schema.safeParse(input))).toEqual({
      withholdingReason: "Diga por que esta compra fica sem o imposto.",
    });
    expect(issues(schema.safeParse({ ...input, withholdingReason: "curto" }))).toEqual({
      withholdingReason: "Escreva o motivo com pelo menos 10 caracteres.",
    });
    const reason = "Produtor isento por liminar";
    expect(schema.parse({ ...input, withholdingReason: ` ${reason} ` })).toEqual({
      withholding_tax_ids: [],
      withholding_reason: reason,
    });
    expect(schema.parse({ ...input, withholdings: [funrural], withholdingReason: reason })).toEqual({
      withholding_tax_ids: ["f"],
    });
  });

  it("asks the parcelas to close the new net and the rates to stay below 100%", () => {
    const split = purchaseWithholdingSchema({ gross: 3_000_000, split: true, savedNote: null, expected: [] });
    const result = split.safeParse({
      ...unanswered,
      withholdings: [{ tax_id: "a", name: "A", rate: "100" }],
      installments: [{ due_on: "2026-04-10", amount: 2_951_100 }],
    });
    expect(issues(result).withholdings).toBe("Os impostos retidos somam 100% ou mais do valor da compra.");
    expect(issues(result)["installments.root"]).toBe(INSTALLMENT_MESSAGES.sum(0));
  });
});

describe("producer withholding settings", () => {
  const taxes = [
    { tax_id: "a", name: "A", rate: "1.63", active: true, withheld_by_default: true, setting: null, withheld: true },
    { tax_id: "b", name: "B", rate: "0.2", active: true, withheld_by_default: false, setting: true, withheld: true },
  ];

  it("starts from the producer's current setting and sends only what changed", () => {
    const start = producerWithholdingDefaults(taxes);
    expect(start.taxes.map((row) => row.choice)).toEqual(["default", "withheld"]);
    expect(changedSettings(taxes, start)).toEqual({ taxes: [] });
    expect(
      changedSettings(taxes, {
        taxes: [
          { tax_id: "a", choice: "payroll" },
          { tax_id: "b", choice: "default" },
        ],
        reason: " Paga na folha ",
      }),
    ).toEqual({
      taxes: [
        { tax_id: "a", withheld: false },
        { tax_id: "b", withheld: null },
      ],
      withholding_reason: "Paga na folha",
    });
  });

  it("asks why the producer is left without a tax, and nothing when it is withheld again", () => {
    const schema = producerWithholdingSchema(taxes);
    const left = (choices: { tax_id: string; choice: "default" | "withheld" | "payroll" }[], reason = "") =>
      issues(schema.safeParse({ taxes: choices, reason }));
    const missing = { reason: "Diga por que este produtor fica sem o imposto." };
    expect(left([{ tax_id: "a", choice: "payroll" }])).toEqual(missing);
    expect(left([{ tax_id: "b", choice: "default" }])).toEqual(missing);
    expect(left([{ tax_id: "a", choice: "payroll" }], "curto")).toEqual({
      reason: "Escreva o motivo com pelo menos 10 caracteres.",
    });
    expect(left([{ tax_id: "a", choice: "payroll" }], "Paga na folha")).toEqual({});
    expect(left([{ tax_id: "a", choice: "withheld" }])).toEqual({});
  });
});
