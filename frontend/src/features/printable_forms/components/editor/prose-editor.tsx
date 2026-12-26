"use client";

import { baseKeymap } from "prosemirror-commands";
import { history, redo, redoDepth, undo, undoDepth } from "prosemirror-history";
import { keymap } from "prosemirror-keymap";
import type { Node as PmNode, Slice } from "prosemirror-model";
import { EditorState, NodeSelection, Plugin, PluginKey, TextSelection, type Command } from "prosemirror-state";
import { Decoration, DecorationSet, EditorView, type NodeView } from "prosemirror-view";
import { useEffect, useImperativeHandle, useRef, type Ref } from "react";

import { cn } from "@/lib/utils";

import type { ChipCatalog, ChipInfo } from "../../lib/catalog";
import { enterCommand, lineBreakCommand, markCommand } from "../../lib/editor/commands";
import type { Design } from "../../lib/design";
import { closingStart, pageStartText, sectionBoxes, type PageLook } from "../../lib/editor/page-look";
import { cleanPastedHtml, cleanSlice, cleanText } from "../../lib/editor/paste";
import { documentSchema, lineSchema } from "../../lib/editor/schema";

export type Highlight = { from: number; to: number } | null;

export type EditorSnapshot = { state: EditorState; canUndo: boolean; canRedo: boolean };

export type ProseEditorHandle = {
  focus: () => void;
  run: (command: Command) => boolean;
  insertChip: (type: "variable" | "free_field", value: string, triggerPos?: number | null) => void;
  select: (from: number, to: number) => void;
  setDesign: (design: Design | null, group?: string) => void;
  setDoc: (doc: PmNode) => void;
  getDoc: () => PmNode | null;
  undo: () => void;
  redo: () => void;
};

export type ProseEditorProps = {
  variant: "document" | "line";
  initialDoc: PmNode;
  chips: ChipCatalog;
  onChange: (doc: PmNode) => void;
  onSnapshot?: (snapshot: EditorSnapshot) => void;
  onTrigger?: (pos: number) => void;
  onPasteNotice?: () => void;
  onToolbar?: () => void;
  onAnnounce?: (text: string) => void;
  highlight?: Highlight;
  page?: PageLook | null;
  onLeave?: (edge: "start" | "end") => void;
  readOnly?: boolean;
  id?: string;
  ariaLabel: string;
  ariaDescribedBy?: string;
  ariaInvalid?: boolean;
  className?: string;
  ref?: Ref<ProseEditorHandle>;
};

const SVG_NS = "http://www.w3.org/2000/svg";
const WARNING_PATHS = ["m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3", "M12 9v4", "M12 17h.01"];

function warningIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "mr-0.5 inline size-3 align-[-1px] text-destructive");
  for (const d of WARNING_PATHS) {
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}

const CHIP_CLASS =
  "mx-px inline rounded-sm border bg-accent px-1.5 text-sm text-accent-foreground [&.ProseMirror-selectednode]:ring-2 [&.ProseMirror-selectednode]:ring-ring";
const CHIP_ERROR_CLASS = "border-dashed border-destructive";

class ChipView implements NodeView {
  dom: HTMLSpanElement;

  constructor(
    private node: PmNode,
    private readonly lookup: () => ChipCatalog,
    private readonly registry: Set<ChipView>,
  ) {
    this.dom = document.createElement("span");
    this.dom.contentEditable = "false";
    this.dom.setAttribute("role", "img");
    this.render();
    registry.add(this);
  }

  info(): ChipInfo {
    const type = this.node.type.name === "variable" ? "variable" : "free_field";
    return this.lookup().chip(type, (this.node.attrs.key ?? this.node.attrs.id) as string);
  }

  render(): void {
    const info = this.info();
    this.dom.className = cn(CHIP_CLASS, info.error && CHIP_ERROR_CLASS);
    this.dom.setAttribute("aria-label", info.aria);
    this.dom.setAttribute("data-chip", this.node.type.name);
    this.dom.setAttribute("data-chip-error", info.error ? "true" : "false");
    this.dom.replaceChildren();
    if (info.error) this.dom.append(warningIcon());
    this.dom.append(document.createTextNode(info.text));
  }

  update(node: PmNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }

  stopEvent(): boolean {
    return false;
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    this.registry.delete(this);
  }
}

const decorationKey = new PluginKey<Highlight>("printable-forms-decorations");

