import { z } from "zod";

import { parsePercentText } from "@/lib/percent";

import type { QualityItemBody } from "../api/quality-standards";
import {
  LIMIT_KINDS,
  LIMIT_UNITS,
  MAX_QUALITY_ITEMS,
  QUALITY_TEXT_MAX,
  decimalFromHundredths,
  isLimitKind,
  isLimitUnit,
  limitInputText,
  sameItemName,
  type LimitKind,
  type LimitUnit,
  type QualityItem,
} from "../lib/quality";

export const QUALITY_MESSAGES = {
  name: "Informe o nome do item.",
  tooLong: "Use no máximo 200 caracteres.",
  repeated: "Este item já está no padrão.",
  limit: "Informe o limite.",
  decimals: "Use até 2 casas decimais.",
  percent: "O percentual não pode passar de 100.",
  allowed: "Escolha se é permitido ou não.",
  text: "Informe o texto.",
  tooMany: "No máximo 50 itens.",
  atLeastOne: "Adicione pelo menos um item.",
};

export const ALLOWED_CHOICES = ["yes", "no"] as const;
export type AllowedChoice = (typeof ALLOWED_CHOICES)[number] | "";

export type QualityRowInput = {
  key: string;
  name: string;
  kind: LimitKind;
  value: string;
  unit: LimitUnit;
  allowed: AllowedChoice;
  text: string;
};

let sequence = 0;

export function newRowKey(): string {
  sequence += 1;
  return `item-${Date.now().toString(36)}-${sequence}`;
}

export function blankRow(overrides: Partial<QualityRowInput> = {}): QualityRowInput {
  return { key: newRowKey(), name: "", kind: "maximum", value: "", unit: "percent", allowed: "", text: "", ...overrides };
}

export function rowsOf(items: readonly QualityItem[]): QualityRowInput[] {
  return items.map((item) => ({
    key: newRowKey(),
    name: item.name,
    kind: isLimitKind(item.limit.kind) ? item.limit.kind : "maximum",
    value: item.limit.kind === "maximum" ? limitInputText(item.limit.value) : "",
    unit: isLimitUnit(item.limit.unit) ? item.limit.unit : "percent",
    allowed: item.limit.allowed === null ? "" : item.limit.allowed ? "yes" : "no",
    text: item.limit.text ?? "",
  }));
}

export const qualityRowSchema = z.object({
  key: z.string(),
  name: z.string(),
  kind: z.enum(LIMIT_KINDS),
  value: z.string(),
  unit: z.enum(LIMIT_UNITS),
  allowed: z.enum(["yes", "no", ""]),
  text: z.string(),
});

export type QualityIssue = { path: (string | number)[]; message: string };

function limitIssue(row: QualityRowInput): QualityIssue | null {
  if (row.kind === "yes_no") return row.allowed === "" ? { path: ["allowed"], message: QUALITY_MESSAGES.allowed } : null;
  if (row.kind === "text") {
    const text = row.text.trim();
    if (text === "") return { path: ["text"], message: QUALITY_MESSAGES.text };
    if (text.length > QUALITY_TEXT_MAX) return { path: ["text"], message: QUALITY_MESSAGES.tooLong };
    return null;
  }
  const parsed = parsePercentText(row.value);
  if (parsed.status === "empty" || parsed.status === "invalid") return { path: ["value"], message: QUALITY_MESSAGES.limit };
  if (parsed.status === "too-many-decimals") return { path: ["value"], message: QUALITY_MESSAGES.decimals };
  if (row.unit === "percent" && parsed.hundredths > 10_000) return { path: ["value"], message: QUALITY_MESSAGES.percent };
  return null;
}

export function qualityRowsIssues(rows: readonly QualityRowInput[]): QualityIssue[] {
  const issues: QualityIssue[] = [];
  if (rows.length > MAX_QUALITY_ITEMS) issues.push({ path: [], message: QUALITY_MESSAGES.tooMany });
  rows.forEach((row, index) => {
    const name = row.name.trim();
    if (name === "") issues.push({ path: [index, "name"], message: QUALITY_MESSAGES.name });
    else if (name.length > QUALITY_TEXT_MAX) issues.push({ path: [index, "name"], message: QUALITY_MESSAGES.tooLong });
    else if (rows.slice(0, index).some((other) => sameItemName(other.name, name))) {
      issues.push({ path: [index, "name"], message: QUALITY_MESSAGES.repeated });
    }
    const limit = limitIssue(row);
    if (limit) issues.push({ ...limit, path: [index, ...limit.path] });
  });
  return issues;
}

