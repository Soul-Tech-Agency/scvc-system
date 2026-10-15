import { describe, expect, it } from "vitest";

import {
  checkDocument,
  checkPhone,
  isCalendarDate,
  isValidCep,
  isValidCnpj,
  isValidCpf,
  parseBrazilianDate,
} from "./validators";

describe("isValidCpf", () => {
  it("accepts a CPF with correct check digits", () => {
    expect(isValidCpf("52998224725")).toBe(true);
    expect(isValidCpf("12345678909")).toBe(true);
  });

  it("refuses a wrong check digit, a repeated digit, or a wrong length", () => {
    expect(isValidCpf("52998224726")).toBe(false);
    expect(isValidCpf("11111111111")).toBe(false);
    expect(isValidCpf("5299822472")).toBe(false);
  });
});

describe("isValidCnpj", () => {
  it("accepts numeric and alphanumeric CNPJs", () => {
    expect(isValidCnpj("11222333000181")).toBe(true);
    expect(isValidCnpj("12ABC34501DE35")).toBe(true);
  });

  it("refuses a wrong check digit, a repeated character, or letters in the check digits", () => {
    expect(isValidCnpj("11222333000182")).toBe(false);
    expect(isValidCnpj("12ABC34501DE36")).toBe(false);
    expect(isValidCnpj("00000000000000")).toBe(false);
    expect(isValidCnpj("12ABC34501DE3A")).toBe(false);
  });
});

describe("checkDocument", () => {
  it("tells the problem of a document", () => {
    expect(checkDocument("")).toBe("empty");
    expect(checkDocument("52998224725")).toBe("valid");
    expect(checkDocument("12ABC34501DE35")).toBe("valid");
    expect(checkDocument("52998224726")).toBe("invalid-cpf");
    expect(checkDocument("12ABC34501DE36")).toBe("invalid-cnpj");
    expect(checkDocument("1234")).toBe("incomplete");
    expect(checkDocument("123456789012")).toBe("incomplete");
  });
});

describe("checkPhone", () => {
  it("accepts mobiles and landlines with a real area code", () => {
    expect(checkPhone("+5514999999999")).toBe("valid");
    expect(checkPhone("+551433334444")).toBe("valid");
    expect(checkPhone("+5555999999999")).toBe("valid");
  });

  it("tells an empty, short, or invalid phone", () => {
    expect(checkPhone("")).toBe("empty");
    expect(checkPhone("+55149999")).toBe("short");
    expect(checkPhone("+5520999999999")).toBe("invalid");
  });
});

describe("isValidCep", () => {
  it("needs 8 digits", () => {
    expect(isValidCep("17500000")).toBe(true);
    expect(isValidCep("1750000")).toBe(false);
    expect(isValidCep("17500-00")).toBe(false);
  });
});

describe("dates", () => {
  it("checks calendar dates", () => {
    expect(isCalendarDate("2026-10-14")).toBe(true);
    expect(isCalendarDate("2028-02-29")).toBe(true);
    expect(isCalendarDate("2026-02-29")).toBe(false);
    expect(isCalendarDate("2026-13-01")).toBe(false);
    expect(isCalendarDate("14/10/2026")).toBe(false);
  });

  it("reads a Brazilian date into yyyy-MM-dd", () => {
    expect(parseBrazilianDate("14/10/2026")).toBe("2026-10-14");
    expect(parseBrazilianDate("31/04/2026")).toBe(null);
    expect(parseBrazilianDate("14/10/26")).toBe(null);
  });
});