function decorationsPlugin(): Plugin<Highlight> {
  return new Plugin<Highlight>({
    key: decorationKey,
    state: {
      init: () => null,
      apply: (tr, value) => {
        const meta = tr.getMeta(decorationKey) as Highlight | undefined;
        if (meta !== undefined) return meta;
        if (!value || !tr.docChanged) return value;
        const from = tr.mapping.map(value.from);
        const to = tr.mapping.map(value.to);
        return to > from ? { from, to } : null;
      },
    },
    props: {
      decorations(state) {
        const decorations: Decoration[] = [];
        let number = 0;
        let previousStyle: string | null = null;
        state.doc.forEach((node, pos) => {
          if (node.type.name === "list_item") {
            const style = node.attrs.style as string;
            number = previousStyle === style ? number + 1 : 1;
            previousStyle = style;
            decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-marker": style === "numbered" ? `${number}.` : "•" }));
          } else previousStyle = null;
        });
        const highlight = decorationKey.getState(state);
        if (highlight) {
          decorations.push(
            Decoration.inline(highlight.from, highlight.to, {
              class: "bg-destructive/10 underline decoration-destructive decoration-wavy",
              "data-unprintable": "true",
            }),
          );
        }
        return DecorationSet.create(state.doc, decorations);
      },
    },
  });
}

const pageKey = new PluginKey<PageLook | null>("printable-forms-page");

function pageEndRule(page: number): HTMLElement {
  const rule = document.createElement("div");
  rule.contentEditable = "false";
  rule.setAttribute("aria-hidden", "true");
  rule.setAttribute("data-page-end-rule", String(page));
  rule.textContent = pageStartText(page);
  return rule;
}

function pagePlugin(): Plugin<PageLook | null> {
  return new Plugin<PageLook | null>({
    key: pageKey,
    state: {
      init: () => null,
      apply: (tr, value) => {
        const meta = tr.getMeta(pageKey) as PageLook | null | undefined;
        if (meta !== undefined) return meta;
        if (!value || !tr.docChanged) return value;
        const marks = value.marks.flatMap((mark) => {
          const mapped = tr.mapping.mapResult(mark.pos);
          return mapped.deletedAfter ? [] : [{ ...mark, pos: mapped.pos }];
        });
        return { ...value, marks };
      },
    },
    props: {
      decorations(state) {
        const look = pageKey.getState(state);
        if (!look) return null;
        const decorations: Decoration[] = [];
        for (const [pos, part] of sectionBoxes(state.doc, look.signed)) {
          const node = state.doc.nodeAt(pos);
          if (node) decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-box": part }));
        }
        const closing = closingStart(state.doc, look.signed);
        const first = closing < state.doc.childCount ? state.doc.child(closing) : null;
        if (first && first.content.size > 0) {
          const pos = state.doc.children.slice(0, closing).reduce((sum, node) => sum + node.nodeSize, 0);
          decorations.push(Decoration.node(pos, pos + first.nodeSize, { "data-closing": "true" }));
        }
        for (const { pos, page, crossing } of look.marks) {
          if (state.doc.resolve(pos).depth !== 0) continue;
          const node = state.doc.nodeAt(pos);
          if (!crossing) decorations.push(Decoration.widget(pos, () => pageEndRule(page), { side: -1, key: `page-end-${page}`, ignoreSelection: true }));
          else if (node) decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-page-end": pageStartText(page) }));
        }
        return DecorationSet.create(state.doc, decorations);
      },
    },
  });
}

function leaveCommand(edge: "start" | "end", onLeave: () => ((edge: "start" | "end") => void) | undefined): Command {
  return (state, _dispatch, view) => {
    const leave = onLeave();
    if (!leave || !view) return false;
    const { $from, empty } = state.selection;
    const outer = edge === "start" ? $from.index(0) === 0 : $from.index(0) === state.doc.childCount - 1;
    if (!outer || (!empty && !(state.selection instanceof NodeSelection)) || !view.endOfTextblock(edge === "start" ? "up" : "down")) return false;
    leave(edge);
    return true;
  };
}

function isCoarsePointer(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(pointer: coarse)").matches;
}

function plainOfSlice(slice: Slice, chips: ChipCatalog): string {
  const lines: string[] = [];
  let current = "";
  slice.content.forEach(function walk(node: PmNode) {
    if (node.isText) current += node.text ?? "";
    else if (node.type.name === "variable" || node.type.name === "free_field") {
      const type = node.type.name === "variable" ? "variable" : "free_field";
      current += `[${chips.chip(type, (node.attrs.key ?? node.attrs.id) as string).text}]`;
    } else if (node.type.name === "hard_break") current += "\n";
    else if (node.isBlock) {
      if (current !== "" || lines.length > 0) {
        lines.push(current);
        current = "";
      }
      node.forEach(walk);
      if (node.type.name === "page_break") return;
      lines.push(current);
      current = "";
    }
  });
  if (current !== "") lines.push(current);
  return lines.join("\n");
}

