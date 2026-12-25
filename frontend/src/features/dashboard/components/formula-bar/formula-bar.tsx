"use client";

import { Plus, SlidersHorizontal } from "lucide-react";
import { useEffect, useEffectEvent, useId, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Catalog, FigureLeaf, Formula, MetricLeaf } from "../../api/types";
import { leafOfNode, toDocument, toPieces } from "../../lib/formula-text/document";
import { figureInfo, leafKey, namedFigures } from "../../lib/formula-text/figure-words";
import { callAt, functionName, spokenArgument } from "../../lib/formula-text/functions";
import { parseFormula, type ParsedFormula } from "../../lib/formula-text/parse";
import { printFormula } from "../../lib/formula-text/print";
import { STEP_TEXTS, suggestionsFor, type Step, type Suggestion } from "../../lib/formula-text/suggestions";
import { FORMULA_BAR } from "../../lib/formula-text/texts";
import { FIGURE_CHARACTER, tokenize, type FormulaPiece, type Place } from "../../lib/formula-text/tokens";
import { typingAt } from "../../lib/formula-text/typing";
import type { Board } from "../../lib/references";
import { BUILDER } from "../../lib/texts";
import { LIVE_RESULT_DELAY_MS } from "../../lib/use-live-result";
import type { Readable } from "../../lib/validation";
import { FigureFilters } from "./figure-filters";
import { FormulaField, type FieldState, type FormulaFieldHandle } from "./formula-field";
import { FunctionHint } from "./function-hint";
import { optionId, SuggestionList } from "./suggestion-list";

const METRIC_STEP: Step = { kind: "metric" };
const NOT_A_NUMBER = ["start", "open", "close"];

function isMetricPiece(piece: FormulaPiece): piece is MetricLeaf {
  return typeof piece !== "string" && "metric" in piece;
}

type Menu = { step: Step; from: number | null };

export type FormulaBarProps = {
  ref?: Ref<{ focus: () => void }>;
  formula: Formula | null;
  text?: readonly FormulaPiece[];
  refusal?: string | null;
  disabled?: boolean;
  catalog: Catalog;
  readable: Readable;
  board?: Board;
  submitted?: boolean;
  onChange: (formula: Formula | null, text: FormulaPiece[]) => void;
};

