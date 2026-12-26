import { describe, expect, it } from "vitest";

import {
  ACCESS_KEY_MESSAGES,
  NCM_MESSAGES,
  accessKeyCheckDigit,
  accessKeyMessage,
  groupAccessKey,
  hideContact,
  hideEmail,
  hidePhone,
  isValidAccessKey,
  maskNcm,
  ncmMessage,
  normalizeAccessKey,
  normalizeNcm,
} from "./fiscal-formats";

const VALID_KEY = "35261011222333000181550010000000121000000120";

describe("NCM", () => {
  it("masks 8 digits as 0000.00.00 and keeps only digits", () => {
    expect(maskNcm("12019000")).toBe("1201.90.00");
    expect(maskNcm("1201.90.00")).toBe("1201.90.00");
    expect(maskNcm("1201")).toBe("1201");
    expect(normalizeNcm("1201.90.00.99")).toBe("12019000");
  });

  it("asks for it when empty and refuses fewer than 8 digits", () => {
    expect(ncmMessage("")).toBe(NCM_MESSAGES.required);
    expect(ncmMessage("1201.90")).toBe(NCM_MESSAGES.invalid);
    expect(ncmMessage("1201.90.00")).toBeNull();
  });
});

describe("access key", () => {
  it("groups the digits by four and drops what is not a digit", () => {
    expect(groupAccessKey("3526 1011.2223-33")).toBe("3526 1011 2223 33");
    expect(groupAccessKey(VALID_KEY)).toBe(
      "3526 1011 2223 3300 0181 5500 1000 0000 1210 0000 0120",
    );
    expect(normalizeAccessKey(`${VALID_KEY}999`)).toBe(VALID_KEY);
  });

  it("checks the last digit with modulo 11 of the first 43", () => {
    expect(accessKeyCheckDigit(VALID_KEY.slice(0, 43))).toBe(0);
    expect(accessKeyCheckDigit("3526101122233300018155001000000012100000013")).toBe(8);
    expect(isValidAccessKey(VALID_KEY)).toBe(true);
    expect(isValidAccessKey(`${VALID_KEY.slice(0, 43)}1`)).toBe(false);
  });

  it("says what is wrong with a typed key", () => {
    expect(accessKeyMessage("")).toBe(ACCESS_KEY_MESSAGES.required);
    expect(accessKeyMessage("3526")).toBe(ACCESS_KEY_MESSAGES.length);
    expect(accessKeyMessage(`${VALID_KEY.slice(0, 43)}1`)).toBe(ACCESS_KEY_MESSAGES.checkDigit);
    expect(accessKeyMessage(groupAccessKey(VALID_KEY))).toBeNull();
  });
});

describe("a contact, partly hidden", () => {
  it("keeps the first letter and the domain of an e-mail", () => {
    expect(hideEmail("lauro@fazenda.com.br")).toBe("l•••@fazenda.com.br");
  });

  it("keeps the area code and the last four digits of a phone", () => {
    expect(hidePhone("+5514999991111")).toBe("(14) •••••-1111");
    expect(hidePhone("1433221111")).toBe("(14) ••••-1111");
  });

  it("tells the two apart by the @", () => {
    expect(hideContact("ana@cerealista.com")).toBe("a•••@cerealista.com");
    expect(hideContact("+5514999991111")).toBe("(14) •••••-1111");
  });
});