function mulberry32(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function referenceCpf(base: number[]): string {
  const digitFor = (digits: number[]) => {
    const total = digits.reduce((sum, digit, index) => sum + digit * (digits.length + 1 - index), 0);
    const rest = (total * 10) % 11;
    return rest === 10 ? 0 : rest;
  };
  const first = digitFor(base);
  const second = digitFor([...base, first]);
  return [...base, first, second].join("");
}

const CNPJ_ALPHABET = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

function referenceCnpj(base: string): string {
  const digitFor = (characters: string) => {
    let weight = 2;
    let total = 0;
    for (let index = characters.length - 1; index >= 0; index -= 1) {
      total += (characters.charCodeAt(index) - "0".charCodeAt(0)) * weight;
      weight = weight === 9 ? 2 : weight + 1;
    }
    const rest = total % 11;
    return rest < 2 ? 0 : 11 - rest;
  };
  const first = digitFor(base);
  const second = digitFor(`${base}${first}`);
  return `${base}${first}${second}`;
}

describe("check digits against an independent implementation", () => {
  it("accepts 500 generated CPFs and refuses each with a changed last digit", () => {
    const random = mulberry32(2026);
    for (let count = 0; count < 500; count += 1) {
      const base = Array.from({ length: 9 }, () => Math.floor(random() * 10));
      const cpf = referenceCpf(base);
      if (/^(\d)\1+$/.test(cpf)) continue;
      expect(isValidCpf(cpf), cpf).toBe(true);
      const last = Number(cpf[10]);
      const wrong = `${cpf.slice(0, 10)}${(last + 1) % 10}`;
      expect(isValidCpf(wrong), wrong).toBe(false);
    }
  });

  it("accepts 500 generated numeric and alphanumeric CNPJs and refuses each with a changed last digit", () => {
    const random = mulberry32(35);
    for (let count = 0; count < 500; count += 1) {
      const alphanumeric = count % 2 === 0;
      const base = Array.from({ length: 12 }, () =>
        CNPJ_ALPHABET[Math.floor(random() * (alphanumeric ? 36 : 10))],
      ).join("");
      const cnpj = referenceCnpj(base);
      if (/^(.)\1+$/.test(cnpj)) continue;
      expect(isValidCnpj(cnpj), cnpj).toBe(true);
      const last = Number(cnpj[13]);
      const wrong = `${cnpj.slice(0, 13)}${(last + 1) % 10}`;
      expect(isValidCnpj(wrong), wrong).toBe(false);
    }
  });

  it("matches the official alphanumeric example and a CNPJ made of zeros", () => {
    expect(isValidCnpj("12ABC34501DE35")).toBe(true);
    expect(referenceCnpj("12ABC34501DE")).toBe("12ABC34501DE35");
    expect(isValidCnpj("00000000000191")).toBe(true);
  });

  it("refuses every repeated CPF and CNPJ, even though their check digits add up", () => {
    for (const digit of "0123456789") {
      expect(isValidCpf(digit.repeat(11)), `CPF ${digit}`).toBe(false);
      expect(isValidCnpj(digit.repeat(14)), `CNPJ ${digit}`).toBe(false);
    }
  });

  it("works on uppercase only, so callers normalize first", () => {
    expect(isValidCnpj("12abc34501de35")).toBe(false);
    expect(isValidCnpj("12ABC34501DE35 ")).toBe(false);
    expect(isValidCpf("529.982.247-25")).toBe(false);
  });
});

const REAL_AREA_CODES = [
  11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 22, 24, 27, 28, 31, 32, 33, 34, 35, 37, 38, 41, 42, 43, 44,
  45, 46, 47, 48, 49, 51, 53, 54, 55, 61, 62, 63, 64, 65, 66, 67, 68, 69, 71, 73, 74, 75, 77, 79, 81,
  82, 83, 84, 85, 86, 87, 88, 89, 91, 92, 93, 94, 95, 96, 97, 98, 99,
];

describe("phone validation of design-system 7.7 (the backend's Phone, nothing stricter)", () => {
  it("accepts the 67 area codes that exist, for a mobile and for a landline", () => {
    for (const ddd of REAL_AREA_CODES) {
      expect(checkPhone(`+55${ddd}999999999`), `mobile ${ddd}`).toBe("valid");
      expect(checkPhone(`+55${ddd}33334444`), `landline ${ddd}`).toBe("valid");
    }
  });

  it("does not refuse a DDD that does not exist (the backend only normalizes)", () => {
    for (const ddd of ["23", "25", "26", "29", "36", "39", "52", "56", "57", "58", "59", "72", "76", "78"]) {
      expect(checkPhone(`+55${ddd}999999999`), `mobile ${ddd}`).toBe("valid");
      expect(checkPhone(`+55${ddd}33334444`), `landline ${ddd}`).toBe("valid");
    }
  });

  it("does not refuse an 11-digit number whose third digit is not 9", () => {
    expect(checkPhone("+5514899999999")).toBe("valid");
    expect(checkPhone("+5511333344445")).toBe("valid");
  });

  it("refuses a DDD that ends in 0 or starts with 0, which the backend refuses too", () => {
    for (const ddd of ["10", "20", "30", "40", "50", "60", "70", "80", "90", "01", "05", "09"]) {
      expect(checkPhone(`+55${ddd}999999999`), ddd).toBe("invalid");
    }
  });

  it("calls fewer than 10 digits short", () => {
    expect(checkPhone("+55149999999")).toBe("short");
    expect(checkPhone("+5514")).toBe("short");
  });
});

describe("dates that exist", () => {
  it("knows the leap years of the century rules", () => {
    expect(isCalendarDate("2000-02-29")).toBe(true);
    expect(isCalendarDate("1900-02-29")).toBe(false);
    expect(isCalendarDate("2100-02-29")).toBe(false);
    expect(isCalendarDate("2024-02-29")).toBe(true);
  });

  it("refuses the 31st of a 30-day month, day 0, month 0, and text around a date", () => {
    expect(isCalendarDate("2026-04-31")).toBe(false);
    expect(isCalendarDate("2026-04-00")).toBe(false);
    expect(isCalendarDate("2026-00-10")).toBe(false);
    expect(isCalendarDate(" 2026-10-14")).toBe(false);
    expect(isCalendarDate("2026-10-14T00:00:00")).toBe(false);
    expect(parseBrazilianDate("29/02/2026")).toBe(null);
    expect(parseBrazilianDate("29/02/2028")).toBe("2028-02-29");
  });
});
