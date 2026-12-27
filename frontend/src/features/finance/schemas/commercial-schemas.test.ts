import { describe, expect, it } from "vitest";

import { sacks } from "../test/factories";
import { boardPriceFormSchema } from "./board-price-schema";
import { contractLinkFormSchema } from "./contract-link-schema";
import { contractFormSchema, type ContractFormInput } from "./contract-schema";
import { fixationFormSchema } from "./fixation-schema";

function messages(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [String(issue.path[0]), issue.message.replace(/ /g, " ")]));
}

const NOW = new Date("2026-03-10T17:30:00Z").getTime();

describe("board price schema", () => {
  const schema = boardPriceFormSchema(() => NOW);

  it("asks for each field", () => {
    const result = schema.safeParse({ product: null, price: null, date: "", time: "" });
    expect(messages(result)).toEqual({
      product: "Escolha o produto.",
      price: "Informe o preço por saca.",
      date: "Informe a data e a hora.",
    });
    expect(messages(schema.safeParse({ product: "p", price: 0, date: "2026-03-10", time: "" }))).toEqual({
      price: "Informe um valor maior que zero.",
      time: "Informe a data e a hora.",
    });
  });

  it("refuses a moment that has not come and sends the Brasília offset", () => {
    expect(messages(schema.safeParse({ product: "p", price: 12_150, date: "2026-03-10", time: "14:31" }))).toEqual({
      time: "A lousa não pode valer a partir de um horário que ainda não chegou.",
    });
    expect(messages(schema.safeParse({ product: "p", price: 12_150, date: "2026-03-10", time: "25:00" }))).toEqual({
      time: "Hora inválida. Use hh:mm.",
    });
    expect(schema.parse({ product: "p", price: 12_150, date: "2026-03-10", time: "14:00" })).toEqual({
      product_id: "p",
      price_per_sack: 12_150,
      effective_at: "2026-03-10T14:00:00-03:00",
    });
  });
});

function contractInput(overrides: Partial<ContractFormInput> = {}): ContractFormInput {
  return {
    kind: "purchase",
    number: "",
    numberTouched: false,
    numberSuggestion: "",
    partner: "partner",
    product: "product",
    harvest: "harvest",
    quantity: sacks(500),
    unit: "sc",
    pricing: "fixed",
    price: 6_000,
    premium: 0,
    modality: "term",
    term: "days",
    days: "30",
    dueOn: "",
    deliveryFrom: "2026-03-01",
    deliveryUntil: "2026-04-30",
    notes: "",
    broker: null,
    rateKind: "per_sack",
    ratePerSack: null,
    ratePercent: null,
    rateFixed: null,
    brokerDueOn: "",
    qualityItems: [],
    qualityTouched: false,
    barter: [],
    buyers: [],
    ...overrides,
  };
}

