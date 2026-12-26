import { DOMParser as PmDomParser, Slice } from "prosemirror-model";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BodyBlock } from "../../api/types";
import { CATALOG, aFreeField } from "../../test/factories";
import { ChipCatalog } from "../catalog";
import { bodyToDoc, countDoc, docToBody, pathToRange, scalarLength } from "./convert";
import { cleanPastedHtml, cleanSlice, cleanText } from "./paste";
import { documentSchema } from "./schema";

afterEach(() => {
  vi.restoreAllMocks();
  delete (globalThis as { __pwned?: number }).__pwned;
});

function parseHtml(html: string) {
  const cleaned = cleanPastedHtml(html);
  const holder = new DOMParser().parseFromString(`<body>${cleaned.html}</body>`, "text/html").body;
  return PmDomParser.fromSchema(documentSchema).parse(holder);
}

function nodeTypes(doc: ReturnType<typeof parseHtml>): string[] {
  const names = new Set<string>();
  doc.descendants((node) => {
    names.add(node.type.name);
  });
  return [...names];
}

describe("pasted HTML is parsed in an inert document", () => {
  it("parses with DOMParser and never touches the live document", () => {
    const parse = vi.spyOn(DOMParser.prototype, "parseFromString");
    const before = document.body.innerHTML;
    const append = vi.spyOn(document.body, "appendChild");
    cleanPastedHtml('<p>texto</p><img src="x" onerror="globalThis.__pwned=1"><script>globalThis.__pwned=2</script>');
    expect(parse).toHaveBeenCalledTimes(1);
    expect(parse.mock.calls[0][1]).toBe("text/html");
    expect(append).not.toHaveBeenCalled();
    expect(document.body.innerHTML).toBe(before);
    expect((globalThis as { __pwned?: number }).__pwned).toBeUndefined();
  });

  it("strips scripts, styles and event handler attributes from what it returns", () => {
    const cleaned = cleanPastedHtml(
      '<style>p{color:red}</style><script>x()</script><p onclick="x()" onmouseover="x()">ok</p><img src=x onerror=x()><iframe src="https://evil.example"></iframe><svg onload="x()"></svg>',
    );
    expect(cleaned.html).toBe('<p onclick="x()" onmouseover="x()">ok</p>');
    const doc = parseHtml('<p onclick="x()">ok</p>');
    expect(doc.textContent).toBe("ok");
  });
});

describe("no link, image or HTML node survives the schema", () => {
  it("keeps the text of a link and drops the href, including a javascript: one", () => {
    const doc = parseHtml('<p><a href="javascript:alert(1)">clique</a> <a href="https://exemplo.com/x">site</a></p>');
    expect(JSON.stringify(doc.toJSON())).not.toMatch(/href|javascript|exemplo/);
    expect(doc.textContent).toBe("clique site");
    expect(nodeTypes(doc).sort()).toEqual(["paragraph", "text"]);
  });

  it("drops images, embeds, forms and raw markup, keeping only the schema's node types", () => {
    const html =
      '<h1>T</h1><p><img src="data:image/png;base64,AAAA" alt="x">a</p><object data="x"></object><embed src="x"><video src="x"></video><form><input value="v"><button>b</button></form><div><b>c</b></div><ul><li>i</li></ul><blockquote>q</blockquote><pre>p</pre>';
    const doc = parseHtml(html);
    const allowed = new Set(Object.keys(documentSchema.nodes));
    for (const name of nodeTypes(doc)) expect(allowed.has(name)).toBe(true);
    expect(JSON.stringify(doc.toJSON())).not.toMatch(/img|src|data:|<|>/);
  });

  it("has no link mark or node in the schema, and builds an image only from the definition", () => {
    expect(Object.keys(documentSchema.marks).sort()).toEqual(["bold", "italic", "underline"]);
    expect(Object.keys(documentSchema.nodes).filter((name) => /link|image|html|embed/i.test(name))).toEqual(["image"]);
    expect(documentSchema.nodes.image.spec.parseDOM).toBeUndefined();
    const { html, dropped } = cleanPastedHtml('<p>a</p><div data-document-image="left">x</div>');
    expect(html).toBe("<p>a</p>");
    expect(dropped).toBe(true);
  });

  it("reads a copied page break as a page break", () => {
    const doc = parseHtml('<p>a</p><div data-page-break="" role="separator">Quebra de página</div><p>b</p>');
    expect(doc.children.map((node) => node.type.name)).toEqual(["paragraph", "page_break", "paragraph"]);
    expect(doc.textContent).toBe("ab");
  });

  it("does not turn pasted HTML-looking text into markup", () => {
    const doc = bodyToDoc([{ type: "paragraph", align: "justify", content: [{ type: "text", text: '<img src=x onerror="x()">' }] }]);
    expect(nodeTypes(doc).sort()).toEqual(["paragraph", "text"]);
    expect(docToBody(doc)).toEqual([{ type: "paragraph", align: "justify", content: [{ type: "text", text: '<img src=x onerror="x()">' }] }]);
  });
});

