import { describe, expect, it } from "vitest";

import {
  EMPTY_VALUE,
  TOO_LARGE_VALUE_TEXT,
  documentTypeLabel,
  formatContact,
  formatDocument,
  formatPhone,
  formatCalendarDate,
  formatCount,
  formatDate,
  formatDateTime,
  formatCalendarPeriod,
  formatDateTimeSeconds,
  formatDateTimeText,
  formatMoney,
  formatTime,
  isBeyondSafeInteger,
  toCalendarDate,
} from "./formatters";

const NBSP = " ";

describe("documentTypeLabel", () => {
  it("names CPF or CNPJ, and both when there is no document", () => {
    expect(documentTypeLabel("52998224725")).toBe("CPF");
    expect(documentTypeLabel("11222333000181")).toBe("CNPJ");
    expect(documentTypeLabel(null)).toBe("CPF/CNPJ");
    expect(documentTypeLabel(undefined)).toBe("CPF/CNPJ");
    expect(documentTypeLabel("")).toBe("CPF/CNPJ");
  });
});

describe("formatMoney", () => {
  it.each([
    [0, `R$${NBSP}0,00`],
    [5, `R$${NBSP}0,05`],
    [123456, `R$${NBSP}1.234,56`],
    [100000000, `R$${NBSP}1.000.000,00`],
    [900719925474099, `R$${NBSP}9.007.199.254.740,99`],
  ])("formats %i cents as %s", (cents, expected) => {
    expect(formatMoney(cents)).toBe(expected);
  });

  it("puts the minus sign before the symbol", () => {
    expect(formatMoney(-123456)).toBe(`−R$${NBSP}1.234,56`);
  });

  it("shows a dash when there is no value", () => {
    expect(formatMoney(null)).toBe(EMPTY_VALUE);
    expect(formatMoney(undefined)).toBe("—");
  });

  it("refuses a value that is not integer cents", () => {
    expect(() => formatMoney(12.5)).toThrow(TypeError);
  });
});

describe("formatCount", () => {
  it("groups thousands", () => {
    expect(formatCount(1234)).toBe("1.234");
    expect(formatCount(7)).toBe("7");
  });
});

describe("dates in Brasília time", () => {
  const instant = "2026-10-14T17:30:00Z";

  it("formats the date", () => {
    expect(formatDate(instant)).toBe("14/10/2026");
  });

  it("formats the time", () => {
    expect(formatTime(instant)).toBe("14:30");
  });

  it("formats date and time for tables", () => {
    expect(formatDateTime(instant)).toBe("14/10/2026 14:30");
  });

  it("formats date and time for running text", () => {
    expect(formatDateTimeText(instant)).toBe("14/10/2026 às 14:30");
  });

  it("formats date and time with seconds for the audit screens", () => {
    expect(formatDateTimeSeconds("2026-10-14T17:30:07Z")).toBe("14/10/2026 14:30:07");
    expect(formatDateTimeSeconds(null)).toBe(EMPTY_VALUE);
  });

  it("uses the date of Brasília, not of UTC, near midnight", () => {
    expect(formatDateTime("2026-10-15T02:00:00Z")).toBe("14/10/2026 23:00");
  });

  it("respects the offset the API sends", () => {
    expect(formatDateTime("2026-10-14T14:30:00-03:00")).toBe(
      "14/10/2026 14:30",
    );
  });

  it("shows a dash when there is no value", () => {
    expect(formatDate(null)).toBe(EMPTY_VALUE);
  });

  it("refuses an invalid date-time", () => {
    expect(() => formatDate("not a date")).toThrow(RangeError);
  });
});

describe("calendar dates", () => {
  it("formats yyyy-MM-dd without shifting the day", () => {
    expect(formatCalendarDate("2026-10-14")).toBe("14/10/2026");
  });

  it("refuses another format", () => {
    expect(() => formatCalendarDate("14/10/2026")).toThrow(RangeError);
  });

  it("shows a calendar date given to formatDate as the same day", () => {
    expect(formatDate("2026-10-14")).toBe("14/10/2026");
  });

  it("refuses a time for a calendar date", () => {
    expect(() => formatDateTime("2026-10-14")).toThrow(RangeError);
    expect(() => formatTime("2026-10-14")).toThrow(RangeError);
  });

  it("formats a period between two calendar dates", () => {
    expect(formatCalendarPeriod("2025-09-01", "2026-04-30")).toBe("01/09/2025 a 30/04/2026");
    expect(formatCalendarPeriod(null, "2026-04-30")).toBe(EMPTY_VALUE);
  });

  it("gives the calendar date of an instant in Brasília", () => {
    expect(toCalendarDate(new Date("2026-10-15T02:00:00Z"))).toBe(
      "2026-10-14",
    );
  });
});

