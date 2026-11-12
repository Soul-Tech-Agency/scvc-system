import { describe, expect, it } from "vitest";

import {
  maskCep,
  isPhoneContact,
  isPhoneLike,
  contactKind,
  displayContact,
  editContact,
  toApiContact,
  maskCnpj,
  maskCpf,
  maskDate,
  maskDocument,
  maskPhone,
  normalizeCep,
  normalizeDocument,
  normalizePhone,
  toApiPhone,
} from "./masks";

describe("CPF", () => {
  it("masks progressively", () => {
    expect(maskCpf("123")).toBe("123");
    expect(maskCpf("1234")).toBe("123.4");
    expect(maskCpf("12345678909")).toBe("123.456.789-09");
  });

  it("ignores extra characters", () => {
    expect(maskCpf("123.456.789-0999")).toBe("123.456.789-09");
  });
});

describe("CNPJ", () => {
  it("masks a numeric CNPJ", () => {
    expect(maskCnpj("11222333000181")).toBe("11.222.333/0001-81");
  });

  it("accepts letters in the first 12 positions, in uppercase", () => {
    expect(maskCnpj("12abc34501de35")).toBe("12.ABC.345/01DE-35");
  });

  it("accepts only digits in the last 2 positions", () => {
    expect(maskCnpj("12ABC34501DEX3Y5")).toBe("12.ABC.345/01DE-35");
  });
});

describe("maskDocument", () => {
  it("uses the CPF mask up to 11 digits", () => {
    expect(maskDocument("12345678909")).toBe("123.456.789-09");
  });

  it("switches to the CNPJ mask at the 12th character", () => {
    expect(maskDocument("123456789012")).toBe("12.345.678/9012");
  });

  it("switches to the CNPJ mask on any letter", () => {
    expect(maskDocument("12a")).toBe("12.A");
  });

  it("accepts pasted formatted and unformatted text", () => {
    expect(maskDocument("12.ABC.345/01DE-35")).toBe("12.ABC.345/01DE-35");
    expect(maskDocument(" 123.456.789-09 ")).toBe("123.456.789-09");
  });

  it("gives an empty text for a partner without a document", () => {
    expect(maskDocument(null)).toBe("");
    expect(maskDocument(undefined)).toBe("");
    expect(maskDocument("")).toBe("");
  });
});

describe("normalizeDocument", () => {
  it("keeps only uppercase letters and digits", () => {
    expect(normalizeDocument("123.456.789-09")).toBe("12345678909");
    expect(normalizeDocument("12.abc.345/01de-35")).toBe("12ABC34501DE35");
  });
});

describe("phone", () => {
  it("masks 10 digits as a landline", () => {
    expect(maskPhone("1433334444")).toBe("(14) 3333-4444");
  });

  it("switches to the mobile mask at the 11th digit", () => {
    expect(maskPhone("14999999999")).toBe("(14) 99999-9999");
  });

  it("masks progressively", () => {
    expect(maskPhone("14")).toBe("(14");
    expect(maskPhone("149")).toBe("(14) 9");
  });

  it("removes a pasted +55 or 55", () => {
    expect(maskPhone("+55 14 99999-9999")).toBe("(14) 99999-9999");
    expect(maskPhone("5514999999999")).toBe("(14) 99999-9999");
  });

  it("keeps the area code 55 when there is no country code", () => {
    expect(normalizePhone("55999999999")).toBe("55999999999");
  });

  it("is sent with +55", () => {
    expect(toApiPhone("(14) 99999-9999")).toBe("+5514999999999");
    expect(toApiPhone("")).toBe("");
  });

  it("formats the API's value for display", () => {
    expect(maskPhone("+5514999999999")).toBe("(14) 99999-9999");
  });
});

describe("CEP", () => {
  it("masks 8 digits", () => {
    expect(maskCep("01310100")).toBe("01310-100");
    expect(maskCep("0131")).toBe("0131");
  });

  it("is sent as 8 digits", () => {
    expect(normalizeCep("01310-100")).toBe("01310100");
    expect(normalizeCep("01310-1009")).toBe("01310100");
  });
});

describe("masks while typing", () => {
  it.each([
    ["document", maskDocument, "12ABC34501DE35"],
    ["document", maskDocument, "12345678909"],
    ["document", maskDocument, "12345678000195"],
    ["phone", maskPhone, "14999999999"],
    ["phone", maskPhone, "1433334444"],
    ["CEP", maskCep, "01310100"],
  ])("keeps the %s mask stable when it is applied again (%s)", (_name, mask, value) => {
    for (let length = 1; length <= value.length; length += 1) {
      const typed = mask(value.slice(0, length));
      expect(mask(typed)).toBe(typed);
    }
  });

  it("goes back to the CPF mask when the 12th character is deleted", () => {
    expect(maskDocument("12.345.678/9012")).toBe("12.345.678/9012");
    expect(maskDocument("12.345.678/901")).toBe("123.456.789-01");
  });
});

