import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { MONEY_CAP_CENTS } from "@/lib/money";
import { parseDecimalText } from "@/lib/number-text";
import { isCalendarDate } from "@/lib/validators";

import type { DocumentLimits, FreeField, FreeValues } from "../api/types";

export const ISSUE_TEXTS = {
  required: (label: string) => `Preencha ${label}.`,
  tooLong: (max: number) => `O texto passa do limite de ${new Intl.NumberFormat("pt-BR").format(max)} caracteres.`,
  lineFeeds: (max: number) => `O texto pode ter no máximo ${max} quebras de linha.`,
  decimals: (max: number) => `Use no máximo ${max} casas decimais.`,
  comma: "Use vírgula para os decimais.",
  numberRange: "Informe um valor entre 0 e 100.000.000.000.",
  moneyRange: "Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00.",
  date: "Data inválida. Use dd/mm/aaaa.",
};

export type IssueFieldValue = string | NumberFieldValue;
export type IssueValues = Record<string, IssueFieldValue>;

const GROUPED = /^\d{1,3}(?:\.\d{3})+(?:,\d*)?$/;

export type NumberCheck = { value: string | null; error: string | null };

function exceeds(canonical: string, max: string): boolean {
  const [whole, fraction = ""] = canonical.split(".");
  const [maxWhole] = max.split(".");
  if (whole.length !== maxWhole.length) return whole.length > maxWhole.length;
  if (whole !== maxWhole) return whole > maxWhole;
  return /[1-9]/.test(fraction);
}

export function checkNumber(text: string, decimals: number, max: string): NumberCheck {
  const trimmed = text.replace(/\s/g, "");
  if (trimmed === "") return { value: null, error: null };
  if (trimmed.includes(".") && !GROUPED.test(trimmed)) return { value: null, error: ISSUE_TEXTS.comma };
  if (/^[-−]/.test(trimmed)) return { value: null, error: ISSUE_TEXTS.numberRange };
  const parsed = parseDecimalText(trimmed, decimals);
  if (parsed.status === "too-many-decimals") return { value: null, error: ISSUE_TEXTS.decimals(decimals) };
  if (parsed.status !== "ok") return { value: null, error: ISSUE_TEXTS.comma };
  if (exceeds(parsed.value, max)) return { value: null, error: ISSUE_TEXTS.numberRange };
  return { value: parsed.value, error: null };
}

function textError(field: FreeField, raw: string, limits: DocumentLimits): string | null {
  const value = raw.replace(/\r\n?/g, "\n");
  const max = field.max_chars ?? (field.type === "long_text" ? limits.long_text_max_chars.default : limits.short_text_max_chars.default);
  if (Array.from(value).length > max) return ISSUE_TEXTS.tooLong(max);
  const feeds = limits.long_text_line_feeds;
  if (field.type === "long_text" && feeds !== undefined && (value.match(/\n/g)?.length ?? 0) > feeds) return ISSUE_TEXTS.lineFeeds(feeds);
  return null;
}

export function fieldError(field: FreeField, value: IssueFieldValue | undefined, limits: DocumentLimits): string | null {
  const required = ISSUE_TEXTS.required(field.label);
  if (field.type === "money") {
    if (isInvalidNumber(value)) return ISSUE_TEXTS.moneyRange;
    if (typeof value === "number") return value < 0 || value > Math.min(MONEY_CAP_CENTS, limits.money_max_cents) ? ISSUE_TEXTS.moneyRange : null;
    return field.required ? required : null;
  }
  const text = typeof value === "string" ? value : "";
  if (text.trim() === "") return field.required ? required : null;
  if (field.type === "number") return checkNumber(text, field.decimals ?? limits.number.default_decimals, limits.number.max).error;
  if (field.type === "date") return isCalendarDate(text) ? null : ISSUE_TEXTS.date;
  return textError(field, text, limits);
}

export function issueSchema(fields: readonly FreeField[], limits: DocumentLimits) {
  return z.record(z.string(), z.unknown()).superRefine((values, context) => {
    for (const field of fields) {
      const message = fieldError(field, values[field.id] as IssueFieldValue | undefined, limits);
      if (message) context.addIssue({ code: "custom", path: [field.id], message });
    }
  });
}

export function issueDefaults(fields: readonly FreeField[]): IssueValues {
  return Object.fromEntries(fields.map((field) => [field.id, field.type === "money" ? null : ""]));
}

export function toFreeValues(fields: readonly FreeField[], values: IssueValues, limits: DocumentLimits): FreeValues {
  const result: FreeValues = {};
  for (const field of fields) {
    const value = values[field.id];
    if (field.type === "money") {
      result[field.id] = typeof value === "number" ? value : null;
      continue;
    }
    const text = typeof value === "string" ? value : "";
    if (text.trim() === "") {
      result[field.id] = null;
    } else if (field.type === "number") {
      result[field.id] = checkNumber(text, field.decimals ?? limits.number.default_decimals, limits.number.max).value;
    } else if (field.type === "date") {
      result[field.id] = isCalendarDate(text) ? text : null;
    } else if (field.type === "long_text") {
      result[field.id] = text.replace(/\r\n?/g, "\n");
    } else {
      result[field.id] = text.replace(/\s*[\r\n]+\s*/g, " ");
    }
  }
  return result;
}
