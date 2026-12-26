import { history, undo } from "prosemirror-history";
import { Slice } from "prosemirror-model";
import { AllSelection, EditorState, NodeSelection, TextSelection, type Command, type Transaction } from "prosemirror-state";
import { describe, expect, it } from "vitest";

import type { BodyBlock } from "../../api/types";
import { insertPageBreak } from "./commands";
import { bodyPositions, bodyToDoc, countDoc, docToBody, pathToRange } from "./convert";
import { dropsSelectedBlock, dropsUnknownBlock, eraseBeside, imageAt, insertImage, moveSelectedBlock, removeSelectedBlock, setImage, startAfterBlock } from "./fixed-blocks";

const text = (value: string) => [{ type: "text" as const, text: value }];
const paragraph = (value: string): BodyBlock => ({ type: "paragraph", align: "justify", content: text(value) });
const block = (value: unknown) => value as BodyBlock;

const IMAGE: BodyBlock = { type: "image", image_id: "0b8f7c52-6f43-4f0e-9a39-0f6b3f5d1c11", width_mm: 60, align: "center" };
const CHART = block({ type: "chart", source: "x" });
const INVENTED = block({ zeta: [1, { b: null, a: "ç" }], type: "chart", content: "x", items: {} });

function editorOf(body: BodyBlock[]) {
  let state = EditorState.create({ doc: bodyToDoc(body), plugins: [history()] });
  return {
    get state() {
      return state;
    },
    select(from: number) {
      state = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, from)));
    },
    run(command: Command) {
      let tr: Transaction | null = null;
      const before = state;
      const done = command(state, (next) => {
        tr = next;
        state = state.apply(next);
      });
      return { done, drops: tr !== null && dropsUnknownBlock(before.doc, tr) };
    },
    body: () => docToBody(state.doc),
  };
}

