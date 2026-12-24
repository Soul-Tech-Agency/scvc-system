import { describe, expect, it } from "vitest";

import { DOCUMENT_LIMITS } from "../test/factories";
import { checkNumber, fieldError, toFreeValues } from "./issue-form";
import type { FreeField } from "../api/types";

const MAX = "100000000000";

describe("free values of an issue", () => {
  it("reads pt-BR numbers with string math and refuses a dot decimal", () => {
    expect(checkNumber("1.250,5", 2, MAX)).toEqual({ value: "1250.5", error: null });
    expect(checkNumber("1.7", 2, MAX).error).toBe("Use vírgula para os decimais.");
    expect(checkNumber("1,234", 2, MAX).error).toBe("Use no máximo 2 casas decimais.");
    expect(checkNumber("100.000.000.000", 0, MAX)).toEqual({ value: "100000000000", error: null });
    expect(checkNumber("100000000000,01", 2, MAX).error).toBe("Informe um valor entre 0 e 100.000.000.000.");
    expect(checkNumber("-1", 2, MAX).error).toBe("Informe um valor entre 0 e 100.000.000.000.");
  });

  it("counts characters in Unicode scalar values and limits the line feeds of a long text", () => {
    const short: FreeField = { id: "f_aaaaaaaa", label: "Produto", type: "short_text", max_chars: 2, required: true };
    expect(fieldError(short, "😀😀", DOCUMENT_LIMITS)).toBeNull();
    expect(fieldError(short, "😀😀😀", DOCUMENT_LIMITS)).toBe("O texto passa do limite de 2 caracteres.");
    expect(fieldError(short, "  ", DOCUMENT_LIMITS)).toBe("Preencha Produto.");
    const long: FreeField = { id: "f_bbbbbbbb", label: "Obs", type: "long_text", max_chars: 1000, required: false };
    expect(fieldError(long, "a\n".repeat(51), DOCUMENT_LIMITS)).toBe("O texto pode ter no máximo 50 quebras de linha.");
  });

  it("validates money and dates and builds the API values", () => {
    const fields: FreeField[] = [
      { id: "f_money222", label: "Preço", type: "money", required: true },
      { id: "f_date2222", label: "Entrega", type: "date", required: false },
      { id: "f_long2222", label: "Obs", type: "long_text", max_chars: 1000, required: false },
    ];
    expect(fieldError(fields[0], null, DOCUMENT_LIMITS)).toBe("Preencha Preço.");
    expect(fieldError(fields[0], { invalid: "x" }, DOCUMENT_LIMITS)).toBe("Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00.");
    expect(fieldError(fields[1], "31/02", DOCUMENT_LIMITS)).toBe("Data inválida. Use dd/mm/aaaa.");
    expect(toFreeValues(fields, { f_money222: 11850, f_date2222: "2026-12-22", f_long2222: "a\r\nb" }, DOCUMENT_LIMITS)).toEqual({
      f_money222: 11850,
      f_date2222: "2026-12-22",
      f_long2222: "a\nb",
    });
  });
});