describe("money edge cases", () => {
  it("keeps every cent of the largest safe integer", () => {
    expect(formatMoney(Number.MAX_SAFE_INTEGER)).toBe(
      `R$${NBSP}90.071.992.547.409,91`,
    );
  });

  it("shows a negative cent with the sign before the symbol", () => {
    expect(formatMoney(-1)).toBe(`−R$${NBSP}0,01`);
  });

  it("shows minus zero as zero", () => {
    expect(formatMoney(-0)).toBe(`R$${NBSP}0,00`);
  });
});

describe("dates in Brasília time, edge cases", () => {
  it("changes the day exactly at midnight in Brasília", () => {
    expect(formatDateTime("2026-10-15T02:59:59Z")).toBe("14/10/2026 23:59");
    expect(formatDateTime("2026-10-15T03:00:00Z")).toBe("15/10/2026 00:00");
    expect(toCalendarDate(new Date("2026-10-15T02:59:59Z"))).toBe("2026-10-14");
    expect(toCalendarDate(new Date("2026-10-15T03:00:00Z"))).toBe("2026-10-15");
  });

  it("keeps the instant when the API sends a positive offset", () => {
    expect(formatDateTime("2026-10-15T05:30:00+05:30")).toBe("14/10/2026 21:00");
  });

  it("keeps the fraction of a second out of the time", () => {
    expect(formatDateTime("2026-10-14T23:59:59.999999-03:00")).toBe(
      "14/10/2026 23:59",
    );
  });

  it("uses the zone's own rules for dates before 2019", () => {
    expect(formatDateTime("2018-12-01T12:00:00Z")).toBe("01/12/2018 10:00");
  });

  it("does not move a calendar date to another day", () => {
    const shown = (format: (value: string) => string) => {
      try {
        return format("2026-10-14").slice(0, 10);
      } catch {
        return "14/10/2026";
      }
    };

    expect(shown(formatDate)).toBe("14/10/2026");
    expect(shown(formatDateTime)).toBe("14/10/2026");
  });
});

describe("calendar dates given to the date-time formatters", () => {
  it("keeps the day when formatDate gets a yyyy-MM-dd", () => {
    expect(formatDate("2026-10-14")).toBe("14/10/2026");
    expect(formatDate("2026-01-01")).toBe("01/01/2026");
  });

  it.each([
    ["formatTime", formatTime],
    ["formatDateTime", formatDateTime],
    ["formatDateTimeText", formatDateTimeText],
  ])("%s refuses a date without a time instead of inventing one", (_name, format) => {
    expect(() => format("2026-10-14")).toThrow(RangeError);
  });
});

describe("documents, phones, and contacts", () => {
  it("names the document by its length", () => {
    expect(documentTypeLabel("52998224725")).toBe("CPF");
    expect(documentTypeLabel("11222333000181")).toBe("CNPJ");
    expect(documentTypeLabel("12ABC34501DE35")).toBe("CNPJ");
  });

  it("masks documents and phones, with a dash when absent", () => {
    expect(formatDocument("52998224725")).toBe("529.982.247-25");
    expect(formatDocument("11222333000181")).toBe("11.222.333/0001-81");
    expect(formatDocument(null)).toBe("—");
    expect(formatPhone("+5514999991111")).toBe("(14) 99999-1111");
    expect(formatPhone("")).toBe("—");
  });

  it("shows a contact as the person typed it", () => {
    expect(formatContact("+5514999991111")).toBe("(14) 99999-1111");
    expect(formatContact("ana@fazenda.com.br")).toBe("ana@fazenda.com.br");
  });
});

describe("values beyond what the browser keeps exact", () => {
  const LARGEST_BIGINT = Number("9223372036854775807");

  it("never throws for a sum the API capped at the largest 64-bit integer", () => {
    expect(TOO_LARGE_VALUE_TEXT).toBe("Valor muito grande");
    expect(formatMoney(LARGEST_BIGINT)).toBe(TOO_LARGE_VALUE_TEXT);
    expect(formatMoney(-LARGEST_BIGINT)).toBe(TOO_LARGE_VALUE_TEXT);
    expect(formatMoney(Number.MAX_SAFE_INTEGER + 1)).toBe(TOO_LARGE_VALUE_TEXT);
    expect(formatMoney(Number.POSITIVE_INFINITY)).toBe(TOO_LARGE_VALUE_TEXT);
  });

  it("still formats the largest safe integer to the cent", () => {
    expect(formatMoney(-Number.MAX_SAFE_INTEGER)).toBe(`−R$${NBSP}90.071.992.547.409,91`);
  });

  it("tells a value beyond the safe integers apart", () => {
    expect(isBeyondSafeInteger(Number.MAX_SAFE_INTEGER)).toBe(false);
    expect(isBeyondSafeInteger(-Number.MAX_SAFE_INTEGER)).toBe(false);
    expect(isBeyondSafeInteger(Number.MAX_SAFE_INTEGER + 1)).toBe(true);
    expect(isBeyondSafeInteger(Number.NaN)).toBe(false);
  });

  it("keeps refusing a value that is not integer cents", () => {
    expect(() => formatMoney(Number.NaN)).toThrow(TypeError);
    expect(() => formatMoney(0.5)).toThrow(TypeError);
  });
});
