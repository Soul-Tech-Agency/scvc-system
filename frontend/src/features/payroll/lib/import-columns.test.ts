import { describe, expect, it } from "vitest";

import { decodeLikeTheServer, problemsCsv } from "./import-columns";

describe("problemsCsv", () => {
  it("neutralizes cells that a spreadsheet would read as a formula", () => {
    const csv = problemsCsv([
      { row: 2, column: "=HYPERLINK()", code: "x", severity: "error", message: "+1" },
      { row: 3, column: "\tcpf", code: "x", severity: "error", message: "\r@SUM(A1)" },
      { row: 4, column: "-2", code: "x", severity: "warning", message: "normal" },
    ]);
    const lines = csv.split("\r\n");
    expect(lines[1]).toBe(`"2";"'=HYPERLINK()";"Erro";"'+1"`);
    expect(lines[2]).toBe(`"3";"'\tcpf";"Erro";"'\r@SUM(A1)"`);
    expect(lines[3]).toBe(`"4";"'-2";"Aviso";"normal"`);
  });
});

describe("decodeLikeTheServer", () => {
  it("reads UTF-8 with or without BOM, else Windows-1252", () => {
    const text = "Salário base;Referência";
    const utf8 = new TextEncoder().encode(text);
    expect(decodeLikeTheServer(utf8)).toBe(text);
    expect(decodeLikeTheServer(new Uint8Array([0xef, 0xbb, 0xbf, ...utf8]))).toBe(text);
    expect(decodeLikeTheServer(Uint8Array.from([...text].map((character) => character.charCodeAt(0))))).toBe(text);
  });
});
