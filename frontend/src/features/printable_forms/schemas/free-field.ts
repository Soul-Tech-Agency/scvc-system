import { z } from "zod";

import type { DocumentLimits, FreeField, FreeFieldType } from "../api/types";
import { normalizeSearch } from "../lib/catalog";

export const FREE_FIELD_TEXTS = {
  labelRequired: "Escreva o rótulo do campo livre.",
  labelTooLong: (max: number) => `O rótulo pode ter no máximo ${max} caracteres.`,
  labelInUse: "Já existe um campo livre com este rótulo.",
  maxChars: (min: number, max: number) => `Use de ${min} a ${max} caracteres.`,
};

export const FREE_FIELD_TYPES: readonly FreeFieldType[] = ["short_text", "long_text", "number", "money", "date"];

export function freeFieldSchema(limits: DocumentLimits, others: readonly FreeField[]) {
  const { min, max } = limits.short_text_max_chars;
  return z
    .object({
      label: z
        .string()
        .trim()
        .min(1, FREE_FIELD_TEXTS.labelRequired)
        .refine((value) => Array.from(value).length <= limits.free_field_label, FREE_FIELD_TEXTS.labelTooLong(limits.free_field_label))
        .refine(
          (value) => !others.some((field) => normalizeSearch(field.label) === normalizeSearch(value)),
          FREE_FIELD_TEXTS.labelInUse,
        ),
      type: z.enum(["short_text", "long_text", "number", "money", "date"]),
      maxChars: z.string(),
      decimals: z.string(),
      required: z.boolean(),
    })
    .superRefine((values, context) => {
      if (values.type !== "short_text") return;
      const text = values.maxChars.trim();
      const count = /^\d+$/.test(text) ? Number(text) : Number.NaN;
      if (!(count >= min && count <= max)) {
        context.addIssue({ code: "custom", path: ["maxChars"], message: FREE_FIELD_TEXTS.maxChars(min, max) });
      }
    });
}

export type FreeFieldInput = z.input<ReturnType<typeof freeFieldSchema>>;
export type FreeFieldValues = z.output<ReturnType<typeof freeFieldSchema>>;

export function toFreeField(id: string, values: FreeFieldValues, limits: DocumentLimits): FreeField {
  const base = { id, label: values.label, type: values.type, required: values.required };
  if (values.type === "short_text") return { ...base, max_chars: Number(values.maxChars) };
  if (values.type === "long_text") return { ...base, max_chars: limits.long_text_max_chars.default };
  if (values.type === "number") return { ...base, decimals: Number(values.decimals) };
  return base;
}

export function freeFieldDefaults(field: FreeField | null, limits: DocumentLimits): FreeFieldInput {
  return {
    label: field?.label ?? "",
    type: field?.type ?? "short_text",
    maxChars: String(field?.type === "short_text" ? (field.max_chars ?? limits.short_text_max_chars.default) : limits.short_text_max_chars.default),
    decimals: String(field?.type === "number" ? (field.decimals ?? limits.number.default_decimals) : limits.number.default_decimals),
    required: field?.required ?? false,
  };
}

const BASE32 = "abcdefghijklmnopqrstuvwxyz234567";

export function newFreeFieldId(taken: readonly string[]): string {
  for (;;) {
    const bytes = new Uint8Array(8);
    crypto.getRandomValues(bytes);
    const id = `f_${Array.from(bytes, (byte) => BASE32[byte % 32]).join("")}`;
    if (!taken.includes(id)) return id;
  }
}