function snapshotOf(state: EditorState): EditorSnapshot {
  return { state, canUndo: undoDepth(state) > 0, canRedo: redoDepth(state) > 0 };
}

export function ProseEditor({
  variant,
  initialDoc,
  chips,
  onChange,
  onSnapshot,
  onTrigger,
  onPasteNotice,
  onToolbar,
  onAnnounce,
  highlight = null,
  page = null,
  onLeave,
  readOnly = false,
  id,
  ariaLabel,
  ariaDescribedBy,
  ariaInvalid,
  className,
  ref,
}: ProseEditorProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const registry = useRef(new Set<ChipView>());
  const props = useRef({ onLeave, chips, onChange, onSnapshot, onTrigger, onPasteNotice, onToolbar, onAnnounce, readOnly, ariaLabel, ariaDescribedBy, ariaInvalid, id });
  const dropped = useRef(false);
  const initial = useRef(initialDoc);

  useEffect(() => {
    props.current = { onLeave, chips, onChange, onSnapshot, onTrigger, onPasteNotice, onToolbar, onAnnounce, readOnly, ariaLabel, ariaDescribedBy, ariaInvalid, id };
    viewRef.current?.setProps({});
  });

  useEffect(() => {
    for (const view of registry.current) view.render();
  }, [chips]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const schema = variant === "document" ? documentSchema : lineSchema;
    const keys: Record<string, Command> =
      variant === "document"
        ? {
            Enter: enterCommand,
            "Shift-Enter": lineBreakCommand,
            "Mod-b": markCommand("bold"),
            "Mod-i": markCommand("italic"),
            "Mod-u": markCommand("underline"),
            "Mod-z": undo,
            "Mod-y": redo,
            "Shift-Mod-z": redo,
            ArrowUp: leaveCommand("start", () => props.current.onLeave),
            ArrowDown: leaveCommand("end", () => props.current.onLeave),
          }
        : { Enter: () => true, "Shift-Enter": () => true, "Mod-z": undo, "Mod-y": redo, "Shift-Mod-z": redo };
    keys["Alt-F10"] = () => {
      props.current.onToolbar?.();
      return true;
    };
    const chipView = (node: PmNode) => new ChipView(node, () => props.current.chips, registry.current);
    const view: EditorView = new EditorView(host, {
      state: EditorState.create({
        doc: initial.current.type.schema === schema ? initial.current : schema.topNodeType.createAndFill() ?? undefined,
        plugins: [history(), keymap(keys), keymap(baseKeymap), decorationsPlugin(), ...(variant === "document" ? [pagePlugin()] : [])],
      }),
      nodeViews: { variable: chipView, free_field: chipView },
      editable: () => !props.current.readOnly,
      attributes: () => {
        const current = props.current;
        const attributes: Record<string, string> = {
          role: "textbox",
          "aria-label": current.ariaLabel,
          class: cn(
            "min-h-full whitespace-pre-wrap break-words outline-none",
            variant === "line" && "min-h-9 [&>p]:m-0",
          ),
        };
        if (variant === "document") attributes["aria-multiline"] = "true";
        if (current.ariaDescribedBy) attributes["aria-describedby"] = current.ariaDescribedBy;
        if (current.ariaInvalid) attributes["aria-invalid"] = "true";
        if (current.id) attributes.id = current.id;
        if (current.readOnly) attributes["aria-readonly"] = "true";
        return attributes;
      },
      handleTextInput: (_view, from, _to, text) => {
        if (text === "[" && !isCoarsePointer() && props.current.onTrigger) {
          const trigger = props.current.onTrigger;
          window.setTimeout(() => trigger(from), 0);
        }
        return false;
      },
      handleDOMEvents: {
        paste: () => {
          dropped.current = false;
          return false;
        },
      },
      transformPastedHTML: (html) => {
        const cleaned = cleanPastedHtml(html);
        dropped.current = cleaned.dropped;
        return cleaned.html;
      },
      transformPastedText: (text) => (variant === "line" ? cleanText(text).replace(/\s*\n\s*/g, " ") : cleanText(text)),
      transformPasted: (slice) => cleanSlice(slice, (type, value) => props.current.chips.knows(type, value)),
      handlePaste: (pasteView, event) => {
        if (variant === "line") {
          const text = event.clipboardData?.getData("text/plain") ?? "";
          if (text === "") return false;
          const clean = cleanText(text).replace(/\s*\n\s*/g, " ");
          pasteView.dispatch(pasteView.state.tr.insertText(clean));
          return true;
        }
        if (dropped.current) {
          const notice = props.current.onPasteNotice;
          window.setTimeout(() => notice?.(), 0);
        }
        return false;
      },
      handleDrop: (dropView, event) => {
        const data = event.dataTransfer;
        event.preventDefault();
        if (!data || data.files.length > 0) return true;
        const html = data.getData("text/html");
        const text = data.getData("text/plain");
        if (variant === "document" && html) dropView.pasteHTML(html);
        else if (text) dropView.pasteText(text);
        return true;
      },
      clipboardTextSerializer: (slice) => plainOfSlice(slice, props.current.chips),
      dispatchTransaction: (tr) => {
        const before = view.state;
        const next = before.apply(tr);
        view.updateState(next);
        if (tr.docChanged) {
          if (before.selection instanceof NodeSelection && ["variable", "free_field"].includes(before.selection.node.type.name)) {
            const removed = tr.mapping.mapResult(before.selection.from, 1).deletedAfter;
            if (removed) {
              const node = before.selection.node;
              const type = node.type.name === "variable" ? "variable" : "free_field";
              const info = props.current.chips.chip(type, (node.attrs.key ?? node.attrs.id) as string);
              props.current.onAnnounce?.(`Variável removida: ${info.text.replace(" › ", ", ")}`);
            }
          }
          props.current.onChange(next.doc);
        }
        props.current.onSnapshot?.(snapshotOf(next));
      },
    });
    viewRef.current = view;
    props.current.onSnapshot?.(snapshotOf(view.state));
    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, [variant]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = decorationKey.getState(view.state);
    if (current?.from === highlight?.from && current?.to === highlight?.to) return;
    view.dispatch(view.state.tr.setMeta(decorationKey, highlight).setMeta("addToHistory", false));
  }, [highlight]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || variant !== "document" || pageKey.getState(view.state) === page) return;
    view.dispatch(view.state.tr.setMeta(pageKey, page).setMeta("addToHistory", false));
  }, [page, variant]);

  useImperativeHandle(ref, () => ({
    focus: () => viewRef.current?.focus(),
    run: (command) => {
      const view = viewRef.current;
      if (!view) return false;
      const done = command(view.state, view.dispatch, view);
      view.focus();
      return done;
    },
    insertChip: (type, value, triggerPos = null) => {
      const view = viewRef.current;
      if (!view) return;
      const schema = view.state.schema;
      const node = schema.nodes[type].create(type === "variable" ? { key: value } : { id: value });
      let tr = view.state.tr;
      if (triggerPos !== null && tr.doc.textBetween(triggerPos, Math.min(triggerPos + 1, tr.doc.content.size)) === "[") {
        tr = tr.delete(triggerPos, triggerPos + 1).setSelection(TextSelection.create(tr.doc, triggerPos));
      }
      const marks = variant === "document" ? (view.state.storedMarks ?? view.state.selection.$from.marks()) : [];
      tr = tr.replaceSelectionWith(node.mark(marks), false);
      view.dispatch(tr.scrollIntoView());
      view.focus();
      const info = props.current.chips.chip(type, value);
      props.current.onAnnounce?.(`Variável inserida: ${info.text.replace(" › ", ", ")}.`);
    },
    select: (from, to) => {
      const view = viewRef.current;
      if (!view) return;
      const node = view.state.doc.nodeAt(from);
      const selection =
        node && node.isAtom && to - from === node.nodeSize
          ? NodeSelection.create(view.state.doc, from)
          : TextSelection.create(view.state.doc, from, to);
      view.dispatch(view.state.tr.setSelection(selection).scrollIntoView());
      view.focus();
    },
    setDesign: (design, group) => {
      const view = viewRef.current;
      if (!view) return;
      const tr = view.state.tr.setDocAttribute("design", design);
      view.dispatch(group ? tr.setMeta("composition", group) : tr);
    },
    setDoc: (doc) => {
      const view = viewRef.current;
      if (!view) return;
      const state = EditorState.create({ doc, plugins: view.state.plugins, selection: TextSelection.atStart(doc) });
      view.updateState(state);
      props.current.onSnapshot?.(snapshotOf(state));
    },
    getDoc: () => viewRef.current?.state.doc ?? null,
    undo: () => {
      const view = viewRef.current;
      if (view) undo(view.state, view.dispatch);
    },
    redo: () => {
      const view = viewRef.current;
      if (view) redo(view.state, view.dispatch);
    },
  }));

  return <div ref={hostRef} className={className} />;
}
