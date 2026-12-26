import { DOMParser as PmDomParser, DOMSerializer, Slice } from "prosemirror-model";
import { history, undo } from "prosemirror-history";
import { EditorState, TextSelection, type Command } from "prosemirror-state";
import { CellSelection, tableEditing } from "prosemirror-tables";
import { EditorView } from "prosemirror-view";
import { describe, expect, it } from "vitest";

import type { BodyBlock, TableBlock } from "../../api/types";
import { bodyToDoc, countDoc, docToBody, pathToRange } from "./convert";
import { enterCommand, toolbarState } from "./commands";
import { bodyPositions } from "./convert";
import { cleanPastedHtml, type TablePaste } from "./paste";
import { documentSchema } from "./schema";
import { SUMMARY_SOURCES, summaryTable } from "./summary-table";
import {
  addColumn,
  addProblems,
  addRow,
  cellCount,
  columnsPlugin,
  emptyTable,
  insertTable,
  moveTable,
  pasteInTable,
  removeColumn,
  removeRow,
  removeTable,
  setColumn,
  setTable,
  tabCommand,
  tableAt,
} from "./tables";

const LIMITS = { table_columns: 6, table_rows: 60, table_cells: 200, document_cells: 400 };
const PASTE: TablePaste = { limits: LIMITS, room: 400, look: "bands" };

const cell = (text: string) => ({ content: text === "" ? [] : [{ type: "text" as const, text }] });
const paragraph = (text: string): BodyBlock => ({ type: "paragraph", align: "justify", ...cell(text) });
const table = (rows: string[][], overrides: Partial<TableBlock> = {}): TableBlock => ({
  type: "table",
  look: "grid",
  header_row: true,
  columns: rows[0].map((_, index) => ({ width: index + 1, align: "left" })),
  rows: rows.map((row) => row.map(cell)),
  ...overrides,
});

function editorOf(body: BodyBlock[], path: string) {
  const doc = bodyToDoc(body);
  const at = (pathToRange(doc, path)?.from ?? 0) + 1;
  let state = EditorState.create({ doc, selection: TextSelection.create(doc, at), plugins: [history(), tableEditing(), columnsPlugin()] });
  return {
    get state() {
      return state;
    },
    run(command: Command) {
      return command(state, (tr) => {
        state = state.apply(tr);
      });
    },
    body: () => docToBody(state.doc),
    texts: () => textsOf(docToBody(state.doc)),
  };
}

const textsOf = (body: BodyBlock[]) =>
  body.flatMap((block) => (block.type === "table" ? [block.rows.map((row) => row.map(({ content }) => content.map((each) => (each.type === "text" ? each.text : `<${each.type}>`)).join("")))] : []));

