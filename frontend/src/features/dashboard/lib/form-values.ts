import { z } from "zod";

import type { ChartCard, ChartId, ReadyChart } from "../api/chart-types";
import type { Card, CardFormat, CardWidth, Formula } from "../api/types";
import { choiceToReady, NEW_CHOICE, readyToChoice, type ChartChoice } from "./chart-choice";
import { toDocument, toPieces } from "./formula-text/document";
import { printFormula } from "./formula-text/print";
import type { FormulaPiece } from "./formula-text/tokens";
import { MAX_TITLE } from "./limits";
import { CHART_FIELDS, EDITOR } from "./texts";
import { titleLength } from "./title";

export type TypedFormula = { text: FormulaPiece[]; tree: Formula | null };

export type CardForm = {
  title: string;
  width: "1" | "2" | "3";
  format: CardFormat;
  formula: TypedFormula;
  kind: "number" | "chart";
  choice: ChartChoice;
  model: string | null;
};

export type NumberLook = Pick<CardForm, "title" | "width" | "format">;

export const DEFAULT_WIDTH: Record<CardForm["kind"], CardForm["width"]> = { number: "1", chart: "2" };
const WIDTHS: Record<CardForm["width"], CardWidth> = { "1": 1, "2": 2, "3": 3 };

export function newCardForm(kind: CardForm["kind"] = "number", chart: ChartId | null = null): CardForm {
  return {
    title: "",
    width: DEFAULT_WIDTH[kind],
    format: "auto",
    formula: { text: ["="], tree: null },
    kind,
    choice: { ...NEW_CHOICE, chart },
    model: null,
  };
}

export function cardToForm(card: Card | ChartCard): CardForm {
  const common = {
    title: card.title,
    width: String(card.width) as CardForm["width"],
    model: card.model ?? null,
  };
  if (card.kind === "chart") return { ...newCardForm("chart"), ...common, choice: readyToChoice(card) };
  return {
    ...newCardForm(),
    ...common,
    format: card.format,
    formula: { text: toPieces(toDocument(printFormula(card.formula))), tree: card.formula },
  };
}

export function formToCard(id: string, form: NumberLook, formula: Formula): Card {
  return {
    id,
    kind: "number",
    title: form.title.trim(),
    width: WIDTHS[form.width],
    format: form.format,
    formula,
  };
}

export function formToChart(id: string, { title, width }: NumberLook, ready: ReadyChart): ChartCard {
  return { id, kind: "chart", title: title.trim(), width: WIDTHS[width], ready };
}

const cardFields = z.object({
  title: z
    .string()
    .trim()
    .min(1, EDITOR.titleRequired)
    .refine((title) => titleLength(title) <= MAX_TITLE, EDITOR.titleTooLong),
  width: z.enum(["1", "2", "3"]),
  format: z.enum(["auto", "number", "integer", "percent"]),
  formula: z.custom<TypedFormula>(),
  kind: z.enum(["number", "chart"]),
  choice: z.custom<ChartChoice>(),
  model: z.string().nullable(),
});

export const cardFormSchema = (goneOf: (choice: ChartChoice) => Partial<Record<keyof ChartChoice, string>>) =>
  cardFields.superRefine(({ kind, formula, choice }, context) => {
    const refuse = (path: string[], message: string) => context.addIssue({ code: "custom", path, message });
    if (kind === "number") {
      if (formula.tree === null) refuse(["formula"], EDITOR.invalid);
    } else if (!choice.chart) refuse(["choice", "chart"], CHART_FIELDS.none);
    else if (!choiceToReady(choice)) refuse(["choice", "categoryId"], CHART_FIELDS.chooseCategory);
    else for (const [name, message] of Object.entries(goneOf(choice))) refuse(["choice", name], message);
  });
