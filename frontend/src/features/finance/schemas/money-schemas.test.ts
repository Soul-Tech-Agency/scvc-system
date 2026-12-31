import { describe, expect, it } from "vitest";

import { freightFormSchema, measureIssue, payerOf, type FreightFormInput } from "./freight-schema";
import { inputPurchaseFormSchema, type InputPurchaseFormInput } from "./input-purchase-schema";
import { installmentIssues, sameInstallments } from "./installments-schema";
import { settlementFormSchema, type SettlementFormInput } from "./settlement-schema";
import { titleFormSchema, type TitleFormInput } from "./title-schema";

function messages(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries(
    (result.error?.issues ?? []).map((issue) => [issue.path.join("."), issue.message.replace(/\u00a0/g, " ")]),
  );
}

describe("installmentIssues", () => {
  it("asks for each parcela's date and value and for the sum", () => {
    const issues = installmentIssues(
      [
        { due_on: "", amount: null },
        { due_on: "2026-13-01", amount: 0 },
        { due_on: "2026-11-10", amount: { invalid: "Informe um valor de até R$ 100.000.000.000,00." } },
      ],
      21_960,
    );
    expect(issues.map((issue) => ({ ...issue, message: issue.message.replace(/\u00a0/g, " ") }))).toEqual([
      { path: [0, "due_on"], message: "Informe o vencimento da parcela 1." },
      { path: [0, "amount"], message: "Informe o valor da parcela 1." },
      { path: [1, "due_on"], message: "Data inválida. Use dd/mm/aaaa." },
      { path: [1, "amount"], message: "O valor da parcela deve ser maior que zero." },
      { path: [2, "amount"], message: "Informe um valor de até R$ 100.000.000.000,00." },
      { path: ["root"], message: "A soma das parcelas deve ser igual a R$ 219,60." },
    ]);
  });

  it("accepts two parcelas on the same date and a past due date", () => {
    expect(
      installmentIssues(
        [
          { due_on: "2020-01-01", amount: 100 },
          { due_on: "2020-01-01", amount: 100 },
        ],
        200,
      ),
    ).toEqual([]);
    expect(sameInstallments([{ due_on: "2026-11-10", amount: 1 }], [{ due_on: "2026-11-10", amount: 1 }])).toBe(true);
    expect(sameInstallments([{ due_on: "2026-11-10", amount: 1 }], [{ due_on: "2026-11-11", amount: 1 }])).toBe(false);
  });
});

describe("titleFormSchema", () => {
  const empty: TitleFormInput = {
    description: " ",
    partner: null,
    category: null,
    total: null,
    installments: [{ due_on: "2026-10-16", amount: null }],
    planting: null,
    machine: null,
  };

  it("asks for what a new conta needs", () => {
    const result = titleFormSchema({ requirePartner: true, withInstallments: true, fixedTotal: null }).safeParse(empty);
    expect(messages(result)).toEqual({
      description: "Informe a descrição.",
      partner: "Escolha o parceiro.",
      category: "Escolha a categoria.",
      total: "Informe o valor total.",
      "installments.0.amount": "Informe o valor da parcela 1.",
    });
  });

  it("holds the parcelas to the total and trims the description", () => {
    const schema = titleFormSchema({ requirePartner: true, withInstallments: true, fixedTotal: null });
    const wrong = schema.safeParse({
      ...empty,
      description: "Energia",
      partner: "p",
      category: "c",
      total: 184_000,
      installments: [{ due_on: "2026-11-02", amount: 180_000 }],
    });
    expect(messages(wrong)).toEqual({ "installments.root": "A soma das parcelas deve ser igual a R$ 1.840,00." });
    const right = schema.safeParse({
      ...empty,
      description: " Energia ",
      partner: "p",
      category: "c",
      total: 184_000,
      installments: [{ due_on: "2026-11-02", amount: 184_000 }],
    });
    expect(right.data).toEqual({
      description: "Energia",
      partner: "p",
      category: "c",
      total: 184_000,
      installments: [{ due_on: "2026-11-02", amount: 184_000 }],
      planting: null,
      machine: null,
    });
  });

  it("uses the fixed total of a generated conta and skips the parcelas of one with baixa", () => {
    const generated = titleFormSchema({ requirePartner: false, withInstallments: true, fixedTotal: 1_000 }).safeParse({
      ...empty,
      description: "Compra",
      category: "c",
      installments: [{ due_on: "2026-11-02", amount: 900 }],
    });
    expect(messages(generated)).toEqual({ "installments.root": "A soma das parcelas deve ser igual a R$ 10,00." });
    const settled = titleFormSchema({ requirePartner: false, withInstallments: false, fixedTotal: null }).safeParse({
      ...empty,
      description: "Compra",
      category: "c",
    });
    expect(settled.data?.installments).toBeNull();
  });
});

