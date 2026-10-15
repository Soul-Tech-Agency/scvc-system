import { describe, expect, it } from "vitest";
import type { z } from "zod";

import {
  cepSchema,
  dateSchema,
  documentSchema,
  moneySchema,
  optionalCepSchema,
  optionalDateSchema,
  optionalDocumentSchema,
  optionalMoneySchema,
  optionalPhoneSchema,
  optionalQuantitySchema,
  phoneSchema,
  quantitySchema,
} from "./form-schemas";

function messageOf(schema: z.ZodType, value: unknown): string | undefined {
  const result = schema.safeParse(value);
  return result.success ? undefined : result.error.issues[0]?.message;
}

describe("moneySchema", () => {
  it("outputs integer cents", () => {
    expect(moneySchema().parse(12_345)).toBe(12_345);
  });

  it("asks for a value and, by default, a positive one", () => {
    expect(messageOf(moneySchema(), null)).toBe("Informe um valor.");
    expect(messageOf(moneySchema(), 0)).toBe("Informe um valor maior que zero.");
    expect(moneySchema({ positive: false }).parse(0)).toBe(0);
  });

  it("refuses fractions of a cent", () => {
    expect(messageOf(moneySchema(), 1.5)).toBe("Informe um valor.");
  });

  it("lets an optional value be empty", () => {
    expect(optionalMoneySchema().parse(null)).toBe(null);
  });
});

describe("quantitySchema", () => {
  it("outputs the integer in the smallest unit", () => {
    expect(quantitySchema().parse(12_500)).toBe(12_500);
  });

  it("shows the input's own message for text it could not read", () => {
    expect(messageOf(quantitySchema(), { invalid: "Use até 3 casas decimais." })).toBe(
      "Use até 3 casas decimais.",
    );
  });

  it("asks for a quantity above zero", () => {
    expect(messageOf(quantitySchema(), null)).toBe("Informe a quantidade.");
    expect(messageOf(quantitySchema(), 0)).toBe("A quantidade deve ser maior que zero.");
    expect(optionalQuantitySchema().parse(null)).toBe(null);
  });
});

describe("documentSchema", () => {
  it("outputs the document without punctuation, in uppercase", () => {
    expect(documentSchema().parse("12.abc.345/01de-35")).toBe("12ABC34501DE35");
    expect(documentSchema().parse("529.982.247-25")).toBe("52998224725");
  });

  it.each([
    ["", "Informe um CPF ou CNPJ."],
    ["52998224726", "CPF inválido. Confira os números."],
    ["12ABC34501DE36", "CNPJ inválido. Confira os caracteres."],
    ["1234", "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."],
  ])("says what is wrong with %j", (value, message) => {
    expect(messageOf(documentSchema(), value)).toBe(message);
  });

  it("lets an optional document be empty", () => {
    expect(optionalDocumentSchema().parse("")).toBe(null);
  });
});

describe("phoneSchema", () => {
  it("outputs the phone with +55", () => {
    expect(phoneSchema().parse("+5514999999999")).toBe("+5514999999999");
    expect(phoneSchema().parse("(14) 3333-4444")).toBe("+551433334444");
  });

  it.each([
    ["", "Informe o telefone com DDD."],
    ["+55149999", "Informe o telefone com DDD."],
    ["+5520999999999", "Confira o telefone. Exemplo: (14) 99999-9999."],
  ])("says what is wrong with %j", (value, message) => {
    expect(messageOf(phoneSchema(), value)).toBe(message);
  });

  it("lets an optional phone be empty", () => {
    expect(optionalPhoneSchema().parse("")).toBe(null);
  });
});

describe("cepSchema", () => {
  it("outputs 8 digits", () => {
    expect(cepSchema().parse("17500-000")).toBe("17500000");
  });

  it("says what is wrong", () => {
    expect(messageOf(cepSchema(), "")).toBe("Informe o CEP.");
    expect(messageOf(cepSchema(), "1750")).toBe("CEP inválido. Use 8 números.");
    expect(optionalCepSchema().parse("")).toBe(null);
  });
});

describe("dateSchema", () => {
  it("outputs yyyy-MM-dd", () => {
    expect(dateSchema().parse("2026-10-14")).toBe("2026-10-14");
  });

  it("says what is wrong", () => {
    expect(messageOf(dateSchema(), "")).toBe("Informe uma data.");
    expect(messageOf(dateSchema(), "14/10")).toBe("Data inválida. Use dd/mm/aaaa.");
    expect(messageOf(dateSchema(), "2026-02-30")).toBe("Data inválida. Use dd/mm/aaaa.");
    expect(optionalDateSchema().parse("")).toBe(null);
  });

  it("accepts a custom required message", () => {
    expect(messageOf(dateSchema({ requiredMessage: "Informe o vencimento." }), "")).toBe(
      "Informe o vencimento.",
    );
  });
});