export function FormulaBar({
  ref,
  formula,
  text,
  refusal = null,
  disabled = false,
  catalog,
  readable,
  board,
  submitted = false,
  onChange,
}: FormulaBarProps) {
  const id = useId();
  const labelId = `${id}-label`;
  const listId = `${id}-list`;
  const errorId = `${id}-error`;
  const filtersId = `${id}-filters`;
  const field = useRef<FormulaFieldHandle>(null);
  const fieldBox = useRef<HTMLDivElement>(null);
  const listButton = useRef<HTMLButtonElement>(null);
  const isTouch = useMediaQuery("(pointer: coarse)");

  const [original] = useState(() => ({ formula, doc: toDocument(formula ? printFormula(formula) : ["="]) }));
  const [opening] = useState(() => (text ? toDocument(text) : original.doc));
  const [state, setState] = useState<FieldState>(() => {
    const cursor = opening.content.size;
    const selection = { start: cursor, end: cursor };
    return { doc: opening, cursor, selection, figureAt: leafOfNode(opening.lastChild) ? cursor - 1 : null };
  });
  const [used, setUsed] = useState<readonly MetricLeaf[]>(() =>
    [original.doc, opening].flatMap((doc) => toPieces(doc).filter(isMetricPiece)),
  );
  const [settled, setSettled] = useState(() => (opening.eq(toDocument(["="])) ? null : opening));
  const [menu, setMenu] = useState<Menu | null>(null);
  const [active, setActive] = useState(0);
  const [showsFilters, setShowsFilters] = useState(false);
  const [status, setStatus] = useState("");
  const [wasSubmitted, setWasSubmitted] = useState(submitted);
  if (submitted !== wasSubmitted) {
    setWasSubmitted(submitted);
    if (submitted) setMenu(null);
  }

  const cards = board?.cards;
  const infoOf = useMemo(() => (leaf: FigureLeaf) => figureInfo(leaf, catalog, readable, cards), [catalog, readable, cards]);
  const figures = useMemo(() => namedFigures(used, catalog, readable, cards), [used, catalog, readable, cards]);

  const readDocument = (doc: FieldState["doc"]): ParsedFormula =>
    original.formula && doc.eq(original.doc)
      ? { ok: true, formula: original.formula }
      : parseFormula(toPieces(doc), { figures, catalog, board });
  const pieces = toPieces(state.doc);
  const read = readDocument(state.doc);

  const reportOpening = useEffectEvent(() => {
    if (text) onChange(read.ok ? read.formula : null, pieces);
  });
  useEffect(() => reportOpening(), []);

  const settle = useDebouncedCallback(setSettled, LIVE_RESULT_DELAY_MS);
  useImperativeHandle(ref, () => ({ focus: () => field.current?.focus() }), []);

  const typing = (): Place & { query: string } => {
    const { start, end } = state.selection;
    if (!menu || menu.from === null) return end > start ? { start, end, query: "" } : typingAt(pieces, end);
    const text = pieces.map((piece) => (typeof piece === "string" ? piece : FIGURE_CHARACTER)).join("");
    return { start: menu.from, end, query: text.slice(menu.from, end) };
  };
  const place = typing();
  const numbers = tokenize(pieces).filter(({ kind }) => !NOT_A_NUMBER.includes(kind));
  const isAlone = numbers.length === 1;
  const willBeAlone = numbers.every(({ start, end }) => start >= place.start && end <= place.end);
  const options = menu ? suggestionsFor(menu.step, place.query, catalog, willBeAlone, board) : [];
  const texts = STEP_TEXTS[menu?.step.kind ?? "metric"];
  const hasOptions = options.length > 0;
  const emptyText = menu?.step.kind === "product" && !readable.products ? BUILDER.productNoPermission : texts.empty;

  const call = callAt(pieces, state.selection.end);
  const spokenCall = call ? spokenArgument(call) : "";

  const isSettled = submitted || settled === state.doc;
  const isErrorShown = !read.ok && isSettled && (submitted || !(menu && hasOptions));
  const error = isErrorShown ? read.error : null;
  const message = error?.message ?? refusal;
  const leafAt = state.figureAt === null ? null : leafOfNode(state.doc.nodeAt(state.figureAt));
  const figure = leafAt && "metric" in leafAt ? leafAt : null;

  const isListOpen = menu !== null;
  useEffect(() => {
    if (!isListOpen) return;
    const closeFromOutside = ({ target }: PointerEvent) => {
      if (!(target instanceof Node)) return;
      if (!fieldBox.current?.contains(target) && !listButton.current?.contains(target)) setMenu(null);
    };
    document.addEventListener("pointerdown", closeFromOutside);
    return () => document.removeEventListener("pointerdown", closeFromOutside);
  }, [isListOpen]);

  const changeState = (next: FieldState) => {
    setState(next);
    if (next.doc === state.doc) {
      const isSamePlace = next.selection.start === state.selection.start && next.selection.end === state.selection.end;
      if (!isSamePlace) setMenu(null);
      return;
    }
    const nextPieces = toPieces(next.doc);
    const added = nextPieces
      .filter(isMetricPiece)
      .filter((piece) => !used.some((leaf) => leafKey(leaf) === leafKey(piece)));
    if (added.length > 0) setUsed([...used, ...added]);
    const nextRead = readDocument(next.doc);
    onChange(nextRead.ok ? nextRead.formula : null, nextPieces);
    settle.run(next.doc);
    setActive(0);
    setStatus("");
    if (menu?.from != null && next.cursor !== null && next.cursor >= menu.from) return;
    const isTyping = next.cursor !== null && typingAt(nextPieces, next.cursor).query !== "";
    setMenu(isTyping ? { step: METRIC_STEP, from: null } : null);
  };

  const pick = ({ next }: Suggestion) => {
    setActive(0);
    if ("fn" in next) {
      const isOpened = tokenize(pieces).find(({ start }) => start >= place.end)?.kind === "open";
      field.current?.replace(place, `${functionName(next.fn)}${isOpened ? "" : "("}`);
      setMenu(null);
    } else if ("metric" in next || "card" in next) {
      field.current?.replace(place, next);
      setMenu(null);
      setStatus(infoOf(next).text);
    } else {
      field.current?.replace(place, null);
      setMenu({ step: next, from: place.start });
    }
    if (!isTouch) field.current?.focus();
  };

  const onKey = (key: string): boolean => {
    if (!menu) return false;
    if (key === "Escape") {
      setMenu(null);
      return true;
    }
    if (!hasOptions) return false;
    if (key === "ArrowDown") setActive((active + 1) % options.length);
    else if (key === "ArrowUp") setActive((active - 1 + options.length) % options.length);
    else if (key === "Enter") pick(options[active]);
    else return false;
    return true;
  };

  const toggleList = () => {
    if (menu) {
      setMenu(null);
      return;
    }
    if (!isTouch) field.current?.focus();
    setActive(0);
    setMenu({ step: METRIC_STEP, from: null });
  };

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <p id={labelId} className="text-sm font-medium">
        {FORMULA_BAR.label}
      </p>
      <div
        ref={fieldBox}
        className="relative min-w-0"
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) setMenu(null);
        }}
      >
        <div
          data-invalid={message ? true : undefined}
          className="min-h-11 w-full min-w-0 rounded-md border border-input px-2.5 py-2 text-base shadow-xs focus-within:border-ring focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background data-invalid:border-destructive md:min-h-10 md:text-sm dark:bg-input/30"
        >
          <FormulaField
            ref={field}
            document={opening}
            disabled={disabled}
            infoOf={infoOf}
            figures={figures}
            error={error}
            attributes={{
              role: "textbox",
              "aria-labelledby": labelId,
              "aria-autocomplete": "list",
              "aria-haspopup": "listbox",
              "aria-controls": menu ? listId : undefined,
              "aria-activedescendant": menu && hasOptions ? optionId(listId, active) : undefined,
              "aria-invalid": message ? "true" : undefined,
              "aria-describedby": message ? errorId : undefined,
            }}
            onState={changeState}
            onKey={onKey}
          />
        </div>
        {call ? <FunctionHint call={call} /> : null}
        {message ? (
          <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1">
            <FieldErrorMessage id={errorId} message={message} />
            {error ? (
              <Button
                type="button"
                variant="link"
                className="h-auto p-0 max-md:min-h-11"
                onClick={() => field.current?.goTo(error.end)}
              >
                {FORMULA_BAR.goToError}
              </Button>
            ) : null}
          </div>
        ) : null}
        {menu ? (
          <SuggestionList
            id={listId}
            label={texts.label}
            emptyText={emptyText}
            options={options}
            active={active}
            onPick={pick}
          />
        ) : null}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          ref={listButton}
          type="button"
          variant="outline"
          className="max-md:h-11"
          aria-haspopup="listbox"
          aria-expanded={isListOpen}
          onMouseDown={(event) => event.preventDefault()}
          onClick={toggleList}
        >
          <Plus aria-hidden="true" />
          {BUILDER.measure}
        </Button>
        {figure ? (
          <Button
            type="button"
            variant="outline"
            className="max-md:h-auto max-md:min-h-11 max-md:max-w-full max-md:shrink max-md:whitespace-normal"
            aria-expanded={showsFilters}
            aria-controls={showsFilters ? filtersId : undefined}
            onClick={() => setShowsFilters(!showsFilters)}
          >
            <SlidersHorizontal aria-hidden="true" />
            {FORMULA_BAR.filters}
          </Button>
        ) : null}
      </div>
      {figure && showsFilters && state.figureAt !== null ? (
        <div
          id={filtersId}
          role="group"
          aria-label={`${FORMULA_BAR.filters}: ${infoOf(figure).text}`}
          className="flex flex-col gap-3 rounded-md border p-3"
        >
          <FigureFilters
            key={state.figureAt}
            leaf={figure}
            alone={isAlone}
            isSettled={isSettled}
            catalog={catalog}
            readable={readable}
            onChange={(leaf) => state.figureAt !== null && field.current?.changeFigure(state.figureAt, leaf)}
          />
        </div>
      ) : null}
      <p role="status" className="sr-only">
        {menu ? `${texts.label}. ${hasOptions ? texts.count(options.length) : emptyText}` : status || spokenCall}
      </p>
    </div>
  );
}
