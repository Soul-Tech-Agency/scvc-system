import { isCalendarDate } from "@/lib/validators";
import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { normalizeDocument } from "@/lib/masks";

import type { DocumentFieldValues, DocumentType } from "../api/types";
import { accessKeyProblem, normalizeAccessKey } from "./access-key";
import { deriveFromLine, lineProblem, normalizeLine } from "./digitable-line";

export type FieldKind = "text" | "digits" | "money" | "date" | "party" | "access_key" | "line" | "mono" | "transaction";

export type FieldSpec = {
  name: string;
  label: string;
  kind: FieldKind;
  maxLength?: number;
  helper?: string;
};

export type FieldValue = string | NumberFieldValue;
export type FieldValueMap = Record<string, FieldValue>;
export type FieldErrors = Record<string, string>;

export const FIELD_SPECS: Readonly<Record<DocumentType, readonly FieldSpec[]>> = {
  nota_fiscal: [
    { name: "access_key", label: "Chave de acesso", kind: "access_key" },
    { name: "number", label: "Número", kind: "digits", maxLength: 9 },
    { name: "series", label: "Série", kind: "digits", maxLength: 3 },
    { name: "issuer_document", label: "CNPJ ou CPF de quem emitiu", kind: "party" },
    { name: "issuer_name", label: "Nome de quem emitiu", kind: "text", maxLength: 200 },
    { name: "recipient_document", label: "CNPJ ou CPF de quem recebeu", kind: "party" },
    { name: "issued_on", label: "Data de emissão", kind: "date" },
    { name: "total", label: "Valor total", kind: "money" },
  ],
  boleto: [
    { name: "digitable_line", label: "Linha digitável", kind: "line" },
    { name: "due_on", label: "Vencimento", kind: "date" },
    { name: "amount", label: "Valor", kind: "money" },
    { name: "beneficiary_name", label: "Beneficiário", kind: "text", maxLength: 200 },
    { name: "beneficiary_document", label: "CNPJ ou CPF do beneficiário", kind: "party" },
  ],
  comprovante: [
    { name: "paid_on", label: "Data do pagamento", kind: "date" },
    { name: "amount", label: "Valor", kind: "money" },
    { name: "bank", label: "Banco", kind: "text", maxLength: 200 },
    { name: "transaction_id", label: "Número da transação", kind: "transaction", maxLength: 64 },
  ],
  recibo: [
    { name: "paid_on", label: "Data do pagamento", kind: "date" },
    { name: "amount", label: "Valor", kind: "money" },
    { name: "bank", label: "Banco", kind: "text", maxLength: 200 },
    { name: "transaction_id", label: "Número da transação", kind: "transaction", maxLength: 64 },
  ],
  cupom: [
    { name: "issued_on", label: "Data", kind: "date" },
    { name: "amount", label: "Valor", kind: "money" },
    { name: "establishment_name", label: "Estabelecimento", kind: "text", maxLength: 200 },
    { name: "establishment_document", label: "CNPJ do estabelecimento", kind: "party" },
    { name: "nfce_access_key", label: "Chave de acesso da NFC-e", kind: "access_key" },
  ],
  contrato: [{ name: "description", label: "Descrição", kind: "text", maxLength: 120 }],
  pedido: [{ name: "description", label: "Descrição", kind: "text", maxLength: 120 }],
  outro: [{ name: "description", label: "Descrição", kind: "text", maxLength: 120 }],
};

export const OPEN_BY_DEFAULT: ReadonlySet<DocumentType> = new Set(["nota_fiscal", "boleto", "comprovante", "recibo"]);

export const MESSAGES = {
  date: "Data inválida. Use dd/mm/aaaa.",
  money: "Informe um valor maior que zero.",
  digits: "Use só números.",
  transaction: "Use só letras e números.",
  party: "Documento inválido. Confira os números.",
} as const;

export function specsOf(type: DocumentType | null): readonly FieldSpec[] {
  return type === null ? [] : FIELD_SPECS[type];
}

export function emptyValues(type: DocumentType | null): FieldValueMap {
  const values: FieldValueMap = {};
  for (const spec of specsOf(type)) values[spec.name] = spec.kind === "money" ? null : "";
  return values;
}

