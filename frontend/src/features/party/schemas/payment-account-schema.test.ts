import { describe, expect, it } from "vitest";

import {
  EMPTY_PAYMENT_ACCOUNT,
  paymentAccountSchema,
  type PaymentAccountInput,
} from "./payment-account-schema";

function parse(values: Partial<PaymentAccountInput>) {
  return paymentAccountSchema.safeParse({ ...EMPTY_PAYMENT_ACCOUNT, ...values });
}

function messages(values: Partial<PaymentAccountInput>): Record<string, string> {
  const result = parse(values);
  if (result.success) return {};
  return Object.fromEntries(result.error.issues.map((issue) => [issue.path.join("."), issue.message]));
}

describe("paymentAccountSchema", () => {
  it("asks for the way to pay", () => {
    expect(messages({})).toEqual({ method: "Escolha a forma de pagamento." });
  });

  it("asks for the key type, then checks the key by it", () => {
    expect(messages({ method: "pix" })).toEqual({ pix_key_type: "Escolha o tipo da chave." });
    expect(messages({ method: "pix", pix_key_type: "document", pix_key: "" })).toEqual({
      pix_key: "Informe um CPF ou CNPJ.",
    });
    expect(messages({ method: "pix", pix_key_type: "document", pix_key: "52998224700" })).toEqual({
      pix_key: "CPF inválido. Confira os números.",
    });
    expect(messages({ method: "pix", pix_key_type: "phone", pix_key: "" })).toEqual({
      pix_key: "Informe o telefone com DDD.",
    });
    expect(messages({ method: "pix", pix_key_type: "email", pix_key: "" })).toEqual({
      pix_key: "Informe o e-mail.",
    });
    expect(messages({ method: "pix", pix_key_type: "email", pix_key: "joao" })).toEqual({
      pix_key: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    });
    expect(messages({ method: "pix", pix_key_type: "random", pix_key: " " })).toEqual({
      pix_key: "Informe a chave aleatória.",
    });
    expect(
      messages({ method: "pix", pix_key_type: "random", pix_key: "123e4567e89b12d3a456426614174000" }),
    ).toEqual({
      pix_key: "Confira a chave aleatória. Ela tem letras e números separados por hífens.",
    });
  });

  it("normalizes each kind of key as the API keeps it", () => {
    const keyOf = (pix_key_type: PaymentAccountInput["pix_key_type"], pix_key: string) => {
      const result = parse({ method: "pix", pix_key_type, pix_key });
      return result.success ? result.data.pix : null;
    };
    expect(keyOf("document", "529.982.247-25")).toEqual({ key_type: "document", key: "52998224725" });
    expect(keyOf("phone", "+5514999991111")).toEqual({ key_type: "phone", key: "+5514999991111" });
    expect(keyOf("email", " Joao@Fazenda.com.BR ")).toEqual({
      key_type: "email",
      key: "joao@fazenda.com.br",
    });
    expect(keyOf("random", "123E4567-E89B-12D3-A456-426614174000")).toEqual({
      key_type: "random",
      key: "123e4567-e89b-12d3-a456-426614174000",
    });
  });

  it("asks for every field of a bank account", () => {
    expect(messages({ method: "bank_account" })).toEqual({
      bank_code: "Informe o código do banco.",
      branch: "Informe a agência.",
      number: "Informe o número da conta, com o dígito.",
      account_kind: "Escolha o tipo de conta.",
    });
  });

  it("asks a holder for the name and a valid document", () => {
    expect(messages({ method: "cash", holder_kind: "other" })).toEqual({
      holder_name: "Informe o nome do titular.",
      holder_document: "Informe um CPF ou CNPJ.",
    });
    expect(
      messages({ method: "cash", holder_kind: "other", holder_name: "Maria", holder_document: "11144477700" }),
    ).toEqual({ holder_document: "CPF inválido. Confira os números." });
  });

  it("limits the notes to 10,000 characters", () => {
    expect(messages({ method: "boleto", notes: "a".repeat(10_000) })).toEqual({});
    expect(messages({ method: "boleto", notes: "a".repeat(10_001) })).toEqual({
      notes: "Use no máximo 10.000 caracteres.",
    });
  });

  it("keeps only the chosen way's data, and no holder for the partner himself", () => {
    const result = parse({
      method: "boleto",
      pix_key_type: "email",
      pix_key: "joao@fazenda.com.br",
      bank_code: "001",
      holder_kind: "partner",
      holder_name: "Maria",
      holder_document: "11144477735",
      notes: "  chega por e-mail  ",
    });
    expect(result.success && result.data).toEqual({
      method: "boleto",
      pix: null,
      bank_account: null,
      holder: null,
      notes: "chega por e-mail",
      primary: false,
    });
  });

  it("trims the bank's fields and keeps the holder's document without punctuation", () => {
    const result = parse({
      method: "bank_account",
      bank_code: " 001 ",
      branch: " 0101 ",
      number: " 12345-6 ",
      account_kind: "savings",
      holder_kind: "other",
      holder_name: " Maria Souza ",
      holder_document: "111.444.777-35",
      primary: true,
    });
    expect(result.success && result.data).toEqual({
      method: "bank_account",
      pix: null,
      bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "savings" },
      holder: { name: "Maria Souza", document: "11144477735" },
      notes: null,
      primary: true,
    });
  });
});
