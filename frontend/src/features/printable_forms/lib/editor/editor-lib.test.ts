import { EditorState, TextSelection } from "prosemirror-state";
import { describe, expect, it } from "vitest";

import type { BodyBlock } from "../../api/types";
import { CATALOG, aDefinition, aFreeField } from "../../test/factories";
import { ChipCatalog, matchesSearch } from "../catalog";
import { enterCommand, insertPageBreak, setAlign, setStyle, toggleList, toolbarState } from "./commands";
import { PRESETS } from "../design";
import { bodyToDoc, chipsOf, countDoc, docToBody, docToPlain, pathToRange, plainToDoc, scalarLength, scalarToUnits } from "./convert";
import { cleanPastedHtml, cleanText } from "./paste";
import { documentSchema } from "./schema";

function stateOf(body: BodyBlock[], from?: number, to?: number) {
  const doc = bodyToDoc(body);
  const state = EditorState.create({ doc });
  return from === undefined ? state : state.apply(state.tr.setSelection(TextSelection.create(doc, from, to ?? from)));
}

function apply(state: EditorState, command: (state: EditorState, dispatch: (tr: EditorState["tr"]) => void) => boolean) {
  let next = state;
  command(state, (tr) => {
    next = state.apply(tr);
  });
  return next;
}

describe("definition conversion", () => {
  it("round-trips the ADR example body, marks and chips included", () => {
    const body = aDefinition().body;
    expect(docToBody(bodyToDoc(body))).toEqual(body);
  });

  it("groups consecutive list items of one style into one list and splits on a style change", () => {
    const body: BodyBlock[] = [
      { type: "list", style: "numbered", align: "justify", items: [{ content: [{ type: "text", text: "Um" }] }, { content: [{ type: "text", text: "Dois" }] }] },
      { type: "list", style: "bulleted", align: "left", items: [{ content: [{ type: "text", text: "Três" }] }] },
      { type: "page_break" },
    ];
    expect(docToBody(bodyToDoc(body))).toEqual(body);
  });

  it("sends an empty text as an empty body", () => {
    expect(docToBody(bodyToDoc([]))).toEqual([]);
  });

  it("counts characters in Unicode scalar values, chips and line breaks as one each", () => {
    const doc = bodyToDoc([
      { type: "paragraph", align: "justify", content: [{ type: "text", text: "a😀" }, { type: "line_break" }, { type: "variable", key: "partner.name" }] },
    ]);
    expect(countDoc(doc)).toEqual({ chars: 4, chips: 1, blocks: 1 });
    expect(scalarLength("😀é")).toBe(2);
    expect(scalarToUnits("😀ab", 1)).toBe(2);
  });

  it("counts the header and the footer with the text", () => {
    const design = { style: PRESETS.classico, header: { logo: { source: "none" as const }, title: "Título", subtitle: "Ação" }, footer: { company: [], text: "Fim" } };
    expect(countDoc(bodyToDoc([], design))).toEqual({ chars: 13, chips: 0, blocks: 0 });
    expect(countDoc(bodyToDoc([{ type: "paragraph", align: "left", content: [{ type: "text", text: "ab" }] }], design)).chars).toBe(15);
  });

  it("maps an API path with an offset to the offending character", () => {
    const doc = bodyToDoc([{ type: "paragraph", align: "justify", content: [{ type: "text", text: "😀 tem ☃" }] }]);
    const range = pathToRange(doc, "body.0.content.0", 6);
    expect(range).not.toBeNull();
    expect(doc.textBetween(range?.from ?? 0, range?.to ?? 0)).toBe("☃");
  });

  it("maps a chip path inside a list item", () => {
    const doc = bodyToDoc([
      { type: "paragraph", align: "justify", content: [] },
      { type: "list", style: "numbered", align: "justify", items: [{ content: [] }, { content: [{ type: "text", text: "x" }, { type: "variable", key: "contract.number" }] }] },
    ]);
    const range = pathToRange(doc, "body.1.items.1.content.1");
    expect(range?.kind).toBe("chip");
    expect(doc.nodeAt(range?.from ?? 0)?.attrs.key).toBe("contract.number");
    expect(chipsOf(doc)).toHaveLength(1);
  });

  it("converts signature lines to and from the one-line editor", () => {
    const inlines = [{ type: "text" as const, text: "VENDEDOR " }, { type: "variable" as const, key: "partner.name" }];
    expect(docToPlain(plainToDoc(inlines))).toEqual(inlines);
  });
});

