import { describe, expect, it } from "vitest";
import {
  brToIso,
  count,
  fixErrorsSummary,
  isBefore,
  isoToBr,
  keyError,
  maskDate,
  parseBrDate,
  scaleIdError,
  serverError,
  startDateError,
  trimUrl,
  urlError,
  toleranceError,
  windowDaysError,
} from "./format";

describe("dates", () => {
  it("masks typed digits as dd/mm/aaaa", () => {
    expect(maskDate("0")).toBe("0");
    expect(maskDate("011")).toBe("01/1");
    expect(maskDate("01102026")).toBe("01/10/2026");
    expect(maskDate("01/10/20269")).toBe("01/10/2026");
    expect(maskDate("a1b2")).toBe("12");
  });

  it("parses only real dates", () => {
    expect(parseBrDate("01/10/2026")).toEqual({ y: 2026, m: 10, d: 1 });
    expect(parseBrDate("31/02/2026")).toBeNull();
    expect(parseBrDate("1/10/2026")).toBeNull();
    expect(isoToBr("2026-10-01")).toBe("01/10/2026");
    expect(brToIso("01/10/2026")).toBe("2026-10-01");
  });

  it("validates the start date with the spec texts", () => {
    const today = "29/10/2026";
    expect(startDateError("", today)).toBe("Escolha a data inicial.");
    expect(startDateError("31/02/2026", today)).toBe("Digite uma data válida, como 01/10/2026.");
    expect(startDateError("30/10/2026", today)).toBe("A data não pode ser no futuro.");
    expect(startDateError("31/12/1999", today)).toBe("Digite uma data válida.");
    expect(startDateError("29/10/2026", today)).toBeNull();
    expect(isBefore("28/09/2026", "29/09/2026")).toBe(true);
    expect(isBefore("29/09/2026", "29/09/2026")).toBe(false);
  });
});

describe("fields", () => {
  it("checks the address", () => {
    expect(urlError("")).toBe("Informe o endereço do sistema.");
    expect(urlError("http://api.exemplo.com.br")).toBe("O endereço deve começar com https://.");
    expect(urlError("http://localhost:8080")).toBeNull();
    expect(urlError("https://u:p@api.exemplo.com.br")).toBe("O endereço não pode ter usuário ou senha.");
    expect(urlError("https://api.exemplo.com.br/")).toBeNull();
    expect(trimUrl(" https://a.b/// ")).toBe("https://a.b");
  });

  it("checks the key, the scale id, the server and the window", () => {
    expect(keyError("", false)).toBe("Informe a chave de integração.");
    expect(keyError("", true)).toBeNull();
    expect(keyError("semponto", false)).toBe("Cole a chave inteira, como o sistema mostrou.");
    expect(keyError("k1.s3cret", false)).toBeNull();
    expect(keyError(" k1.s3cret ", false)).toBe("Cole a chave inteira, como o sistema mostrou.");
    expect(scaleIdError("123")).toMatch(/formato/);
    expect(scaleIdError("7b0d3c8e-2f4a-4d1e-9a6b-1c2d3e4f5a6b")).toBeNull();
    expect(serverError("localhost\\SQLEXPRESS")).toBeNull();
    expect(serverError("servidor,1433")).toBeNull();
    expect(serverError("a b")).not.toBeNull();
    expect(serverError("x,70000")).not.toBeNull();
    expect(windowDaysError("91")).toBe("Digite de 1 a 90 dias.");
    expect(windowDaysError("30")).toBeNull();
    for (const ok of ["", "0", "1", "0,5", "2.25", "100", "1,250"]) expect(toleranceError(ok)).toBeNull();
    for (const bad of ["-1", "100,001", "0,0001", "um", ",5", "5,", "1e2"]) {
      expect(toleranceError(bad)).toBe("Digite de 0 a 100 kg, com até 3 casas decimais.");
    }
  });

  it("formats summaries and counts", () => {
    expect(fixErrorsSummary(1)).toBe("Corrija 1 campo para salvar.");
    expect(fixErrorsSummary(2)).toBe("Corrija 2 campos para salvar.");
    expect(count(1200)).toBe("999+");
  });
});