describe("tables in the document", () => {
  it("keep every value from the API and back", () => {
    const body: BodyBlock[] = [
      paragraph("antes"),
      table([["Item", "Valor"], ["Soja", ""]], {
        look: "bands",
        header_row: false,
        columns: [
          { width: 3, align: "right" },
          { width: 12, align: "center" },
        ],
        rows: [
          [cell("Item"), { content: [{ type: "text", text: "a", marks: ["bold"] }, { type: "line_break" }, { type: "variable", key: "partner.name" }] }],
          [cell("Soja"), cell("")],
        ],
      }),
      { type: "page_break" },
    ];
    const doc = bodyToDoc(body);
    doc.check();
    expect(docToBody(doc)).toEqual(body);
    expect(countDoc(doc)).toEqual({ chars: 5 + 4 + 1 + 1 + 1 + 4, chips: 1, blocks: 3 });
    expect(bodyPositions(doc)).toHaveLength(3);
    const chip = pathToRange(doc, "body.1.rows.0.1.content.2");
    expect(chip?.kind).toBe("chip");
    expect(doc.nodeAt(chip?.from ?? 0)?.type.name).toBe("variable");
    const letter = pathToRange(doc, "body.1.rows.1.0.content.0", 2);
    expect(doc.textBetween(letter?.from ?? 0, letter?.to ?? 0)).toBe("j");
  });

  it("go after the block with the cursor, or at the start of an empty text, with the cursor in the first cell", () => {
    const editor = editorOf([paragraph("um"), paragraph("dois")], "body.0");
    editor.run(insertTable(emptyTable(2, 3, true, "lines")));
    expect(editor.body().map((block) => block.type)).toEqual(["paragraph", "table", "paragraph"]);
    expect(tableAt(editor.state)).toMatchObject({ row: 0, column: 0, look: "lines", headerRow: true });
    const empty = editorOf([], "body.0");
    empty.run(insertTable(emptyTable(1, 1, false, "grid")));
    expect(empty.body().map((block) => block.type)).toEqual(["table", "paragraph"]);
  });

  it("add and remove rows and columns, with the width of each column kept", () => {
    const editor = editorOf([table([["a", "b"], ["c", "d"]])], "body.0.rows.0.0");
    editor.run(addColumn);
    expect(editor.texts()).toEqual([[["a", "", "b"], ["c", "", "d"]]]);
    expect(tableAt(editor.state)?.columns.map((column) => column.width)).toEqual([1, 1, 2]);
    editor.run(addRow);
    expect(editor.texts()).toEqual([[["a", "", "b"], ["", "", ""], ["c", "", "d"]]]);
    expect(tableAt(editor.state)).toMatchObject({ row: 1, column: 1 });
    editor.run(removeRow);
    editor.run(removeColumn);
    expect(editor.texts()).toEqual([[["a", "b"], ["c", "d"]]]);
    expect(tableAt(editor.state)?.columns.map((column) => column.width)).toEqual([1, 2]);
    editor.run(undo);
    expect(tableAt(editor.state)?.columns).toHaveLength(3);
  });

  it("keep the last row and the last column", () => {
    const editor = editorOf([table([["a"]])], "body.0.rows.0.0");
    expect(editor.run(removeRow)).toBe(false);
    expect(editor.run(removeColumn)).toBe(false);
    editor.run(removeTable);
    expect(editor.body()).toEqual([]);
  });

  it("move over the block beside them, with the cursor in the same cell", () => {
    const editor = editorOf([paragraph("um"), table([["a", "b"]]), paragraph("dois")], "body.1.rows.0.1");
    editor.run(moveTable(-1));
    expect(editor.body().map((block) => block.type)).toEqual(["table", "paragraph", "paragraph"]);
    expect(tableAt(editor.state)).toMatchObject({ row: 0, column: 1 });
    expect(editor.run(moveTable(-1))).toBe(false);
    editor.run(moveTable(1));
    editor.run(moveTable(1));
    expect(editor.body().map((block) => block.type)).toEqual(["paragraph", "paragraph", "table"]);
  });

  it("change the look, the header and a column", () => {
    const editor = editorOf([table([["a", "b"]])], "body.0.rows.0.0");
    editor.run(setTable({ look: "lines", header_row: false }));
    editor.run(setColumn(1, { width: 5, align: "right" }));
    expect(editor.body()[0]).toMatchObject({ look: "lines", header_row: false, columns: [{ width: 1 }, { width: 5, align: "right" }] });
  });

  it("move by Tab between cells, leave at the edges and never add rows", () => {
    const editor = editorOf([paragraph("antes"), table([["a", "b"]])], "body.1.rows.0.0");
    editor.run(tabCommand(1));
    expect(tableAt(editor.state)).toMatchObject({ row: 0, column: 1 });
    editor.run(tabCommand(1));
    expect(tableAt(editor.state)).toBeNull();
    expect(editor.texts()).toEqual([[["a", "b"]]]);
    expect(editor.state.selection.$from.index(0)).toBe(2);
    expect(editor.run(tabCommand(1))).toBe(false);
    const back = editorOf([paragraph("antes"), table([["a", "b"]])], "body.1.rows.0.0");
    back.run(tabCommand(-1));
    expect(back.state.selection.$from.parent.textContent).toBe("antes");
  });

  it("break the line with Enter and offer no title or list in a cell", () => {
    const editor = editorOf([table([["a", "b"]])], "body.0.rows.0.0");
    editor.run(enterCommand);
    expect(editor.texts()).toEqual([[["<line_break>a", "b"]]]);
    expect(toolbarState(editor.state)).toMatchObject({ inTable: true, style: null, list: null, align: null });
  });

  it("say which limit stops a new row or column", () => {
    const wide = editorOf([table([["1", "2", "3", "4", "5", "6"]])], "body.0.rows.0.0");
    const at = (editor: ReturnType<typeof editorOf>) => {
      const found = tableAt(editor.state);
      if (!found) throw new Error("no table");
      return addProblems(editor.state.doc, found, LIMITS);
    };
    expect(at(wide)).toEqual({ row: null, column: "A tabela pode ter no máximo 6 colunas." });
    const tall = editorOf([table(Array.from({ length: 60 }, () => ["x"]))], "body.0.rows.0.0");
    expect(at(tall)).toEqual({ row: "A tabela pode ter no máximo 60 linhas.", column: null });
    const full = editorOf([table(Array.from({ length: 40 }, () => ["1", "2", "3", "4", "5"]))], "body.0.rows.0.0");
    expect(at(full)).toEqual({ row: "A tabela pode ter no máximo 200 células.", column: "A tabela pode ter no máximo 200 células." });
    const five = Array.from({ length: 39 }, () => ["1", "2", "3", "4", "5"]);
    const many = editorOf([table(five), table([...five, five[0]])], "body.0.rows.0.0");
    expect(at(many).row).toBeNull();
    expect(at(editorOf([table(five), table([...five, five[0]]), table([["1", "2", "3", "4", "5"]])], "body.0.rows.0.0")).row).toBe("O documento pode ter no máximo 400 células de tabela.");
  });
});