describe("editor commands", () => {
  const paragraph = (text: string, align: "justify" | "left" | "center" = "justify"): BodyBlock => ({
    type: "paragraph",
    align,
    content: text ? [{ type: "text", text }] : [],
  });

  it("turns a justified paragraph into a centered Título, and keeps a custom alignment", () => {
    const titled = apply(stateOf([paragraph("Abc")], 2), setStyle("heading1"));
    expect(docToBody(titled.doc)[0]).toMatchObject({ type: "heading", level: 1, align: "center" });
    const kept = apply(stateOf([paragraph("Abc", "left")], 2), setStyle("heading1"));
    expect(docToBody(kept.doc)[0]).toMatchObject({ type: "heading", align: "left" });
    expect(toolbarState(titled).style).toBe("heading1");
  });

  it("starts a justified paragraph after a Título, and leaves a list on an empty item", () => {
    const heading: BodyBlock = { type: "heading", level: 1, align: "center", content: [{ type: "text", text: "T" }] };
    const split = apply(stateOf([heading], 2), enterCommand);
    expect(docToBody(split.doc)[1]).toEqual({ type: "paragraph", align: "justify", content: [] });
    const list: BodyBlock = { type: "list", style: "bulleted", align: "justify", items: [{ content: [{ type: "text", text: "a" }] }, { content: [] }] };
    const left = apply(stateOf([list], 4), enterCommand);
    expect(docToBody(left.doc)[1]).toEqual({ type: "paragraph", align: "justify", content: [] });
  });

  it("toggles a numbered list, switches its kind and aligns the whole list", () => {
    const listed = apply(stateOf([paragraph("a"), paragraph("b")], 1, 5), toggleList("numbered"));
    expect(docToBody(listed.doc)).toEqual([
      { type: "list", style: "numbered", align: "justify", items: [{ content: [{ type: "text", text: "a" }] }, { content: [{ type: "text", text: "b" }] }] },
    ]);
    const aligned = apply(listed.apply(listed.tr.setSelection(TextSelection.create(listed.doc, 1))), setAlign("center"));
    expect(docToBody(aligned.doc)[0]).toMatchObject({ align: "center" });
    const back = apply(listed, toggleList("numbered"));
    expect(docToBody(back.doc).every((block) => block.type === "paragraph")).toBe(true);
  });

  it("inserts a page break after the block under the cursor, with a paragraph after it", () => {
    const next = apply(stateOf([paragraph("a")], 1), insertPageBreak);
    expect(docToBody(next.doc).map((block) => block.type)).toEqual(["paragraph", "page_break", "paragraph"]);
    expect(next.selection.$from.parent.type).toBe(documentSchema.nodes.paragraph);
  });
});

describe("paste cleaning", () => {
  it("keeps the text of a table, one paragraph per cell in reading order, and says something was dropped", () => {
    const cleaned = cleanPastedHtml("<table><tr><td>A1</td><td>B1</td></tr><tr><td>A2</td><td><p>B2</p></td></tr></table>");
    expect(cleaned.dropped).toBe(true);
    expect(cleaned.html).toBe("<p>A1</p><p>B1</p><p>A2</p><p>B2</p>");
  });

  it("drops images, keeps link text, and reports dropped fonts and colors", () => {
    const cleaned = cleanPastedHtml('<p><img src="x.png"><a href="https://exemplo.com">texto</a> <span style="color: red">cor</span></p>');
    expect(cleaned.html).not.toContain("img");
    expect(cleaned.html).toContain("texto");
    expect(cleaned.dropped).toBe(true);
    expect(cleanPastedHtml("<p><b>negrito</b></p>").dropped).toBe(false);
  });

  it("turns Word list paragraphs into list items by their marker", () => {
    const html =
      '<p class="MsoListParagraph"><span style="mso-list:Ignore">1.</span>Primeira</p><p class="MsoListParagraph"><span style="mso-list:Ignore">·</span>Item</p>';
    const cleaned = cleanPastedHtml(html);
    expect(cleaned.html).toBe('<li data-list="numbered">Primeira</li><li data-list="bulleted">Item</li>');
  });

  it("turns a tab into a space and removes soft hyphens, zero-width and control characters", () => {
    const text = ["a", String.fromCodePoint(0x09), "b", String.fromCodePoint(0xad), "c", String.fromCodePoint(0x200b), "d", String.fromCodePoint(0x07)].join("");
    expect(cleanText(text)).toBe("a bcd");
  });
});

describe("chip catalog", () => {
  it("names the partner group by the role and marks variables the data source does not offer", () => {
    const purchase = new ChipCatalog(CATALOG, "purchase_contract", "seller", [aFreeField()]);
    expect(purchase.chip("variable", "partner.document")).toEqual({
      text: "Vendedor › CPF/CNPJ",
      aria: "Variável: Vendedor, CPF/CNPJ",
      error: null,
    });
    const sale = new ChipCatalog(CATALOG, "sale_contract", "buyer", []);
    expect(sale.chip("variable", "contract.premium_per_sack").error).toBe("Esta variável não existe para os dados escolhidos.");
    expect(sale.chip("variable", "partner.name").text).toBe("Comprador › Nome");
    const none = new ChipCatalog(CATALOG, "none", null, []);
    expect(none.chip("variable", "partner.name").aria).toBe("Variável: Parceiro, Nome. Esta variável não existe para os dados escolhidos.");
  });

  it("marks a removed free field and offers groups by data source", () => {
    const catalog = new ChipCatalog(CATALOG, "partner", "producer", [aFreeField()]);
    expect(catalog.chip("free_field", "f_gonexxxx")).toMatchObject({ text: "Campos livres › (removido)", error: "Este campo livre foi removido." });
    expect(catalog.pickerGroups().map((group) => group.label)).toEqual(["Empresa", "Produtor", "Data", "Documento", "Campos livres"]);
    expect(catalog.knows("variable", "partner.name")).toBe(true);
    expect(catalog.knows("variable", "partner.margin")).toBe(false);
    expect(catalog.knows("free_field", "f_localent")).toBe(true);
  });

  it("searches group and item together, ignoring case and accents", () => {
    const item = { id: "x", group: "Vendedor", label: "Inscrição estadual", kind: "variable" as const, value: "partner.state_registration" };
    expect(matchesSearch(item, "vendedor inscricao")).toBe(true);
    expect(matchesSearch(item, "comprador")).toBe(false);
  });
});
