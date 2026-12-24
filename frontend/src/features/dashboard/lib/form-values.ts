import { z } from "zod";

import type { Card, CardFormat, CardWidth, Catalog } from "../api/types";
import { MAX_TITLE } from "./limits";
import { firstRows, formulaToRows, rowsToFormula, type Row } from "./rows";
import { EDITOR } from "./texts";
import { titleLength } from "./title";
import type { RowErrors } from "./validation";

export type CardForm = {
  title: string;
  width: "1" | "2" | "3";
  format: CardFormat;
  rows: Row[];
};

export const ROWS_ERROR = "rows";

const WIDTHS: Record<CardForm["width"], CardWidth> = { "1": 1, "2": 2, "3": 3 };

export function newCardForm(): CardForm {
  return { title: "", width: "1", format: "auto", rows: firstRows() };
}

export function cardToForm(card: Card): CardForm {
  return {
    title: card.title,
    width: String(card.width) as CardForm["width"],
    format: card.format,
    rows: formulaToRows(card.formula),
  };
}

export function formToCard(id: string, form: CardForm, catalog: Catalog): Card {
  return {
    id,
    kind: "number",
    title: form.title.trim(),
    width: WIDTHS[form.width],
    format: form.format,
    formula: rowsToFormula(form.rows, catalog),
  };
}

export const titleSchema = z
  .string()
  .trim()
  .min(1, EDITOR.titleRequired)
  .refine((title) => titleLength(title) <= MAX_TITLE, EDITOR.titleTooLong);

export function cardFormSchema(errorsOf: (rows: Row[]) => RowErrors) {
  return z.object({
    title: titleSchema,
    width: z.enum(["1", "2", "3"]),
    format: z.enum(["auto", "number", "integer", "percent"]),
    rows: z.custom<Row[]>(Array.isArray).superRefine((rows, context) => {
      if (errorsOf(rows).size > 0) {
        context.addIssue({ code: "custom", message: EDITOR.invalid, params: { kind: ROWS_ERROR } });
      }
    }),
  });
}
