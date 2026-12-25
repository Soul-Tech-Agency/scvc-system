import { z } from "zod";

import type { Card, CardFormat, CardWidth, Formula } from "../api/types";
import { toDocument, toPieces } from "./formula-text/document";
import { printFormula } from "./formula-text/print";
import type { FormulaPiece } from "./formula-text/tokens";
import { MAX_TITLE } from "./limits";
import { EDITOR } from "./texts";
import { titleLength } from "./title";

export type TypedFormula = { text: FormulaPiece[]; tree: Formula | null };

export type CardForm = {
  title: string;
  width: "1" | "2" | "3";
  format: CardFormat;
  formula: TypedFormula;
};

const WIDTHS: Record<CardForm["width"], CardWidth> = { "1": 1, "2": 2, "3": 3 };

export function newCardForm(): CardForm {
  return { title: "", width: "1", format: "auto", formula: { text: ["="], tree: null } };
}

export function cardToForm(card: Card): CardForm {
  return {
    title: card.title,
    width: String(card.width) as CardForm["width"],
    format: card.format,
    formula: { text: toPieces(toDocument(printFormula(card.formula))), tree: card.formula },
  };
}

export function formToCard(id: string, form: Omit<CardForm, "formula">, formula: Formula): Card {
  return {
    id,
    kind: "number",
    title: form.title.trim(),
    width: WIDTHS[form.width],
    format: form.format,
    formula,
  };
}

export const cardFormSchema = z.object({
  title: z
    .string()
    .trim()
    .min(1, EDITOR.titleRequired)
    .refine((title) => titleLength(title) <= MAX_TITLE, EDITOR.titleTooLong),
  width: z.enum(["1", "2", "3"]),
  format: z.enum(["auto", "number", "integer", "percent"]),
  formula: z.custom<TypedFormula>().refine(({ tree }) => tree !== null, EDITOR.invalid),
});