describe("quadro resumo", () => {
  it("has a header and the chips of the contract, with the partner's role", () => {
    const [purchase] = docToBody(bodyToDoc([])).concat(docToBody(documentSchema.nodes.doc.create(null, [summaryTable("purchase_contract", "lines")])));
    expect(purchase).toMatchObject({ type: "table", look: "lines", header_row: true, columns: [{ width: 1 }, { width: 2 }] });
    const rows = purchase.type === "table" ? purchase.rows : [];
    expect(rows).toHaveLength(10);
    expect(rows[1]).toEqual([cell("Vendedor"), { content: [{ type: "variable", key: "partner.name" }] }]);
    const [sale] = textsOf(docToBody(documentSchema.nodes.doc.create(null, [summaryTable("sale_contract", "lines")])));
    expect(sale[1][0]).toBe("Comprador");
    expect(SUMMARY_SOURCES).toContain("sale_contract");
  });
});

function pasteHtml(html: string, paste: TablePaste | null = PASTE, inCell = false) {
  const cleaned = cleanPastedHtml(html, paste, inCell);
  const holder = new DOMParser().parseFromString(cleaned.html, "text/html").body;
  const doc = PmDomParser.fromSchema(documentSchema).parse(holder);
  doc.check();
  return { ...cleaned, body: docToBody(doc), doc };
}

const WORD = `<html xmlns:o="urn:schemas-microsoft-com:office:office"><head><style>p.MsoNormal{font-family:Calibri}</style></head><body lang=PT-BR>
<!--StartFragment--><p class=MsoNormal>Antes</p>
<table class=MsoTableGrid border=1 cellspacing=0 style='border-collapse:collapse;mso-yfti-tbllook:1184'>
 <tr style='mso-yfti-irow:0'>
  <td width=189 colspan=2 style='width:141pt;background:#D9E2F3'><p class=MsoNormal><b><span style='font-family:Arial;color:red'>Produto
  e safra</span></b><o:p></o:p></p></td>
  <td rowspan=2 onclick="x()"><p class=MsoNormal>R$ 120,00</p><p class=MsoNormal><a href="https://exemplo.com">por saca</a></p></td>
 </tr>
 <tr><td><p class=MsoNormal>Soja</p></td><td><img src="file:///C:/x.png"><p class=MsoListParagraph style='mso-list:l0 level1'><span style='mso-list:Ignore'>1.</span>2026/27</p></td></tr>
</table><p class=MsoNormal>Depois</p><!--EndFragment--></body></html>`;

