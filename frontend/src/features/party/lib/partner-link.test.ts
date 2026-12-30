import { describe, expect, it } from "vitest";

import { noteSourceOf, returnPathOf, withPartner } from "./partner-link";

const search = (text: string) => new URLSearchParams(text);

describe("noteSourceOf", () => {
  it("reads the note, or the file of an import before it", () => {
    expect(noteSourceOf(search("nota=n1"))).toEqual({ noteId: "n1" });
    expect(noteSourceOf(search("lote=b1&arquivo=f1&nota=n1"))).toEqual({ batchId: "b1", fileId: "f1" });
  });

  it("is nothing without an address of a note, or with half of an import's", () => {
    expect(noteSourceOf(search("retorno=/fiscal/notas/n1"))).toBeNull();
    expect(noteSourceOf(search("lote=b1&nota=n1"))).toBeNull();
  });
});

describe("returnPathOf", () => {
  it("keeps the page and its parameters, without a partner chosen before nor a fragment", () => {
    expect(returnPathOf(search(`retorno=${encodeURIComponent("/fiscal/notas/n1?aba=dados&parceiro=p9#fim")}`))).toBe(
      "/fiscal/notas/n1?aba=dados",
    );
  });

  it.each([
    "https://exemplo.invalid/a",
    "//exemplo.invalid",
    "/.//exemplo.invalid",
    "/a/..//exemplo.invalid",
    "/\\exemplo.invalid",
    "/\n/exemplo.invalid",
    "javascript:alert(1)",
    "",
  ])("refuses %j, which isn't a page of the app", (address) => {
    expect(returnPathOf(search(`retorno=${encodeURIComponent(address)}`))).toBeNull();
  });

  it("is nothing when the address has none", () => {
    expect(returnPathOf(search("nota=n1"))).toBeNull();
  });
});

describe("withPartner", () => {
  it("adds the partner to the page's parameters", () => {
    expect(withPartner("/fiscal/notas/n1", "p1")).toBe("/fiscal/notas/n1?parceiro=p1");
    expect(withPartner("/compras/nova?nota=n1", "p1")).toBe("/compras/nova?nota=n1&parceiro=p1");
  });
});
