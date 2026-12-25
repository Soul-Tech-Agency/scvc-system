import { describe, expect, it } from "vitest";

import { parseExternalUrl, splitLinks } from "./external-url";

describe("parseExternalUrl", () => {
  it.each([
    "javascript:alert(1)",
    "data:text/html,x",
    "//loja.example/a",
    "loja.example",
    "ftp://loja.example/a",
    "https://ana:segredo@loja.example/a",
    "https://ana@loja.example/a",
    "https://loja.example/a b",
    "https://loja.example\\@outra.example",
    "https://loja.example/\u202Egpj",
    "https://",
  ])("refuses %s", (address) => {
    expect(parseExternalUrl(address)).toBeNull();
  });

  it("answers the address with its host in ASCII", () => {
    expect(parseExternalUrl(" https://Loja.example/Produto?x=1 ")).toEqual({ href: "https://loja.example/Produto?x=1", host: "loja.example" });
    expect(parseExternalUrl("http://lojá.example:8080/")?.host).toMatch(/^xn--.*\.example:8080$/);
  });
});

describe("splitLinks", () => {
  it("finds the addresses and leaves the punctuation and the rest as text", () => {
    expect(splitLinks("Veja https://loja.example/a, e (http://outra.example).").map((part) => [part.text, part.url?.host ?? null])).toEqual([
      ["Veja ", null],
      ["https://loja.example/a", "loja.example"],
      [", e (", null],
      ["http://outra.example", "outra.example"],
      [").", null],
    ]);
  });

  it("keeps an unsafe address and markup as text", () => {
    const text = "javascript:alert(1) <b>oi</b> https://a:b@loja.example";
    expect(splitLinks(text)).toEqual([{ text, url: null }]);
  });
});