describe("blocks the editor doesn't know", () => {
  it.each([
    ["an image with a property of its own", block({ ...IMAGE, rotation: 90 })],
    ["an invented block", INVENTED],
    ["a paragraph with a property of its own", block({ type: "paragraph", align: "left", content: text("a"), indent: 2 })],
    ["a list with an inline of its own", block({ type: "list", style: "numbered", align: "left", items: [{ content: [{ type: "link", href: "x" }] }] })],
    ["a text with a mark of its own", block({ type: "heading", level: 1, align: "left", content: [{ type: "text", text: "a", marks: ["bold", "strike"] }] })],
    ["a table with a wide cell", block({ type: "table", look: "grid", header_row: true, columns: [{ width: 1, align: "left" }], rows: [[{ content: [], span: 2 }]] })],
    ["a table column with a property of its own", block({ type: "table", look: "grid", header_row: true, columns: [{ width: 1, align: "left", color: "red" }], rows: [[{ content: [] }]] })],
  ])("go back exactly as they came: %s", (_name, unknown) => {
    const body = [paragraph("antes"), unknown, paragraph("depois")];
    const doc = bodyToDoc(body);
    doc.check();
    expect(doc.child(1).type.name).toBe("unknown_block");
    expect(JSON.stringify(docToBody(doc))).toBe(JSON.stringify(body));
    expect(countDoc(doc)).toEqual({ chars: 11, chips: 0, blocks: 3 });
    expect(bodyPositions(doc)).toHaveLength(3);
    expect(pathToRange(doc, "body.1.image_id") ?? pathToRange(doc, "body.1")).toMatchObject({ kind: "block" });
  });

  it("move over the block beside them and leave only by their own command", () => {
    const editor = editorOf([paragraph("um"), IMAGE, paragraph("dois")]);
    editor.select(4);
    expect(editor.run(moveSelectedBlock(-1))).toEqual({ done: true, drops: false });
    expect(editor.body()).toEqual([IMAGE, paragraph("um"), paragraph("dois")]);
    expect(editor.run(moveSelectedBlock(-1)).done).toBe(false);
    editor.run(moveSelectedBlock(1));
    editor.run(moveSelectedBlock(1));
    expect(editor.body()).toEqual([paragraph("um"), paragraph("dois"), IMAGE]);
    expect(editor.run(removeSelectedBlock)).toEqual({ done: true, drops: false });
    expect(editor.body()).toEqual([paragraph("um"), paragraph("dois")]);
    expect(editor.run(undo)).toEqual({ done: true, drops: false });
    expect(editor.body()).toEqual([paragraph("um"), paragraph("dois"), IMAGE]);
  });

  it("move over a whole list", () => {
    const list: BodyBlock = { type: "list", style: "numbered", align: "justify", items: [{ content: text("a") }, { content: text("b") }] };
    const bullets: BodyBlock = { ...list, style: "bulleted" };
    const editor = editorOf([IMAGE, list, bullets]);
    editor.select(0);
    editor.run(moveSelectedBlock(1));
    expect(editor.body()).toEqual([list, IMAGE, bullets]);
    editor.run(moveSelectedBlock(1));
    expect(editor.body()).toEqual([list, bullets, IMAGE]);
    editor.run(moveSelectedBlock(-1));
    editor.run(moveSelectedBlock(-1));
    expect(editor.body()).toEqual([IMAGE, list, bullets]);
  });

  it("take a page break right after them", () => {
    const editor = editorOf([paragraph("um"), IMAGE, paragraph("dois")]);
    editor.select(4);
    expect(editor.run(insertPageBreak)).toEqual({ done: true, drops: false });
    expect(editor.body()).toEqual([paragraph("um"), IMAGE, { type: "page_break" }, paragraph("dois")]);
  });

  it("are missed when any other change takes them", () => {
    const { state } = editorOf([paragraph("um"), CHART, INVENTED, paragraph("dois")]);
    const all = state.apply(state.tr.setSelection(new AllSelection(state.doc)));
    expect(dropsUnknownBlock(state.doc, all.tr.deleteSelection())).toBe(true);
    const picked = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, 4)));
    expect(dropsUnknownBlock(state.doc, picked.tr.insertText("x"))).toBe(true);
    const typed = state.apply(state.tr.setSelection(TextSelection.create(state.doc, 1)));
    expect(dropsUnknownBlock(state.doc, typed.tr.insertText("x"))).toBe(false);
  });

  it("leave an empty text behind when they were alone", () => {
    const editor = editorOf([IMAGE]);
    editor.select(0);
    editor.run(removeSelectedBlock);
    expect(editor.body()).toEqual([]);
  });
});