describe("settlementFormSchema", () => {
  const base: SettlementFormInput = {
    installment: "2",
    account: "a",
    amount: 1_098_000,
    date: "2026-11-10",
    interest: 0,
    discount: 0,
  };
  const owedOf = (number: number) => (number === 2 ? 1_098_000 : null);

  it("gives the values of a full baixa", () => {
    const result = settlementFormSchema({ owedOf, direction: "out" }).safeParse(base);
    expect(result.data).toEqual({
      installment: 2,
      account: "a",
      amount: 1_098_000,
      date: "2026-11-10",
      interest: 0,
      discount: 0,
    });
  });

  it("refuses more than what is owed and a lançamento of zero or less", () => {
    const schema = settlementFormSchema({ owedOf, direction: "out" });
    expect(messages(schema.safeParse({ ...base, amount: 1_098_001 }))).toEqual({
      amount: "O valor não pode passar do que falta: R$ 10.980,00.",
    });
    expect(messages(schema.safeParse({ ...base, amount: 100, discount: 100 }))).toEqual({
      amount: "O valor que sai da conta precisa ser maior que zero.",
    });
    expect(
      messages(settlementFormSchema({ owedOf, direction: "in" }).safeParse({ ...base, amount: 100, discount: 200 })),
    ).toEqual({ amount: "O valor que entra na conta precisa ser maior que zero." });
  });

  it("asks for the parcela, the account, the value and the date", () => {
    const result = settlementFormSchema({ owedOf, direction: "out" }).safeParse({
      ...base,
      installment: null,
      account: null,
      amount: null,
      date: "",
    });
    expect(messages(result)).toEqual({
      installment: "Escolha a parcela.",
      account: "Escolha a conta.",
      amount: "Informe o valor.",
      date: "Informe a data da baixa.",
    });
  });
});

describe("inputPurchaseFormSchema", () => {
  const base: InputPurchaseFormInput = {
    supplier: "s",
    date: "2026-10-14",
    invoice: " 123456 ",
    category: "c",
    items: [{ product: "p", unit: "L", quantity: 2_000_000, cost: 1_200_000 }],
    freight: "none",
    freightValue: null,
    freightCarrier: null,
    freightDueOn: "",
    payment: "installments",
    installments: [{ due_on: "2026-10-14", amount: 1_200_000 }],
    paidAccount: null,
    paidOn: "2026-10-14",
  };
  const schema = inputPurchaseFormSchema("2026-10-16");

  it("gives the body of a purchase to pay in parcelas", () => {
    expect(schema.safeParse(base).data).toEqual({
      supplier: "s",
      date: "2026-10-14",
      invoice: "123456",
      category: "c",
      items: [{ product_id: "p", quantity: 2_000_000, cost: 1_200_000 }],
      payment: { mode: "installments", installments: [{ due_on: "2026-10-14", amount: 1_200_000 }] },
    });
  });

  it("adds the freight of the same nota to the parcelas, and a carrier's freight apart", () => {
    const note = { ...base, freight: "note" as const, freightValue: 100_000 };
    expect(messages(schema.safeParse(note))).toEqual({
      "installments.root": "A soma das parcelas deve ser igual a R$ 13.000,00.",
    });
    expect(
      schema.safeParse({ ...note, installments: [{ due_on: "2026-10-14", amount: 1_300_000 }] }).data?.freight,
    ).toEqual({ value: 100_000 });
    expect(
      schema.safeParse({ ...note, freight: "carrier", freightCarrier: "t", freightDueOn: "2026-10-20" }).data?.freight,
    ).toEqual({ value: 100_000, carrier_id: "t", due_on: "2026-10-20" });
  });

  it("asks for the value, the carrier and the due date of a freight", () => {
    expect(messages(schema.safeParse({ ...base, freight: "carrier" }))).toEqual({
      freightValue: "Informe o valor do frete.",
      freightCarrier: "Escolha a transportadora.",
      freightDueOn: "Informe o vencimento do frete.",
    });
    expect(messages(schema.safeParse({ ...base, freight: "note", freightValue: 0 }))).toEqual({
      freightValue: "O valor do frete deve ser maior que zero.",
    });
  });

  it("refuses a future date, an empty item and a total of zero", () => {
    const result = schema.safeParse({
      ...base,
      supplier: null,
      date: "2026-10-17",
      category: null,
      items: [{ product: null, unit: null, quantity: null, cost: null }],
      installments: [{ due_on: "2026-10-14", amount: 100 }],
    });
    expect(messages(result)).toEqual({
      supplier: "Escolha o fornecedor.",
      date: "A data não pode ser no futuro.",
      category: "Escolha a categoria.",
      "items.0.product": "Escolha o produto.",
      "items.0.quantity": "Informe a quantidade.",
      "items.0.cost": "Informe o custo. Use R$ 0,00 se não houver.",
      "items.root": "O total da compra precisa ser maior que zero.",
    });
  });

  it("takes the account and the date of a purchase already paid", () => {
    expect(messages(schema.safeParse({ ...base, payment: "paid", paidOn: "" }))).toEqual({
      paidAccount: "Escolha a conta.",
      paidOn: "Informe a data do pagamento.",
    });
    expect(schema.safeParse({ ...base, payment: "paid", paidAccount: "a", invoice: "" }).data?.payment).toEqual({
      mode: "paid",
      account: "a",
      paidOn: "2026-10-14",
    });
  });
});

