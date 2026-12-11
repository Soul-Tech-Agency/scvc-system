import { z } from "zod";

import {
  DATE_MESSAGES,
  MONEY_MESSAGES,
  type DecimalFieldValue,
  type NumberFieldValue,
  isDecimalFieldValue,
  isInvalidNumber,
} from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import { gramsOfValue } from "../lib/split-lines";
import { SPLIT_TEXTS } from "../lib/texts";

export const CORRECTION_NOTE_MAX = 500;

export const SPLIT_FORM_MESSAGES = {
  reason: "Informe o motivo da correção.",
  reasonLength: `Use até ${CORRECTION_NOTE_MAX} caracteres.`,
  boardPrice: "Escolha a lousa.",
  premium: "Informe o adicional. Use R$ 0,00 se não houver.",
  futureDate: "A data não pode ser no futuro.",
};

const decimal = z.custom<DecimalFieldValue>(isDecimalFieldValue);
const money = z.custom<NumberFieldValue>(
  (value) => value === null || typeof value === "number" || isInvalidNumber(value),
);

type Issue = { path: (string | number)[]; message: string };

function quantityIssue(value: DecimalFieldValue): string | null {
  if (isInvalidNumber(value)) return value.invalid;
  return gramsOfValue(value) > 0 ? null : SPLIT_TEXTS.quantityRequired;
}

function moneyIssue(value: NumberFieldValue, allowZero: boolean): string | null {
  if (value === null) return null;
  if (isInvalidNumber(value)) return value.invalid;
  if (value < 0 || (!allowZero && value === 0)) return MONEY_MESSAGES.positive;
  return null;
}

export const saleSplitLineSchema = z.object({
  contract_id: z.string().nullable(),
  quantity: decimal,
  locked: z.boolean(),
});

const saleSplitShape = z.object({
  lines: z.array(saleSplitLineSchema),
  remainder_price: money,
  correction_note: z.string(),
  reason_required: z.boolean(),
});

export type SaleSplitInput = z.infer<typeof saleSplitShape>;

export function saleSplitSchema({ reasonRequired }: { reasonRequired: () => boolean }) {
  return saleSplitShape.superRefine((values, context) => {
    const issues: Issue[] = [];
    values.lines.forEach((line, index) => {
      if (line.locked) return;
      if (!line.contract_id) issues.push({ path: ["lines", index, "contract_id"], message: SPLIT_TEXTS.contractRequired });
      const quantity = quantityIssue(line.quantity);
      if (quantity) issues.push({ path: ["lines", index, "quantity"], message: quantity });
    });
    const price = moneyIssue(values.remainder_price, false);
    if (price) issues.push({ path: ["remainder_price"], message: price });
    const note = values.correction_note.trim();
    if (reasonRequired() && note === "") issues.push({ path: ["correction_note"], message: SPLIT_FORM_MESSAGES.reason });
    if (note.length > CORRECTION_NOTE_MAX) {
      issues.push({ path: ["correction_note"], message: SPLIT_FORM_MESSAGES.reasonLength });
    }
    for (const issue of issues) context.addIssue({ code: "custom", ...issue });
  });
}

export const purchaseSplitLineSchema = z.object({
  source: z.string().nullable(),
  quantity: decimal,
  board_price_id: z.string().nullable(),
  board_price_price: z.number().nullable(),
  premium: money,
});

const purchaseSplitShape = z.object({
  purchased_on: z.string(),
  lines: z.array(purchaseSplitLineSchema),
});

export type PurchaseSplitInput = z.infer<typeof purchaseSplitShape>;

export function purchaseSplitSchema({ today, spotValue }: { today: () => string; spotValue: string }) {
  return purchaseSplitShape.superRefine((values, context) => {
    const issues: Issue[] = [];
    if (values.purchased_on.trim() === "") issues.push({ path: ["purchased_on"], message: DATE_MESSAGES.required });
    else if (!isCalendarDate(values.purchased_on)) issues.push({ path: ["purchased_on"], message: DATE_MESSAGES.invalid });
    else if (values.purchased_on > today()) issues.push({ path: ["purchased_on"], message: SPLIT_FORM_MESSAGES.futureDate });
    values.lines.forEach((line, index) => {
      if (!line.source) issues.push({ path: ["lines", index, "source"], message: SPLIT_TEXTS.lineRequired });
      const quantity = quantityIssue(line.quantity);
      if (quantity) issues.push({ path: ["lines", index, "quantity"], message: quantity });
      if (line.source !== spotValue) return;
      if (!line.board_price_id) issues.push({ path: ["lines", index, "board_price_id"], message: SPLIT_FORM_MESSAGES.boardPrice });
      if (line.premium === null) issues.push({ path: ["lines", index, "premium"], message: SPLIT_FORM_MESSAGES.premium });
      const premium = moneyIssue(line.premium, true);
      if (premium) issues.push({ path: ["lines", index, "premium"], message: premium });
    });
    for (const issue of issues) context.addIssue({ code: "custom", ...issue });
  });
}