describe("images", () => {
  it("go to the text and back as they came", () => {
    const body = [paragraph("um"), IMAGE, paragraph("dois")];
    const doc = bodyToDoc(body);
    doc.check();
    expect(doc.child(1).type.name).toBe("image");
    expect(docToBody(doc)).toEqual(body);
    expect(pathToRange(doc, "body.1.image_id")).toEqual({ from: 4, to: 5, kind: "block" });
  });

  it("enter after the selection, selected, with the usual width in the center", () => {
    const editor = editorOf([paragraph("um"), paragraph("dois")]);
    editor.run(insertImage("a"));
    expect(imageAt(editor.state)).toEqual({ image_id: "a", width_mm: 80, align: "center", pos: 4, index: 1 });
    editor.run(insertImage("b"));
    expect(imageAt(editor.state)).toMatchObject({ image_id: "b", index: 2 });
    expect(editor.body()).toHaveLength(4);
    const empty = editorOf([]);
    empty.run(insertImage("a"));
    expect(empty.state.doc.children.map((node) => node.type.name)).toEqual(["image", "paragraph"]);
  });

  it("change in place and stay selected", () => {
    const editor = editorOf([IMAGE, paragraph("um")]);
    editor.select(0);
    editor.run(setImage({ width_mm: 160, align: "right" }));
    editor.run(setImage({ image_id: "c" }));
    expect(imageAt(editor.state)).toEqual({ image_id: "c", width_mm: 160, align: "right", pos: 0, index: 0 });
    expect(editor.run(insertPageBreak).done).toBe(true);
    expect(editor.body().map(({ type }) => type)).toEqual(["image", "page_break", "paragraph"]);
  });

  it.each([["an image", IMAGE], ["an unknown block", CHART], ["a page break", block({ type: "page_break" })]])("stay when the text goes on after them: %s", (_name, fixed) => {
    const editor = editorOf([fixed, paragraph("um")]);
    editor.select(0);
    expect(editor.run(startAfterBlock).done).toBe(true);
    editor.run((state, dispatch) => {
      dispatch?.(state.tr.insertText("a"));
      return true;
    });
    expect(editor.body().map(({ type }) => type)).toEqual([fixed.type, "paragraph", "paragraph"]);
    expect(editor.state.doc.child(1).textContent).toBe("a");
    expect(editor.run(startAfterBlock).done).toBe(false);
  });

  it.each([["an image", IMAGE], ["an unknown block", CHART], ["a page break", block({ type: "page_break" })]])("leave, when selected, only by a command that says so: %s", (_name, fixed) => {
    const editor = editorOf([paragraph("um"), fixed, paragraph("dois")]);
    editor.select(4);
    const { state } = editor;
    expect(dropsSelectedBlock(state, state.tr.deleteSelection())).toBe(true);
    expect(dropsSelectedBlock(state, state.tr.replaceSelection(Slice.empty))).toBe(true);
    expect(dropsSelectedBlock(state, state.tr.insertText("a"))).toBe(true);
    expect(dropsSelectedBlock(state, state.tr.insertText("a", 1))).toBe(false);
    expect(dropsSelectedBlock(state, state.tr.deleteSelection().setMeta("uiEvent", "cut"))).toBe(fixed.type !== "page_break");
    for (const command of [moveSelectedBlock(1), moveSelectedBlock(-1), setImage({ width_mm: 40 }), removeSelectedBlock]) {
      command(state, (tr) => expect(dropsSelectedBlock(state, tr)).toBe(false));
    }
    expect(eraseBeside(-1)(state)).toBe(fixed !== CHART);
    editor.run(removeSelectedBlock);
    expect(editor.body()).toHaveLength(2);
    undo(editor.state, (tr) => expect(dropsSelectedBlock(editor.state, tr)).toBe(false));
  });

  it("use the empty paragraph that is already after them", () => {
    const editor = editorOf([]);
    editor.run(insertImage("a"));
    editor.run(startAfterBlock);
    expect(editor.state.doc.childCount).toBe(2);
    expect(editor.state.selection.$from.index(0)).toBe(1);
  });

  it("are selected from the edge of the text beside them", () => {
    const editor = editorOf([paragraph("um"), IMAGE, paragraph("dois")]);
    const cursor = (pos: number) =>
      editor.run((state, dispatch) => {
        dispatch?.(state.tr.setSelection(TextSelection.create(state.doc, pos)));
        return true;
      });
    cursor(7);
    expect(editor.run(eraseBeside(-1)).done).toBe(false);
    cursor(6);
    expect(editor.run(eraseBeside(1)).done).toBe(false);
    expect(editor.run(eraseBeside(-1)).done).toBe(true);
    expect(imageAt(editor.state)?.pos).toBe(4);
    cursor(3);
    expect(editor.run(eraseBeside(1)).done).toBe(true);
    expect(imageAt(editor.state)?.pos).toBe(4);
    expect(editor.body()).toHaveLength(3);
  });

  it("may be deleted with the text", () => {
    const { state } = editorOf([paragraph("um"), IMAGE]);
    const all = state.apply(state.tr.setSelection(new AllSelection(state.doc)));
    expect(dropsUnknownBlock(state.doc, all.tr.deleteSelection())).toBe(false);
  });
});