export function valuesFromDocument(type: DocumentType, fields: DocumentFieldValues | null): FieldValueMap {
  const values = emptyValues(type);
  for (const spec of specsOf(type)) {
    const raw = fields?.[spec.name];
    if (raw === null || raw === undefined) continue;
    values[spec.name] = spec.kind === "money" ? (typeof raw === "number" ? raw : Number(raw)) : String(raw);
  }
  return values;
}

/** Fields whose value comes from the digitable line (shown, not typed) while the line is valid. */
export function derivedNames(type: DocumentType | null, values: FieldValueMap): ReadonlySet<string> {
  if (type !== "boleto") return new Set();
  const line = String(values.digitable_line ?? "");
  if (normalizeLine(line).length < 47 || lineProblem(line) !== null) return new Set();
  const derived = deriveFromLine(line);
  const names = new Set<string>();
  if (derived.due_on) names.add("due_on");
  if (derived.amount) names.add("amount");
  return names;
}

export function normalizeFieldInput(spec: FieldSpec, raw: string): string {
  switch (spec.kind) {
    case "digits":
      return raw.replace(/\D/g, "").slice(0, spec.maxLength);
    case "access_key":
      return normalizeAccessKey(raw);
    case "line":
      return normalizeLine(raw);
    case "party":
      return normalizeDocument(raw);
    case "transaction":
      return raw.replace(/\s/g, "").slice(0, spec.maxLength);
    default:
      return spec.maxLength ? raw.slice(0, spec.maxLength) : raw;
  }
}

export function validateFields(type: DocumentType | null, values: FieldValueMap, skip: ReadonlySet<string> = new Set()): FieldErrors {
  const errors: FieldErrors = {};
  for (const spec of specsOf(type)) {
    if (skip.has(spec.name)) continue;
    const value = values[spec.name];
    if (spec.kind === "money") {
      if (isInvalidNumber(value)) errors[spec.name] = value.invalid;
      else if (value === 0) errors[spec.name] = MESSAGES.money;
      continue;
    }
    const text = typeof value === "string" ? value.trim() : "";
    if (text === "") continue;
    if (spec.kind === "date" && !isCalendarDate(text)) errors[spec.name] = MESSAGES.date;
    else if (spec.kind === "digits" && !/^\d+$/.test(text)) errors[spec.name] = MESSAGES.digits;
    else if (spec.kind === "access_key") {
      const problem = accessKeyProblem(text);
      if (problem) errors[spec.name] = problem;
    } else if (spec.kind === "line") {
      const problem = lineProblem(text);
      if (problem) errors[spec.name] = problem;
    } else if (spec.kind === "transaction" && !/^[A-Za-z0-9]+$/.test(text)) errors[spec.name] = MESSAGES.transaction;
    else if (spec.kind === "party" && ![11, 14].includes(text.length)) errors[spec.name] = MESSAGES.party;
  }
  return errors;
}

/** Only the filled fields, by the API's names. */
export function toApiFields(type: DocumentType | null, values: FieldValueMap, skip: ReadonlySet<string> = new Set()): Record<string, string | number> {
  const fields: Record<string, string | number> = {};
  for (const spec of specsOf(type)) {
    if (skip.has(spec.name)) continue;
    const value = values[spec.name];
    if (typeof value === "number") fields[spec.name] = value;
    else if (typeof value === "string" && value.trim() !== "") fields[spec.name] = value.trim();
  }
  return fields;
}

/** For PATCH: the changed fields only; a cleared field is sent as null. */
export function changedFields(
  type: DocumentType,
  before: FieldValueMap,
  after: FieldValueMap,
  skip: ReadonlySet<string> = new Set(),
): Record<string, string | number | null> {
  const changed: Record<string, string | number | null> = {};
  for (const spec of specsOf(type)) {
    if (skip.has(spec.name)) continue;
    const was = before[spec.name];
    const now = after[spec.name];
    if (was === now) continue;
    if (typeof now === "number") changed[spec.name] = now;
    else if (typeof now === "string") changed[spec.name] = now.trim() === "" ? null : now.trim();
    else changed[spec.name] = null;
  }
  return changed;
}
