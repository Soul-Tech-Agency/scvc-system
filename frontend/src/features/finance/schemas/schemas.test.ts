import { describe, expect, it } from "vitest";

import { MONEY_TOO_LARGE_MESSAGE } from "@/lib/money";

import { accountFormSchema, type AccountFormInput } from "./account-schema";
import { categoryCreateSchema, categoryRenameSchema } from "./category-schema";
import { settingsFormSchema } from "./settings-schema";
import { transactionFormSchema, type TransactionFormInput } from "./transaction-schema";

function issues(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [issue.path.join("."), issue.message]));
}

const account: AccountFormInput = {
  kind: "bank",
  name: " Sicredi Principal ",
  bank_code: " 748 ",
  branch: "0101",
  number: "12345-6",
  opening_balance: 12_000_000,
  negative: false,
  opening_on: "2026-10-01",
};

describe("accountFormSchema", () => {
  it("trims the texts and keeps the bank details of a bank account", () => {
    expect(accountFormSchema.parse(account)).toEqual({
      kind: "bank",
      name: "Sicredi Principal",
      bank: { bank_code: "748", branch: "0101", number: "12345-6" },
      opening_balance: 12_000_000,
      opening_on: "2026-10-01",
    });
  });

  it("sends no bank for a caixa and a negative balance when asked", () => {
    expect(
      accountFormSchema.parse({ ...account, kind: "cash", negative: true, opening_balance: 480_000 }),
    ).toMatchObject({ kind: "cash", bank: null, opening_balance: -480_000 });
    expect(accountFormSchema.parse({ ...account, negative: true, opening_balance: 0 }).opening_balance).toBe(0);
  });

  it("sends no bank for a card and keeps a negative opening balance", () => {
    expect(
      accountFormSchema.parse({ ...account, kind: "card", negative: true, opening_balance: 350_000 }),
    ).toMatchObject({ kind: "card", bank: null, opening_balance: -350_000 });
    expect(
      accountFormSchema.safeParse({ ...account, kind: "card", bank_code: "", branch: "", number: "" }).success,
    ).toBe(true);
  });

  it("asks for every required field with the spec's words", () => {
    const result = accountFormSchema.safeParse({
      ...account,
      kind: null,
      name: " ",
      opening_balance: null,
      opening_on: "",
    });
    expect(issues(result)).toEqual({
      kind: "Escolha o tipo.",
      name: "Informe o nome da conta.",
      opening_balance: "Informe o saldo inicial. Use R$ 0,00 se a conta começa zerada.",
      opening_on: "Informe a data do saldo inicial.",
    });
  });

  it("asks for the three bank fields of a bank account only", () => {
    const empty = { ...account, bank_code: "", branch: " ", number: "" };
    expect(issues(accountFormSchema.safeParse(empty))).toEqual({
      bank_code: "Informe o código do banco.",
      branch: "Informe a agência.",
      number: "Informe o número da conta.",
    });
    expect(accountFormSchema.safeParse({ ...empty, kind: "cash" }).success).toBe(true);
  });

  it("refuses an invalid date and a value the browser cannot keep", () => {
    expect(
      issues(
        accountFormSchema.safeParse({
          ...account,
          opening_on: "31/02/2026",
          opening_balance: { invalid: MONEY_TOO_LARGE_MESSAGE },
        }),
      ),
    ).toEqual({ opening_on: "Data inválida. Use dd/mm/aaaa.", opening_balance: MONEY_TOO_LARGE_MESSAGE });
  });
});

const entry: TransactionFormInput = {
  kind: "entrada",
  account: "a1",
  toAccount: null,
  amount: 230_000,
  date: "2026-11-05",
  description: " Depósito de venda no balcão ",
  category: "c1",
  planting: null,
};

