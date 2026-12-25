import { Schema, type DOMOutputSpec, type MarkSpec, type NodeSpec } from "prosemirror-model";

import type { Align } from "../../api/types";

export const PAGE_BREAK_LABEL = "Quebra de página";
export const PARAGRAPH_ALIGN: Align = "justify";
export const TITLE_ALIGN: Align = "center";

const ALIGNS: readonly Align[] = ["left", "center", "right", "justify"];

const ALIGN_CLASS: Record<Align, string> = {
  left: "text-left",
  center: "text-center",
  right: "text-right",
  justify: "text-justify",
};

function readAlign(dom: HTMLElement, fallback: Align): Align {
  const value = (dom.getAttribute("data-align") ?? dom.style.textAlign ?? dom.getAttribute("align") ?? "").toLowerCase();
  if (value === "start") return "left";
  if (value === "end") return "right";
  return (ALIGNS as readonly string[]).includes(value) ? (value as Align) : fallback;
}

function alignAttrs(align: Align) {
  return { "data-align": align, class: ALIGN_CLASS[align] };
}

const paragraph: NodeSpec = {
  group: "block",
  content: "inline*",
  attrs: { align: { default: PARAGRAPH_ALIGN } },
  parseDOM: [
    { tag: "p", getAttrs: (dom) => ({ align: readAlign(dom, PARAGRAPH_ALIGN) }) },
    { tag: "div", getAttrs: (dom) => ({ align: readAlign(dom, PARAGRAPH_ALIGN) }) },
    { tag: "td", getAttrs: () => ({ align: PARAGRAPH_ALIGN }) },
    { tag: "th", getAttrs: () => ({ align: PARAGRAPH_ALIGN }) },
  ],
  toDOM: (node): DOMOutputSpec => ["p", { ...alignAttrs(node.attrs.align as Align), class: `my-2 ${ALIGN_CLASS[node.attrs.align as Align]}` }, 0],
};

const heading: NodeSpec = {
  group: "block",
  content: "inline*",
  defining: true,
  attrs: { level: { default: 1 }, align: { default: TITLE_ALIGN } },
  parseDOM: [
    { tag: "h1", priority: 60, getAttrs: (dom) => ({ level: 1, align: readAlign(dom, TITLE_ALIGN) }) },
    ...["h2", "h3", "h4", "h5", "h6"].map((tag) => ({
      tag,
      priority: 60,
      getAttrs: (dom: HTMLElement) => ({ level: 2, align: readAlign(dom, PARAGRAPH_ALIGN) }),
    })),
    { tag: "p.MsoTitle", priority: 60, getAttrs: (dom) => ({ level: 1, align: readAlign(dom, TITLE_ALIGN) }) },
    { tag: "p.MsoSubtitle", priority: 60, getAttrs: (dom) => ({ level: 2, align: readAlign(dom, PARAGRAPH_ALIGN) }) },
  ],
  toDOM: (node): DOMOutputSpec => {
    const level = node.attrs.level as number;
    const size = level === 1 ? "text-xl" : "text-lg";
    return ["p", { ...alignAttrs(node.attrs.align as Align), "data-heading": String(level), class: `my-3 font-bold ${size} ${ALIGN_CLASS[node.attrs.align as Align]}` }, 0];
  },
};

function listStyleOf(dom: HTMLElement): "numbered" | "bulleted" {
  const marked = dom.getAttribute("data-list");
  if (marked === "numbered" || marked === "bulleted") return marked;
  return dom.closest("ol") ? "numbered" : "bulleted";
}

const listItem: NodeSpec = {
  group: "block",
  content: "inline*",
  attrs: { style: { default: "bulleted" }, align: { default: PARAGRAPH_ALIGN } },
  parseDOM: [
    {
      tag: "li",
      priority: 60,
      getAttrs: (dom) => ({
        style: listStyleOf(dom),
        align: readAlign(dom, PARAGRAPH_ALIGN),
      }),
    },
  ],
  toDOM: (node): DOMOutputSpec => [
    "p",
    {
      ...alignAttrs(node.attrs.align as Align),
      "data-list": node.attrs.style as string,
      class: `relative my-1 pl-8 before:absolute before:left-2 before:content-[attr(data-marker)] ${ALIGN_CLASS[node.attrs.align as Align]}`,
    },
    0,
  ],
};

const pageBreak: NodeSpec = {
  group: "block",
  atom: true,
  selectable: true,
  parseDOM: [{ tag: "div[data-page-break]" }],
  toDOM: (): DOMOutputSpec => [
    "div",
    {
      "data-page-break": "",
      role: "separator",
      "aria-label": PAGE_BREAK_LABEL,
      class: "my-3 border-t-2 border-dashed border-muted-foreground pt-1 text-center text-xs text-muted-foreground",
    },
    PAGE_BREAK_LABEL,
  ],
};

function chipSpec(attr: "key" | "id", dataAttr: string): NodeSpec {
  return {
    group: "inline",
    inline: true,
    atom: true,
    selectable: true,
    draggable: false,
    attrs: { [attr]: { default: "" } },
    parseDOM: [{ tag: `span[${dataAttr}]`, getAttrs: (dom) => ({ [attr]: dom.getAttribute(dataAttr) ?? "" }) }],
    toDOM: (node): DOMOutputSpec => ["span", { [dataAttr]: node.attrs[attr] as string }, node.attrs[attr] as string],
  };
}

const variable = chipSpec("key", "data-variable");
const freeField = chipSpec("id", "data-free-field");

const hardBreak: NodeSpec = {
  group: "inline",
  inline: true,
  selectable: false,
  parseDOM: [{ tag: "br" }],
  toDOM: (): DOMOutputSpec => ["br"],
};

function weightIsBold(value: string): boolean {
  return value === "bold" || value === "bolder" || (/^\d+$/.test(value) && Number(value) >= 600);
}

const bold: MarkSpec = {
  parseDOM: [
    { tag: "strong" },
    { tag: "b", getAttrs: (dom) => (dom.style.fontWeight === "normal" ? false : null) },
    { style: "font-weight", getAttrs: (value) => (weightIsBold(value) ? null : false) },
  ],
  toDOM: (): DOMOutputSpec => ["strong", 0],
};

const italic: MarkSpec = {
  parseDOM: [{ tag: "em" }, { tag: "i" }, { style: "font-style=italic" }],
  toDOM: (): DOMOutputSpec => ["em", 0],
};

const underline: MarkSpec = {
  parseDOM: [{ tag: "u" }, { style: "text-decoration", getAttrs: (value) => (value.includes("underline") ? null : false) }],
  toDOM: (): DOMOutputSpec => ["u", 0],
};

export const documentSchema = new Schema({
  nodes: {
    doc: { content: "block+", attrs: { design: { default: null } } },
    paragraph,
    heading,
    list_item: listItem,
    page_break: pageBreak,
    text: { group: "inline" },
    variable,
    free_field: freeField,
    hard_break: hardBreak,
  },
  marks: { bold, italic, underline },
});

export const lineSchema = new Schema({
  nodes: {
    doc: { content: "line" },
    line: {
      content: "(text | variable | free_field)*",
      parseDOM: [{ tag: "p" }],
      toDOM: (): DOMOutputSpec => ["p", 0],
    },
    text: {},
    variable,
    free_field: freeField,
  },
  marks: {},
});