describe("contract schema", () => {
  const schema = contractFormSchema();

  it("asks for what every contract needs", () => {
    const result = schema.safeParse(
      contractInput({
        kind: null,
        partner: null,
        product: null,
        harvest: null,
        quantity: null,
        price: null,
        modality: null,
        deliveryFrom: "",
        deliveryUntil: "",
      }),
    );
    expect(messages(result)).toEqual({
      kind: "Escolha o tipo de contrato.",
      partner: "Escolha o parceiro.",
      product: "Escolha o produto.",
      harvest: "Escolha a safra do contrato.",
      quantity: "Informe a quantidade.",
      price: "Informe o preço por saca.",
      modality: "Escolha como será o pagamento.",
      deliveryFrom: "Informe o início da entrega.",
      deliveryUntil: "Informe o fim da entrega.",
    });
    expect(messages(schema.safeParse(contractInput({ kind: "sale", partner: null })))).toEqual({
      partner: "Escolha o comprador.",
    });
  });

  it("checks the payment term and the delivery period", () => {
    expect(messages(schema.safeParse(contractInput({ days: "" })))).toEqual({
      days: "Informe os dias. Use 0 para o mesmo dia.",
    });
    expect(messages(schema.safeParse(contractInput({ term: "date", days: "" })))).toEqual({
      dueOn: "Informe a data de vencimento.",
    });
    expect(messages(schema.safeParse(contractInput({ term: null })))).toEqual({
      term: "Escolha o prazo: dias ou uma data.",
    });
    expect(messages(schema.safeParse(contractInput({ deliveryUntil: "2026-02-01" })))).toEqual({
      deliveryUntil: "A data final não pode ser antes da inicial.",
    });
    expect(messages(schema.safeParse(contractInput({ pricing: "fixed", modality: "on_fixation" })))).toEqual({
      modality: "Escolha como será o pagamento.",
    });
  });

  it("builds a purchase a fixar with its adicional and only the days of por fixação", () => {
    const values = schema.parse(
      contractInput({ pricing: "to_be_fixed", price: 6_000, premium: 100, modality: "on_fixation", days: "0", notes: "  Nº 15 " }),
    );
    expect(values).toMatchObject({
      pricing: "to_be_fixed",
      price_per_sack: null,
      premium: 100,
      payment_modality: "on_fixation",
      payment_term_days: 0,
      payment_due_on: null,
      notes: "Nº 15",
    });
    expect(messages(schema.safeParse(contractInput({ pricing: "to_be_fixed", premium: null })))).toEqual({
      premium: "Informe o adicional. Use R$ 0,00 se não houver.",
    });
  });

  it("refuses a quantity below what was used on edit", () => {
    const editing = contractFormSchema({ minQuantity: sacks(600) });
    expect(messages(editing.safeParse(contractInput({ quantity: sacks(500) })))).toEqual({
      quantity: "Use pelo menos 600,00 sc: é o que já foi entregue, fixado ou ligado.",
    });
  });
});

describe("fixation schema", () => {
  const schema = fixationFormSchema({ remaining: sacks(9_000), today: "2026-03-10" });

  it("checks the quantity, price, and date", () => {
    expect(messages(schema.safeParse({ quantity: null, unit: "sc", price: null, date: "" }))).toEqual({
      quantity: "Informe a quantidade.",
      price: "Informe o preço por saca.",
      date: "Informe a data da fixação.",
    });
    expect(messages(schema.safeParse({ quantity: sacks(9_001), unit: "sc", price: 13_000, date: "2026-03-11" }))).toEqual({
      quantity: "Passa do que falta fixar neste contrato: 9.000,00 sc.",
      date: "A data não pode ser no futuro.",
    });
    expect(schema.parse({ quantity: sacks(1_000), unit: "kg", price: 13_000, date: "2026-03-10" })).toEqual({
      quantity: sacks(1_000),
      price_per_sack: 13_000,
      fixed_on: "2026-03-10",
    });
  });

  it("sets no limit when what is left to fix is unknown", () => {
    const unknown = fixationFormSchema({ remaining: null, today: "2026-03-10" });
    expect(unknown.safeParse({ quantity: sacks(1), unit: "sc", price: 13_000, date: "2026-03-10" }).success).toBe(true);
  });
});

describe("contract link schema", () => {
  it("keeps the quantity within what both contracts have free", () => {
    const schema = contractLinkFormSchema({ freeHere: sacks(9_500), freeThere: sacks(500) });
    expect(messages(schema.safeParse({ contract: null, quantity: null, unit: "sc" }))).toEqual({
      contract: "Escolha o contrato.",
      quantity: "Informe a quantidade.",
    });
    expect(messages(schema.safeParse({ contract: "c", quantity: sacks(501), unit: "sc" }))).toEqual({
      quantity: "Passa do que o outro contrato ainda tem livre: 500,00 sc.",
    });
    const here = contractLinkFormSchema({ freeHere: sacks(100), freeThere: null });
    expect(messages(here.safeParse({ contract: "c", quantity: sacks(101), unit: "sc" }))).toEqual({
      quantity: "Passa do que este contrato ainda tem livre: 100,00 sc.",
    });
    const unknown = contractLinkFormSchema({ freeHere: null, freeThere: null });
    expect(unknown.safeParse({ contract: "c", quantity: sacks(101), unit: "sc" }).success).toBe(true);
  });
});
