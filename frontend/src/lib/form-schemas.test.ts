import { describe, expect, it } from "vitest";
import type { z } from "zod";

import {
  accessKeySchema,
  cepSchema,
  fileSchema,
  ncmSchema,
  optionalAccessKeySchema,
  optionalFileSchema,
  optionalNcmSchema,
  contactSchema,
  dateSchema,
  emailSchema,
  nameSchema,
  documentSchema,
  moneySchema,
  optionalCepSchema,
  optionalDateSchema,
  optionalDocumentSchema,
  optionalMoneySchema,
  optionalPhoneSchema,
  optionalQuantitySchema,
  percentSchema,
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

describe("percentSchema", () => {
  it("outputs the rate as the decimal string the API takes", () => {
    expect(percentSchema().parse("1.63")).toBe("1.63");
    expect(percentSchema().parse("0.5")).toBe("0.50");
    expect(percentSchema().parse("100.00")).toBe("100.00");
  });

  it("asks for the rate, and refuses 0, above 100, and a third decimal place", () => {
    const range = "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";
    expect(messageOf(percentSchema(), null)).toBe("Informe o percentual.");
    expect(messageOf(percentSchema(), "0.00")).toBe(range);
    expect(messageOf(percentSchema(), "100.01")).toBe(range);
    expect(messageOf(percentSchema(), { invalid: range })).toBe(range);
    expect(messageOf(percentSchema(), 1.63)).toBe("Informe o percentual.");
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

describe("nameSchema", () => {
  const schema = nameSchema({ requiredMessage: "Informe seu nome." });

  it("trims the name", () => {
    expect(schema.parse("  Ana Souza ")).toBe("Ana Souza");
  });

  it("mirrors the backend's rules for names", () => {
    expect(messageOf(schema, "   ")).toBe("Informe seu nome.");
    expect(messageOf(schema, "Ana\nSouza")).toBe("O nome tem caracteres inválidos.");
    expect(messageOf(schema, "a".repeat(201))).toBe("O nome deve ter no máximo 200 caracteres.");
    expect(schema.parse("ã".repeat(200))).toHaveLength(200);
  });
});

describe("emailSchema", () => {
  it("sends the e-mail trimmed and in lowercase", () => {
    expect(emailSchema().parse("  Ana@Fazenda.com.BR ")).toBe("ana@fazenda.com.br");
  });

  it("says what is wrong", () => {
    expect(messageOf(emailSchema(), "")).toBe("Informe seu e-mail.");
    expect(messageOf(emailSchema(), "ana.fazenda.com")).toBe(
      "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    );
    expect(messageOf(emailSchema(), "ana @fazenda.com")).toBe(
      "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    );
  });
});

describe("contactSchema", () => {
  it("sends an e-mail in lowercase and a phone with +55", () => {
    expect(contactSchema().parse("Ana@Fazenda.com.br")).toBe("ana@fazenda.com.br");
    expect(contactSchema().parse("(14) 99999-1111")).toBe("+5514999991111");
    expect(contactSchema().parse("+55 14 99999-1111")).toBe("+5514999991111");
  });

  it("treats a value with @ as an e-mail, even when it starts with a digit or +", () => {
    expect(contactSchema().parse("123joao@fazenda.com.br")).toBe("123joao@fazenda.com.br");
    expect(contactSchema().parse("+ana@fazenda.com.br")).toBe("+ana@fazenda.com.br");
  });

  it("uses the sign-in messages, by the rule that a value without @ is a phone", () => {
    expect(messageOf(contactSchema(), "  ")).toBe("Informe seu e-mail ou celular.");
    expect(messageOf(contactSchema(), "ana@")).toBe(
      "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    );
    expect(messageOf(contactSchema(), "ana")).toBe("Confira o celular. Exemplo: (14) 99999-9999.");
    expect(messageOf(contactSchema(), "(")).toBe(
      "Informe o celular com DDD. Exemplo: (14) 99999-9999.",
    );
    expect(messageOf(contactSchema(), "(14) 9999")).toBe(
      "Informe o celular com DDD. Exemplo: (14) 99999-9999.",
    );
    expect(messageOf(contactSchema(), "(04) 99999-1111")).toBe(
      "Confira o celular. Exemplo: (14) 99999-9999.",
    );
    expect(messageOf(contactSchema(), "+44 20 7946 0958")).toBe(
      "Confira o celular. Exemplo: (14) 99999-9999.",
    );
  });
});

describe("phoneSchema with a screen's own required message", () => {
  it("uses it for an empty and for a short number", () => {
    const schema = phoneSchema({ requiredMessage: "Informe o celular com DDD." });
    expect(messageOf(schema, "")).toBe("Informe o celular com DDD.");
    expect(messageOf(schema, "(14) 9999")).toBe("Informe o celular com DDD.");
    expect(messageOf(schema, "(04) 99999-1111")).toBe(
      "Confira o telefone. Exemplo: (14) 99999-9999.",
    );
  });
});

describe("moneySchema with a value too large to keep", () => {
  it("shows the field's message instead of asking for a value", () => {
    expect(messageOf(moneySchema(), { invalid: "Informe um valor de até R$ 100.000.000.000,00." })).toBe(
      "Informe um valor de até R$ 100.000.000.000,00.",
    );
    expect(messageOf(optionalMoneySchema(), { invalid: "Informe um valor de até R$ 100.000.000.000,00." })).toBe(
      "Informe um valor de até R$ 100.000.000.000,00.",
    );
  });
});

describe("ncmSchema", () => {
  it("sends 8 digits and checks the length", () => {
    expect(ncmSchema().parse("1201.90.00")).toBe("12019000");
    expect(messageOf(ncmSchema(), "")).toBe("Informe o NCM.");
    expect(messageOf(ncmSchema(), "1201.9")).toBe("NCM inválido. Use 8 números.");
    expect(optionalNcmSchema().parse("")).toBeNull();
  });
});

describe("accessKeySchema", () => {
  const key = "35261011222333000181550010000000121000000120";

  it("sends 44 digits, with or without spaces", () => {
    expect(accessKeySchema().parse("3526 1011 2223 3300 0181 5500 1000 0000 1210 0000 0120")).toBe(key);
    expect(optionalAccessKeySchema().parse("")).toBeNull();
  });

  it("checks the length and the check digit", () => {
    expect(messageOf(accessKeySchema(), "")).toBe("Informe a chave de acesso.");
    expect(messageOf(accessKeySchema(), "3526")).toBe("A chave de acesso tem 44 números.");
    expect(messageOf(accessKeySchema(), `${key.slice(0, 43)}1`)).toBe(
      "Chave de acesso inválida. Confira os números.",
    );
  });
});

describe("fileSchema", () => {
  const file = new File(["<nfe/>"], "nota.xml", { type: "application/xml" });

  it("passes the chosen file and asks for one when required", () => {
    expect(fileSchema({ requiredMessage: "Escolha o arquivo do certificado (.pfx)." }).parse(file)).toBe(file);
    expect(messageOf(fileSchema({ requiredMessage: "Escolha o arquivo do certificado (.pfx)." }), null)).toBe(
      "Escolha o arquivo do certificado (.pfx).",
    );
    expect(optionalFileSchema().parse(null)).toBeNull();
  });

  it("shows why the field refused a file", () => {
    expect(messageOf(optionalFileSchema(), { invalid: "O arquivo está vazio." })).toBe("O arquivo está vazio.");
  });
});