describe("transactionFormSchema", () => {
  it("gives an entrada or a saída with its category", () => {
    expect(transactionFormSchema.parse(entry)).toEqual({
      kind: "entrada",
      account: "a1",
      amount: 230_000,
      date: "2026-11-05",
      description: "Depósito de venda no balcão",
      category: "c1",
      planting: null,
    });
  });

  it("keeps the talhão only on a saída", () => {
    expect(transactionFormSchema.parse({ ...entry, kind: "saida", planting: "pl1" })).toMatchObject({
      planting: "pl1",
    });
    expect(transactionFormSchema.parse({ ...entry, planting: "pl1" })).toMatchObject({ planting: null });
  });

  it("gives a transfer with both accounts and no category", () => {
    expect(
      transactionFormSchema.parse({ ...entry, kind: "transferencia", toAccount: "a2", category: null }),
    ).toEqual({
      kind: "transferencia",
      account: "a1",
      toAccount: "a2",
      amount: 230_000,
      date: "2026-11-05",
      description: "Depósito de venda no balcão",
    });
  });

  it("asks for the kind first", () => {
    expect(issues(transactionFormSchema.safeParse({ ...entry, kind: null }))).toEqual({
      kind: "Escolha o tipo de lançamento.",
    });
  });

  it("asks for each field of an entrada with the spec's words", () => {
    expect(
      issues(
        transactionFormSchema.safeParse({
          ...entry,
          account: null,
          amount: null,
          date: "",
          description: "  ",
          category: null,
        }),
      ),
    ).toEqual({
      account: "Escolha a conta.",
      amount: "Informe o valor.",
      date: "Informe a data.",
      description: "Informe a descrição.",
      category: "Escolha a categoria.",
    });
    expect(issues(transactionFormSchema.safeParse({ ...entry, amount: 0 }))).toEqual({
      amount: "Informe um valor maior que zero.",
    });
  });

  it("refuses a description only past 10,000 characters", () => {
    expect(transactionFormSchema.safeParse({ ...entry, description: "a".repeat(10_000) }).success).toBe(true);
    expect(issues(transactionFormSchema.safeParse({ ...entry, description: "a".repeat(10_001) }))).toEqual({
      description: "Use no máximo 10.000 caracteres.",
    });
  });

  it("asks for both accounts of a transfer and refuses the same one", () => {
    const transfer = { ...entry, kind: "transferencia" as const, category: null };
    expect(issues(transactionFormSchema.safeParse({ ...transfer, account: null }))).toEqual({
      account: "Escolha a conta de origem.",
      toAccount: "Escolha a conta de destino.",
    });
    expect(issues(transactionFormSchema.safeParse({ ...transfer, toAccount: "a1" }))).toEqual({
      toAccount: "Escolha uma conta diferente da de origem.",
    });
  });
});

describe("category schemas", () => {
  it("asks for the name and the kind of a new category", () => {
    expect(issues(categoryCreateSchema.safeParse({ name: "", kind: null }))).toEqual({
      name: "Informe o nome da categoria.",
      kind: "Escolha se é despesa ou receita.",
    });
    expect(categoryCreateSchema.parse({ name: " Fretes de insumos ", kind: "expense" })).toEqual({
      name: "Fretes de insumos",
      kind: "expense",
    });
  });

  it("keeps the API's limit of 200 characters on the name", () => {
    expect(issues(categoryRenameSchema.safeParse({ name: "a".repeat(201) }))).toEqual({
      name: "O nome deve ter no máximo 200 caracteres.",
    });
    expect(categoryRenameSchema.parse({ name: " Luz " })).toEqual({ name: "Luz" });
  });
});

describe("settingsFormSchema", () => {
  it("lets the fee stay empty while it was never set", () => {
    expect(settingsFormSchema({ feeRequired: false }).parse({ fee: null, markup: 1_000 })).toEqual({
      fee: null,
      markup: 1_000,
    });
  });

  it("asks for the fee once it was set, and accepts zero for both", () => {
    expect(issues(settingsFormSchema({ feeRequired: true }).safeParse({ fee: null, markup: null }))).toEqual({
      fee: "Informe um valor de R$ 0,00 em diante.",
      markup: "Informe o acréscimo. Use R$ 0,00 se não houver.",
    });
    expect(issues(settingsFormSchema({ feeRequired: true }).safeParse({ fee: null, markup: 0 }))).toEqual({
      fee: "Informe um valor de R$ 0,00 em diante.",
    });
    expect(settingsFormSchema({ feeRequired: true }).parse({ fee: 0, markup: 0 })).toEqual({ fee: 0, markup: 0 });
  });
});
