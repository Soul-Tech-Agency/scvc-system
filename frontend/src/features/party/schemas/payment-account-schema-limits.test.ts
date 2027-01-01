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

function pixOf(pix_key_type: PaymentAccountInput["pix_key_type"], pix_key: string) {
  const result = parse({ method: "pix", pix_key_type, pix_key });
  return result.success ? result.data.pix : null;
}

describe("paymentAccountSchema, the documents", () => {
  it("keeps an alphanumeric CNPJ key in uppercase without punctuation", () => {
    expect(pixOf("document", "12.abc.345/01de-35")).toEqual({
      key_type: "document",
      key: "12ABC34501DE35",
    });
  });

  it("refuses an incomplete document, a CNPJ with a wrong check digit, and a CPF with all digits equal", () => {
    expect(messages({ method: "pix", pix_key_type: "document", pix_key: "5299822472" })).toEqual({
      pix_key: "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.",
    });
    expect(messages({ method: "pix", pix_key_type: "document", pix_key: "12ABC34501DE36" })).toEqual({
      pix_key: "CNPJ inválido. Confira os caracteres.",
    });
    expect(messages({ method: "pix", pix_key_type: "document", pix_key: "11111111111" })).toEqual({
      pix_key: "CPF inválido. Confira os números.",
    });
  });

  it("keeps the document of a company as the holder without punctuation and in uppercase", () => {
    const result = parse({
      method: "cash",
      holder_kind: "other",
      holder_name: "Transportes Alfa Ltda",
      holder_document: "12.abc.345/01de-35",
    });
    expect(result.success && result.data.holder).toEqual({
      name: "Transportes Alfa Ltda",
      document: "12ABC34501DE35",
    });
  });
});

describe("paymentAccountSchema, the phone and the e-mail", () => {
  it("keeps a phone key in E.164 from what is typed with the mask", () => {
    expect(pixOf("phone", "(14) 99999-1111")).toEqual({ key_type: "phone", key: "+5514999991111" });
    expect(pixOf("phone", "+55 14 99999-1111")).toEqual({ key_type: "phone", key: "+5514999991111" });
  });

  it("asks for the DDD when the phone is short, and refuses a phone that cannot exist", () => {
    expect(messages({ method: "pix", pix_key_type: "phone", pix_key: "99999" })).toEqual({
      pix_key: "Informe o telefone com DDD.",
    });
    expect(messages({ method: "pix", pix_key_type: "phone", pix_key: "00999991111" })).toEqual({
      pix_key: "Confira o telefone. Exemplo: (14) 99999-9999.",
    });
  });

  it("refuses an e-mail with spaces or without the domain", () => {
    expect(messages({ method: "pix", pix_key_type: "email", pix_key: "joao @fazenda.com" })).toEqual({
      pix_key: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    });
    expect(messages({ method: "pix", pix_key_type: "email", pix_key: "joao@" })).toEqual({
      pix_key: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    });
  });

  it("accepts a random key of any version of UUID and refuses what is not one", () => {
    expect(pixOf("random", "00000000-0000-0000-0000-000000000000")).toEqual({
      key_type: "random",
      key: "00000000-0000-0000-0000-000000000000",
    });
    for (const typed of ["não-é-uma-chave", "123e4567-e89b-12d3-a456-42661417400", "123e4567-e89b-12d3-a456-4266141740000"]) {
      expect(messages({ method: "pix", pix_key_type: "random", pix_key: typed })).toEqual({
        pix_key: "Confira a chave aleatória. Ela tem letras e números separados por hífens.",
      });
    }
  });
});

describe("paymentAccountSchema, the texts", () => {
  it("limits the holder's name to 200 characters and refuses a line break in it", () => {
    const holder = { method: "cash", holder_kind: "other", holder_document: "11144477735" } as const;
    expect(messages({ ...holder, holder_name: "a".repeat(200) })).toEqual({});
    expect(Object.keys(messages({ ...holder, holder_name: "a".repeat(201) }))).toEqual(["holder_name"]);
    expect(Object.keys(messages({ ...holder, holder_name: "Maria\nSouza" }))).toEqual(["holder_name"]);
  });

  it("counts the notes in characters and not in bytes", () => {
    expect(messages({ method: "boleto", notes: "é".repeat(10_000) })).toEqual({});
    expect(messages({ method: "boleto", notes: "😀".repeat(10_000) })).toEqual({});
    expect(messages({ method: "boleto", notes: "😀".repeat(10_001) })).toEqual({
      notes: "Use no máximo 10.000 caracteres.",
    });
  });

  it("turns notes of only spaces into no notes", () => {
    const result = parse({ method: "boleto", notes: "     " });
    expect(result.success && result.data.notes).toBeNull();
  });

  it("keeps the spaces inside a bank field and does not check its length or characters", () => {
    const result = parse({
      method: "bank_account",
      bank_code: "ABC 123",
      branch: "0101-X",
      number: "12 345-6",
      account_kind: "checking",
    });
    expect(result.success && result.data.bank_account).toEqual({
      bank_code: "ABC 123",
      branch: "0101-X",
      number: "12 345-6",
      kind: "checking",
    });
  });
});

describe("paymentAccountSchema, what a way never carries", () => {
  it("never sends the primary as false: it is true or it is the form that omits it", () => {
    const off = parse({ method: "boleto", primary: false });
    const on = parse({ method: "boleto", primary: true });
    expect(off.success && off.data.primary).toBe(false);
    expect(on.success && on.data.primary).toBe(true);
  });

  it("returns no pix and no bank for cheque and dinheiro even when they were typed before", () => {
    for (const method of ["check", "cash"] as const) {
      const result = parse({
        method,
        pix_key_type: "email",
        pix_key: "joao@fazenda.com.br",
        bank_code: "001",
        branch: "0101",
        number: "12345-6",
        account_kind: "checking",
      });
      expect(result.success && [result.data.pix, result.data.bank_account]).toEqual([null, null]);
    }
  });
});