describe("pasted tables", () => {
  it("from Word keep only the text, one line per paragraph, with merged cells separated", () => {
    const { body, dropped, over, html } = pasteHtml(WORD);
    expect(textsOf(body)).toEqual([[["Produto e safra", "", "R$ 120,00<line_break>por saca"], ["Soja", "2026/27", ""]]]);
    expect(body.map((block) => block.type)).toEqual(["paragraph", "table", "paragraph"]);
    expect(body[1]).toMatchObject({ look: "bands", header_row: false, columns: [{ width: 1 }, { width: 1 }, { width: 1 }] });
    expect(JSON.stringify(body)).not.toMatch(/marks|exemplo|Calibri/);
    expect(html).not.toMatch(/style=|onclick|href|<img|class=.*<td/);
    expect({ dropped, over }).toEqual({ dropped: true, over: false });
  });

  it("from the web take the header from th and drop scripts, forms, embeds and markup in cells", () => {
    const { body, html, dropped } = pasteHtml(
      '<table onmouseover="x()"><thead><tr><th scope="col">Item</th><th>Valor</th></tr></thead><tbody><tr><td><script>x()</script><b>Frete</b><svg onload="x()"></svg></td><td><iframe src="https://evil.example"></iframe><input value="v">R$&nbsp;10 &lt;b&gt;</td></tr></tbody></table>',
    );
    expect(textsOf(body)).toEqual([[["Item", "Valor"], ["Frete", "R$ 10 <b>"]]]);
    expect(body[0]).toMatchObject({ header_row: true });
    expect(html).not.toMatch(/script|iframe|svg|input|onmouseover|onload|scope/);
    expect(JSON.stringify(body)).not.toContain("marks");
    expect(dropped).toBe(true);
  });

  it("take the text out of a table that only lays the page out, and keep the table inside it", () => {
    const { body } = pasteHtml("<table><tr><td><p>Olá</p><table><tr><td>a</td><td>b</td></tr></table></td></tr></table>");
    expect(body.map((block) => block.type)).toEqual(["paragraph", "table"]);
    expect(textsOf(body)).toEqual([[["a", "b"]]]);
  });

  it("leave no empty paragraph for the boxes around them", () => {
    const { body } = pasteHtml("<div><div>antes<table><tr><td>a</td><td>b</td></tr></table></div></div>");
    expect(body.map((block) => block.type)).toEqual(["paragraph", "table"]);
  });

  it("write a table inside a cell as lines of its text", () => {
    const { body } = pasteHtml("<table><tr><td>x</td><td><table><tr><td>a</td><td>b</td></tr></table></td></tr></table>");
    expect(textsOf(body)).toEqual([[["x", "a<line_break>b"]]]);
  });

  it("are cut at the limits and say so only when text was left out", () => {
    const row = (columns: number) => `<tr>${Array.from({ length: columns }, (_, index) => `<td>${index}</td>`).join("")}</tr>`;
    const size = (html: string, paste = PASTE) => {
      const { body, over } = pasteHtml(html, paste);
      const [found] = textsOf(body);
      return { columns: found?.[0].length ?? 0, rows: found?.length ?? 0, over };
    };
    expect(size(`<table>${row(7)}</table>`)).toEqual({ columns: 6, rows: 1, over: true });
    expect(size(`<table>${row(1).repeat(61)}</table>`)).toEqual({ columns: 1, rows: 60, over: true });
    expect(size(`<table>${row(6).repeat(40)}</table>`)).toEqual({ columns: 6, rows: 33, over: true });
    expect(size(`<table>${row(2).repeat(9)}</table>`, { ...PASTE, room: 10 })).toEqual({ columns: 2, rows: 5, over: true });
    expect(size(`<table>${row(2)}</table>`, { ...PASTE, room: 1 })).toEqual({ columns: 0, rows: 0, over: true });
    expect(size(`<table>${row(2)}${"<tr><td></td><td></td></tr>".repeat(80)}</table>`).over).toBe(false);
  });

  it("with huge spans stay inside the limits", () => {
    const { body } = pasteHtml('<table><tr><td colspan="100000000" rowspan="100000000">a</td></tr><tr><td>b</td></tr><tr><td rowspan="0">c</td></tr></table>');
    expect(textsOf(body)[0][0]).toHaveLength(6);
    expect(textsOf(body)[0]).toHaveLength(3);
  });

  it("copied from this editor keep the look, the columns, the marks and the chips", () => {
    const own = table([["a", "b"]], {
      look: "grid",
      header_row: true,
      columns: [
        { width: 4, align: "right" },
        { width: 2, align: "center" },
      ],
      rows: [[{ content: [{ type: "text", text: "a", marks: ["bold", "underline"] }] }, { content: [{ type: "variable", key: "partner.name", marks: ["italic"] }] }]],
    });
    const holder = document.createElement("div");
    holder.append(DOMSerializer.fromSchema(documentSchema).serializeFragment(bodyToDoc([own]).content));
    expect(pasteHtml(holder.innerHTML)).toMatchObject({ body: [own], dropped: false, over: false });
  });

  it("keep the marks of cells copied from this editor and pasted back", () => {
    const rows = [
      [{ content: [{ type: "text" as const, text: "a", marks: ["bold" as const, "underline" as const] }] }, { content: [{ type: "text" as const, text: "b", marks: ["italic" as const] }] }],
      [cell("c"), cell("d")],
    ];
    const editor = editorOf([table([["", ""], ["", ""]], { rows })], "body.0.rows.0.0");
    editor.run((state, dispatch) => {
      dispatch?.(state.tr.setSelection(CellSelection.create(state.doc, 2, 7)));
      return true;
    });
    const view = new EditorView(null, { state: editor.state });
    const copied = view.serializeForClipboard(editor.state.selection.content()).dom.innerHTML;
    view.destroy();
    expect(copied).toContain("data-pm-slice");
    const { doc } = pasteHtml(copied);
    const target = editorOf([table([["1", "2"], ["3", "4"]])], "body.0.rows.0.0");
    target.run(pasteInTable(target.state, new Slice(doc.content, 0, 0)).command);
    expect(target.body()).toMatchObject([{ rows: [rows[0], [cell("3"), cell("4")]] }]);
  });

  it("write a caption as a paragraph before the table", () => {
    const html = "<table><caption> Preços <b>da safra</b></caption><tr><td>a</td><td>b</td></tr></table>";
    expect(pasteHtml(html).body).toMatchObject([paragraph("Preços da safra"), { type: "table" }]);
    expect(pasteHtml(html, null).body).toEqual([paragraph("Preços da safra"), paragraph("a"), paragraph("b")]);
  });

  it("fill the cells of a table without its caption, and say that something was left out", () => {
    const editor = editorOf([table([["a", "b"]])], "body.0.rows.0.0");
    const { doc, dropped } = pasteHtml("<table><caption>Preços</caption><tr><td>1</td><td>2</td></tr></table>", PASTE, true);
    editor.run(pasteInTable(editor.state, new Slice(doc.content, 0, 0)).command);
    expect(editor.texts()).toEqual([[["1", "2"]]]);
    expect(dropped).toBe(true);
  });

  it("keep the header row of a table copied from another editor", () => {
    const { body } = pasteHtml('<table data-pm-slice="1 1 []"><tr><th>a</th><th>b</th></tr><tr><td><b>1</b></td><td>2</td></tr></table>');
    expect(body).toMatchObject([{ look: "bands", header_row: true, rows: [{}, [{ content: [{ marks: ["bold"] }] }, {}]] }]);
  });

  it("fill the cells also with an empty paragraph beside them", () => {
    const editor = editorOf([table([["a", "b"]])], "body.0.rows.0.0");
    const { doc } = pasteHtml("<table><tr><td>1</td><td>2</td></tr></table><p>&nbsp;</p>");
    editor.run(pasteInTable(editor.state, new Slice(doc.content, 0, 0)).command);
    expect(editor.texts()).toEqual([[["1", "2"]]]);
  });

  it("leave the cells that a paste replaces out of the count", () => {
    const doc = bodyToDoc([paragraph("um"), table([["a", "b"]]), table([["c"]])]);
    expect(cellCount(doc)).toBe(3);
    expect(cellCount(doc, { from: 4, to: 4 + doc.child(1).nodeSize })).toBe(1);
    expect(cellCount(doc, { from: 6, to: 6 })).toBe(3);
  });

  it("become paragraphs in a draft that has no tables", () => {
    expect(pasteHtml("<table><tr><td>a</td><td>b</td></tr></table>", null)).toMatchObject({ body: [paragraph("a"), paragraph("b")], dropped: true, over: false });
  });

  it("fill the cells from the cursor on, without making the table bigger", () => {
    const editor = editorOf([table([["a", "b"], ["c", "d"]])], "body.0.rows.0.1");
    const { doc } = pasteHtml("<table><tr><td>1</td><td>2</td></tr><tr><td>3</td><td>4</td></tr><tr><td>5</td><td>6</td></tr></table>");
    const pasted = pasteInTable(editor.state, new Slice(doc.content, 0, 0));
    expect(pasted.over).toBe(true);
    editor.run(pasted.command);
    expect(editor.texts()).toEqual([[["a", "1"], ["c", "3"]]]);
  });

  it("put pasted paragraphs in the cell as lines, also over selected cells", () => {
    const editor = editorOf([table([["a", "b"]])], "body.0.rows.0.0");
    const slice = new Slice(bodyToDoc([paragraph("um"), { type: "page_break" }, paragraph("dois")]).content, 0, 0);
    editor.run((state, dispatch) => {
      const start = 2;
      dispatch?.(state.tr.setSelection(CellSelection.create(state.doc, start, start + 5)));
      return true;
    });
    const pasted = pasteInTable(editor.state, slice);
    editor.run(pasted.command);
    expect(editor.texts()).toEqual([[["um<line_break>dois", "b"]]]);
  });

  it.each<[string, BodyBlock, boolean]>([
    ["a page break", { type: "page_break" }, false],
    ["a picture", { type: "image", image_id: "0193a000-0000-7000-8000-000000000601", width_mm: 80, align: "center" }, true],
  ])("keep the cells as they are when only %s is pasted", (_, block, dropped) => {
    const slice = new Slice(bodyToDoc([block]).content, 0, 0);
    const selections: ((state: EditorState) => EditorState["selection"])[] = [
      ({ doc }) => TextSelection.create(doc, 4, 6),
      ({ doc }) => CellSelection.create(doc, 2, 2 + (doc.nodeAt(2)?.nodeSize ?? 0)),
    ];
    for (const select of selections) {
      const editor = editorOf([table([["um", "dois"]])], "body.0.rows.0.0");
      editor.run((state, dispatch) => {
        dispatch?.(state.tr.setSelection(select(state)));
        return true;
      });
      const before = editor.state;
      const pasted = pasteInTable(before, slice);
      expect(before.selection.empty).toBe(false);
      expect(editor.run(pasted.command)).toBe(true);
      expect(pasted.dropped).toBe(dropped);
      expect(editor.state).toBe(before);
    }
  });
});