describe("freightFormSchema", () => {
  const base: FreightFormInput = {
    ticket: null,
    ticketDirection: null,
    carrier: "c",
    terms: "cif",
    payer: "company",
    method: "per_km",
    rate: 850,
    measure: "120,5",
    dueOn: "2026-11-20",
    informedValue: null,
  };

  it("builds the payment of a freight the company pays", () => {
    expect(freightFormSchema().safeParse(base).data).toEqual({
      ticket: null,
      carrier: "c",
      terms: "cif",
      companyPays: true,
      payment: { method: "per_km", rate: 850, measure: "120.5", due_on: "2026-11-20" },
      informedValue: null,
    });
    expect(freightFormSchema().safeParse({ ...base, method: "fixed", measure: "" }).data?.payment).toEqual({
      method: "fixed",
      rate: 850,
      measure: null,
      due_on: "2026-11-20",
    });
  });

  it("asks for what is missing", () => {
    expect(
      messages(
        freightFormSchema().safeParse({ ...base, carrier: null, terms: null, payer: null, method: null }),
      ),
    ).toEqual({
      carrier: "Escolha a transportadora.",
      terms: "Escolha a condição do frete.",
      payer: "Escolha quem paga o frete.",
    });
    expect(messages(freightFormSchema().safeParse({ ...base, rate: null, measure: "0", dueOn: "" }))).toEqual({
      rate: "Informe o valor.",
      measure: "A medida deve ser maior que zero.",
      dueOn: "Informe o vencimento.",
    });
    expect(measureIssue("1,2345")).toBe("Use até 3 casas decimais.");
    expect(measureIssue("")).toBe("Informe a medida.");
  });

  it("derives who pays from the ticket and records the informed value otherwise", () => {
    expect(payerOf({ ticketDirection: "outbound", terms: "fob", payer: null })).toBe(false);
    const result = freightFormSchema().safeParse({
      ...base,
      ticket: "t",
      ticketDirection: "outbound",
      terms: "fob",
      payer: null,
      informedValue: 320_000,
    });
    expect(result.data).toEqual({
      ticket: "t",
      carrier: "c",
      terms: "fob",
      companyPays: false,
      payment: null,
      informedValue: 320_000,
    });
  });

  it("does not check a payment locked by a baixa", () => {
    const result = freightFormSchema({ paymentLocked: true }).safeParse({ ...base, method: null, rate: null });
    expect(result.data?.payment).toBeNull();
  });
});

it("asks why a payment has interest or discount", () => {
  const schema = settlementFormSchema({ owedOf: () => 1_000, direction: "in", asksReason: () => true });
  const typed = { installment: "1", account: "a", amount: 1_000, date: "2026-01-02", interest: 5, discount: 0 };

  expect(schema.safeParse(typed).success).toBe(false);
  expect(schema.safeParse({ ...typed, reason: " Peso " }).data).toMatchObject({ reason: "Peso" });
  expect(schema.safeParse({ ...typed, interest: 0 }).success).toBe(true);
});
