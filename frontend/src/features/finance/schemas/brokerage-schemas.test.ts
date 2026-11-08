import { describe, expect, it } from "vitest";

import { sacks } from "../test/factories";
import { contractFormSchema, contractNumberIssue, type ContractFormInput } from "./contract-schema";
import {
  blankRow,
  qualityItemErrorPath,
  qualityItemsBody,
  qualityRowsIssues,
  qualityStandardSchema,
  rowsOf,
  sameQualityItems,
} from "./quality-items-schema";

function messages(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [issue.path.map(String).join("."), issue.message]));
}

function contractInput(overrides: Partial<ContractFormInput> = {}): ContractFormInput {
  return {
    kind: "sale",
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
    modality: "on_delivery",
    term: "days",
    days: "",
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

describe("contract number", () => {
  it("is optional on a new contract and required once set, up to 30 characters", () => {
    expect(contractNumberIssue("", { required: false })).toBeNull();
    expect(contractNumberIssue("  ", { required: true })).toBe("Informe o número do contrato.");
    expect(contractNumberIssue("x".repeat(31), { required: false })).toBe("Use no máximo 30 caracteres.");
    expect(contractNumberIssue("004\u0007", { required: false })).toBe("O número tem caracteres inválidos.");
    expect(contractNumberIssue(" CT-7781 ", { required: true })).toBeNull();
    expect(messages(contractFormSchema({ numberRequired: true }).safeParse(contractInput()))).toEqual({
      number: "Informe o número do contrato.",
    });
    expect(contractFormSchema().parse(contractInput({ number: " 004/2026 " })).number).toBe("004/2026");
  });
});

describe("contract broker", () => {
  const schema = contractFormSchema();

  it("sends nothing without a broker and asks for one when the commission was typed", () => {
    expect(schema.parse(contractInput()).brokerage).toBeNull();
    expect(messages(schema.safeParse(contractInput({ ratePerSack: 10 })))).toEqual({ broker: "Escolha o corretor." });
  });

  it("asks the commission of each kind", () => {
    expect(messages(schema.safeParse(contractInput({ broker: "b" })))).toEqual({
      ratePerSack: "Informe a comissão do corretor.",
    });
    expect(messages(schema.safeParse(contractInput({ broker: "b", ratePerSack: 0 })))).toEqual({
      ratePerSack: "Informe um valor maior que zero.",
    });
    expect(messages(schema.safeParse(contractInput({ broker: "b", rateKind: "percentage", ratePercent: "100.01" })))).toEqual({
      ratePercent: "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.",
    });
    expect(messages(schema.safeParse(contractInput({ broker: "b", rateKind: "fixed" })))).toEqual({
      rateFixed: "Informe a comissão do corretor.",
    });
    expect(messages(schema.safeParse(contractInput({ broker: "b", ratePerSack: 10, brokerDueOn: "2026-02-30" })))).toEqual({
      brokerDueOn: "Data inválida. Use dd/mm/aaaa.",
    });
  });

  it("builds the brokerage of each kind", () => {
    expect(schema.parse(contractInput({ broker: "b", ratePerSack: 10, brokerDueOn: "2026-06-30" })).brokerage).toEqual({
      broker_id: "b",
      rate: { kind: "per_sack", cents: 10 },
      due_on: "2026-06-30",
    });
    expect(schema.parse(contractInput({ broker: "b", rateKind: "percentage", ratePercent: "0.5" })).brokerage).toEqual({
      broker_id: "b",
      rate: { kind: "percentage", percent: "0.50" },
      due_on: null,
    });
    expect(schema.parse(contractInput({ broker: "b", rateKind: "fixed", rateFixed: 50_000 })).brokerage?.rate).toEqual({
      kind: "fixed",
      cents: 50_000,
    });
  });
});

describe("quality items", () => {
  it("checks each row as the API does", () => {
    const rows = [
      blankRow({ name: "" }),
      blankRow({ name: "Umidade", value: "14,555" }),
      blankRow({ name: " umidade ", value: "101" }),
      blankRow({ name: "Insetos vivos", kind: "yes_no" }),
      blankRow({ name: "Tipo", kind: "text", text: " " }),
      blankRow({ name: "Temperatura", unit: "celsius", value: "" }),
    ];
    expect(qualityRowsIssues(rows)).toEqual([
      { path: [0, "name"], message: "Informe o nome do item." },
      { path: [0, "value"], message: "Informe o limite." },
      { path: [1, "value"], message: "Use até 2 casas decimais." },
      { path: [2, "name"], message: "Este item já está no padrão." },
      { path: [2, "value"], message: "O percentual não pode passar de 100." },
      { path: [3, "allowed"], message: "Escolha se é permitido ou não." },
      { path: [4, "text"], message: "Informe o texto." },
      { path: [5, "value"], message: "Informe o limite." },
    ]);
    expect(qualityRowsIssues(Array.from({ length: 51 }, (_, index) => blankRow({ name: `I${index}`, value: "1" })))).toEqual([
      { path: [], message: "No máximo 50 itens." },
    ]);
  });

  it("sends each kind with only its fields, and reads the API's list back", () => {
    const rows = [
      blankRow({ name: " Umidade ", value: "14" }),
      blankRow({ name: "Insetos vivos", kind: "yes_no", allowed: "no" }),
      blankRow({ name: "Tipo de produto", kind: "text", text: "Declarado Intacta" }),
    ];
    const body = qualityItemsBody(rows);
    expect(body).toEqual([
      { name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } },
      { name: "Insetos vivos", limit: { kind: "yes_no", allowed: false } },
      { name: "Tipo de produto", limit: { kind: "text", text: "Declarado Intacta" } },
    ]);
    const saved = [
      { name: "Umidade", limit: { kind: "maximum", value: "14", unit: "percent", allowed: null, text: null } },
      { name: "Insetos vivos", limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null } },
      { name: "Tipo de produto", limit: { kind: "text", value: null, unit: null, allowed: null, text: "Declarado Intacta" } },
    ];
    expect(sameQualityItems(body, saved)).toBe(true);
    expect(sameQualityItems(body.slice(1), saved)).toBe(false);
    expect(rowsOf(saved)).toEqual([
      { key: expect.any(String), name: "Umidade", kind: "maximum", value: "14,00", unit: "percent", allowed: "", text: "" },
      { key: expect.any(String), name: "Insetos vivos", kind: "yes_no", value: "", unit: "percent", allowed: "no", text: "" },
      {
        key: expect.any(String),
        name: "Tipo de produto",
        kind: "text",
        value: "",
        unit: "percent",
        allowed: "",
        text: "Declarado Intacta",
      },
    ]);
  });

  it("maps an item's error to its row", () => {
    expect(qualityItemErrorPath("quality_items[1].name", "quality_items", "qualityItems")).toBe("qualityItems.1.name");
    expect(qualityItemErrorPath("items.0.limit.value", "items", "items")).toBe("items.0.value");
    expect(qualityItemErrorPath("items.2.limit.text", "items", "items")).toBe("items.2.text");
    expect(qualityItemErrorPath("quality_items", "quality_items", "qualityItems")).toBeNull();
    expect(qualityItemErrorPath("notes", "quality_items", "qualityItems")).toBeNull();
  });

  it("asks a product without a standard and at least one item", () => {
    const schema = qualityStandardSchema({ takenProducts: ["soy"] });
    expect(messages(schema.safeParse({ product: null, items: [] }))).toEqual({
      product: "Escolha o produto.",
      items: "Adicione pelo menos um item.",
    });
    expect(messages(schema.safeParse({ product: "soy", items: [blankRow({ name: "Umidade", value: "14" })] }))).toEqual({
      product: "Este produto já tem padrão.",
    });
    expect(schema.parse({ product: "corn", items: [blankRow({ name: "Umidade", value: "14" })] })).toEqual({
      product_id: "corn",
      items: [{ name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } }],
    });
  });

  it("checks the items only on a sale contract", () => {
    const schema = contractFormSchema();
    const rows = [blankRow({ name: "" })];
    expect(schema.safeParse(contractInput({ kind: "purchase", qualityItems: rows })).success).toBe(true);
    expect(messages(schema.safeParse(contractInput({ qualityItems: rows })))).toEqual({
      "qualityItems.0.name": "Informe o nome do item.",
      "qualityItems.0.value": "Informe o limite.",
    });
  });
});