describe("document value", () => {
  it("keeps only ASCII letters and digits, in uppercase", () => {
    expect(normalizeDocument("ß12ABC34501DE")).toBe("12ABC34501DE");
    expect(normalizeDocument("ı12ÁBC")).toBe("12BC");
  });
});

describe("phone value", () => {
  it("is sent with +55 whatever the pasted format", () => {
    expect(toApiPhone("+55 (14) 99999-9999")).toBe("+5514999999999");
    expect(toApiPhone("5514999999999")).toBe("+5514999999999");
    expect(toApiPhone("14 99999-9999")).toBe("+5514999999999");
  });

  it("masks a landline pasted with +55", () => {
    expect(maskPhone("+55 14 3333-4444")).toBe("(14) 3333-4444");
  });

  it("ignores letters", () => {
    expect(maskPhone("14abc999")).toBe("(14) 999");
  });

  it("keeps the area code 55 of a complete number", () => {
    expect(maskPhone("55999999999")).toBe("(55) 99999-9999");
  });
});

describe("maskDate", () => {
  it("masks progressively as dd/mm/aaaa", () => {
    expect(maskDate("14")).toBe("14");
    expect(maskDate("141")).toBe("14/1");
    expect(maskDate("14102026")).toBe("14/10/2026");
    expect(maskDate("14/10/2026 10:00")).toBe("14/10/2026");
  });
});

describe("contact", () => {
  it("behaves as a phone while it starts with a digit, ( or + and has only phone characters", () => {
    expect(isPhoneLike("1")).toBe(true);
    expect(isPhoneLike("(")).toBe(true);
    expect(isPhoneLike("+55")).toBe(true);
    expect(isPhoneLike("(14) 99999-1111")).toBe(true);
    expect(isPhoneLike("123joao")).toBe(false);
    expect(isPhoneLike("ana")).toBe(false);
    expect(isPhoneLike("")).toBe(false);
  });

  it("turns a masked phone back into what was typed when it becomes an e-mail", () => {
    expect(editContact("123", "(12) 3j")).toBe("123j");
  });

  it("masks a phone and leaves an e-mail as typed", () => {
    expect(displayContact("14999991111")).toBe("(14) 99999-1111");
    expect(displayContact("+")).toBe("+");
    expect(displayContact("9-")).toBe("(9");
    expect(displayContact("Ana@Fazenda.com")).toBe("Ana@Fazenda.com");
  });

  it("keeps what was typed when a masked phone becomes an e-mail", () => {
    expect(editContact("12", "(12.")).toBe("12.");
    expect(editContact("9-", "(9l")).toBe("9-l");
    expect(editContact("2022", "(20) 22.")).toBe("2022.");
    expect(editContact("joao-silva@x.co", "joao-silva@x.com")).toBe("joao-silva@x.com");
  });

  it("edits a masked phone by its digits, at the end and in the middle", () => {
    expect(editContact("149", "(14) ")).toBe("14");
    expect(editContact("149", "(14 9")).toBe("149");
    expect(editContact("14999991111", "(14) 9999-1111")).toBe("1499991111");
    expect(editContact("+5514999991111", "(14) 99999-111")).toBe("+551499999111");
  });

  it("classifies a contact by its @, and a text with letters and no @ as neither yet", () => {
    expect(contactKind("")).toBe("empty");
    expect(contactKind("1ana@x.com")).toBe("email");
    expect(contactKind("(14) 9999")).toBe("phone");
    expect(contactKind("ana")).toBe("unknown");
  });

  it("turns the contact into the API's form", () => {
    expect(toApiContact(" (14) 99999-1111 ")).toBe("+5514999991111");
    expect(toApiContact(" Ana@Fazenda.com ")).toBe("ana@fazenda.com");
    expect(toApiContact("  ")).toBe("");
    expect(toApiContact("123Joao@Fazenda.com")).toBe("123joao@fazenda.com");
    expect(toApiContact("+Ana@Fazenda.com")).toBe("+ana@fazenda.com");
    expect(isPhoneContact("+5514999991111")).toBe(true);
    expect(isPhoneContact("ana@fazenda.com")).toBe(false);
    expect(isPhoneContact("+ana@fazenda.com")).toBe(false);
  });
});