export function qualityItemsBody(rows: readonly QualityRowInput[]): QualityItemBody[] {
  return rows.map((row) => {
    const name = row.name.trim();
    if (row.kind === "yes_no") return { name, limit: { kind: "yes_no", allowed: row.allowed === "yes" } };
    if (row.kind === "text") return { name, limit: { kind: "text", text: row.text.trim() } };
    const parsed = parsePercentText(row.value);
    const value = parsed.status === "ok" ? decimalFromHundredths(parsed.hundredths) : row.value;
    return { name, limit: { kind: "maximum", value, unit: row.unit } };
  });
}

export function qualityItemsOfRows(rows: readonly QualityRowInput[]): QualityItem[] {
  return qualityItemsBody(rows).map((item) => ({
    name: item.name,
    limit: {
      kind: item.limit.kind,
      value: item.limit.value ?? null,
      unit: item.limit.unit ?? null,
      allowed: item.limit.allowed ?? null,
      text: item.limit.text ?? null,
    },
  }));
}

export function sameQualityItems(a: readonly QualityItemBody[], b: readonly QualityItem[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((item, index) => {
    const other = b[index];
    if (!other || item.name !== other.name || item.limit.kind !== other.limit.kind) return false;
    if (item.limit.kind === "yes_no") return (item.limit.allowed ?? null) === other.limit.allowed;
    if (item.limit.kind === "text") return (item.limit.text ?? null) === other.limit.text;
    return (
      (item.limit.unit ?? null) === other.limit.unit &&
      limitInputText(item.limit.value ?? null) === limitInputText(other.limit.value)
    );
  });
}

export function qualityItemErrorPath(field: string | null, apiName: string, formName: string): string | null {
  if (!field || !field.startsWith(apiName)) return null;
  const match = /^(?:\[(\d+)\]|\.(\d+))(?:\.(.+))?$/.exec(field.slice(apiName.length));
  if (!match) return null;
  const index = match[1] ?? match[2] ?? "0";
  const rest = match[3] ?? "name";
  const key = rest.includes("allowed")
    ? "allowed"
    : rest.includes("text")
      ? "text"
      : rest.includes("unit")
        ? "unit"
        : rest.includes("value") || rest.includes("limit")
          ? "value"
          : "name";
  return `${formName}.${index}.${key}`;
}

export type QualityStandardInput = { product: string | null; items: QualityRowInput[] };
export type QualityStandardValues = { product_id: string; items: QualityItemBody[] };

export const QUALITY_STANDARD_MESSAGES = {
  product: "Escolha o produto.",
  productTaken: "Este produto já tem padrão.",
};

export function qualityStandardSchema({ takenProducts = [] }: { takenProducts?: readonly string[] } = {}) {
  return z
    .object({ product: z.string().nullable(), items: z.array(qualityRowSchema) })
    .transform((values, context): QualityStandardValues => {
      let failed = false;
      if (values.product === null) {
        failed = true;
        context.addIssue({ code: "custom", message: QUALITY_STANDARD_MESSAGES.product, path: ["product"], input: values.product });
      } else if (takenProducts.includes(values.product)) {
        failed = true;
        context.addIssue({
          code: "custom",
          message: QUALITY_STANDARD_MESSAGES.productTaken,
          path: ["product"],
          input: values.product,
        });
      }
      if (values.items.length === 0) {
        failed = true;
        context.addIssue({ code: "custom", message: QUALITY_MESSAGES.atLeastOne, path: ["items"], input: values.items });
      }
      for (const issue of qualityRowsIssues(values.items)) {
        failed = true;
        context.addIssue({ code: "custom", message: issue.message, path: ["items", ...issue.path], input: values.items });
      }
      if (failed || values.product === null) return z.NEVER;
      return { product_id: values.product, items: qualityItemsBody(values.items) };
    });
}