describe("pasted chips are checked against the catalog and free_fields", () => {
  const catalog = new ChipCatalog(CATALOG, "purchase_contract", "seller", [aFreeField({ id: "f_localent" })]);
  const keep = (type: "variable" | "free_field", value: string) => catalog.knows(type, value);

  function sliceOf(html: string) {
    const doc = parseHtml(html);
    return new Slice(doc.content, 0, 0);
  }

  it("keeps a known variable and a free field of this template", () => {
    const slice = cleanSlice(sliceOf('<p>a<span data-variable="partner.name"></span><span data-free-field="f_localent"></span></p>'), keep);
    expect(JSON.stringify(slice.content.toJSON())).toContain("partner.name");
    expect(JSON.stringify(slice.content.toJSON())).toContain("f_localent");
  });

  it("drops a variable that is not in the catalog and a free field of another template", () => {
    const slice = cleanSlice(
      sliceOf('<p>a<span data-variable="partner.password"></span><span data-variable="__proto__"></span><span data-free-field="f_otherxxx"></span><span data-free-field=""></span>b</p>'),
      keep,
    );
    const json = JSON.stringify(slice.content.toJSON());
    expect(json).not.toMatch(/partner\.password|__proto__|f_otherxxx/);
    expect(slice.content.textBetween(0, slice.content.size)).toBe("ab");
    expect(countDocOf(slice)).toBe(0);
  });

  it("drops a chip that names a variable of the catalog with a different case or padding", () => {
    expect(catalog.knows("variable", "Partner.Name")).toBe(false);
    expect(catalog.knows("variable", " partner.name")).toBe(false);
    expect(catalog.knows("variable", "constructor")).toBe(false);
    expect(catalog.knows("free_field", "f_localent ")).toBe(false);
  });

  function countDocOf(slice: Slice): number {
    let chips = 0;
    slice.content.descendants((node) => {
      if (node.type.name === "variable" || node.type.name === "free_field") chips += 1;
    });
    return chips;
  }
});

describe("labels are text", () => {
  it("renders a free field label with markup as plain text in the chip name", () => {
    const label = '<img src=x onerror="x()"><b>forte</b>';
    const catalog = new ChipCatalog(CATALOG, "none", null, [aFreeField({ id: "f_localent", label })]);
    const info = catalog.chip("free_field", "f_localent");
    expect(info.text).toBe(`Campos livres › ${label}`);
    expect(info.aria).toBe(`Variável: Campos livres, ${label}`);
  });
});

describe("counts and offsets are in Unicode scalar values", () => {
  const paragraph = (text: string): BodyBlock => ({ type: "paragraph", align: "justify", content: [{ type: "text", text }] });

  it("counts an emoji as one, a combining sequence as its scalars and a ZWJ family as five", () => {
    expect(scalarLength("😀")).toBe(1);
    expect(scalarLength("e\u0301")).toBe(2);
    expect(scalarLength("\u00e9")).toBe(1);
    expect(scalarLength("👨‍👩‍👧")).toBe(5);
    expect(scalarLength("🇧🇷")).toBe(2);
    expect(countDoc(bodyToDoc([paragraph("😀e\u0301👨‍👩‍👧")])).chars).toBe(1 + 2 + 5);
  });

  it("does not count a lone surrogate pair as two characters in the body", () => {
    expect(countDoc(bodyToDoc([paragraph("𝒳𝒴𝒵")])).chars).toBe(3);
  });

  it("maps an offset after emoji and combining marks to the right character", () => {
    const text = "😀e\u0301X😀Y";
    const doc = bodyToDoc([paragraph(text)]);
    const scalars = [...text];
    const target = scalars.indexOf("Y");
    const range = pathToRange(doc, "body.0.content.0", target);
    expect(doc.textBetween(range?.from ?? 0, range?.to ?? 0)).toBe("Y");
    const emoji = pathToRange(doc, "body.0.content.0", 4);
    expect(doc.textBetween(emoji?.from ?? 0, emoji?.to ?? 0)).toBe("😀");
    const combining = pathToRange(doc, "body.0.content.0", 2);
    expect(doc.textBetween(combining?.from ?? 0, combining?.to ?? 0)).toBe("\u0301");
  });

  it("removes control, format and line-separator characters from pasted text but keeps line feeds", () => {
    const dirty = ["a", "​", "‮", " ", "\u0000", "﻿", "⁦", "\r\n", "b"].join("");
    expect(cleanText(dirty)).toBe("a\nb");
    expect(cleanText("🙂­🙂")).toBe("🙂🙂");
  });
});
