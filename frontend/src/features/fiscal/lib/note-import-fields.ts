import type { Invoice } from "@/lib/records/invoices";

import type { ImportLinkSuggestion, ImportSignature } from "../import/api-types";

export type NoteSource = "xml" | "pdf_typed";
export type NoteSignature = ImportSignature | "not_checked";

export type NoteDuplicatas =
  | { state: "none" }
  | { state: "not_checked" }
  | { state: "unreadable" }
  | {
      state: "read";
      count: number;
      total: number;
      title: NoteDuplicatasTitle | null;
    };

export type NoteDuplicatasTitle = {
  id: string;
  kind: "payable" | "receivable";
  description: string | null;
  hidden: boolean;
};

export type NoteImportFields = {
  source: NoteSource | null;
  signature: NoteSignature | null;
  signatureProblem: string | null;
  signatureKeptByName: string | null;
  signatureKeptAt: string | null;
  protocol: string | null;
  companyRole: string | null;
  linkSuggestion: ImportLinkSuggestion | null;
  duplicatas: NoteDuplicatas;
};

const SIGNATURES: readonly string[] = ["valid", "valid_legacy_chain", "valid_unchained", "invalid", "absent", "not_checked"];

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null ? Object.fromEntries(Object.entries(value)) : {};
}

function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function signatureOf(value: unknown): NoteSignature | null {
  const found = SIGNATURES.find((item) => item === value);
  switch (found) {
    case "valid":
    case "valid_legacy_chain":
    case "valid_unchained":
    case "invalid":
    case "absent":
    case "not_checked":
      return found;
    default:
      return null;
  }
}

function duplicatasOf(value: unknown): NoteDuplicatas {
  const raw = record(value);
  if (raw.state === "read") {
    const title = record(raw.title);
    const kind = title.kind === "receivable" ? "receivable" : title.kind === "payable" ? "payable" : null;
    return {
      state: "read",
      count: typeof raw.count === "number" ? raw.count : 0,
      total: typeof raw.total === "number" ? raw.total : 0,
      title:
        kind && typeof title.id === "string"
          ? { id: title.id, kind, description: text(title.description), hidden: title.hidden === true }
          : kind && title.hidden === true
            ? { id: "", kind, description: null, hidden: true }
            : null,
    };
  }
  if (raw.state === "none" || raw.state === "unreadable") return { state: raw.state };
  return { state: "not_checked" };
}

function suggestionOf(value: unknown): ImportLinkSuggestion | null {
  const raw = record(value);
  if (typeof raw.id !== "string" || typeof raw.label !== "string" || typeof raw.date !== "string") return null;
  const kind = ["purchase", "input_purchase", "freight", "sale", "title"].find((item) => item === raw.kind);
  if (!kind) return null;
  return {
    kind: kind as ImportLinkSuggestion["kind"],
    id: raw.id,
    label: raw.label,
    date: raw.date,
    total: typeof raw.total === "number" ? raw.total : null,
  };
}

/** The import fields ADR 0018 (A7) adds to a note, typed locally until `schema.ts` carries them. */
export function noteImportFields(invoice: Invoice): NoteImportFields {
  const raw = record(invoice);
  return {
    source: raw.source === "xml" || raw.source === "pdf_typed" ? raw.source : null,
    signature: signatureOf(raw.signature),
    signatureProblem: text(raw.signature_problem),
    signatureKeptByName: text(raw.signature_kept_by_name),
    signatureKeptAt: text(raw.signature_kept_at),
    protocol: text(raw.protocol),
    companyRole: text(raw.company_role),
    linkSuggestion: suggestionOf(raw.link_suggestion),
    duplicatas: duplicatasOf(raw.duplicatas),
  };
}

export type NoteMarks = { noXml: boolean; unverifiedSignature: boolean };

/** "Sem XML" and "Assinatura não verificada" are exclusive: a typed note has `signature = absent` but says only "Sem XML". */
export function noteMarks(invoice: Invoice): NoteMarks {
  if (invoice.direction !== "received") return { noXml: false, unverifiedSignature: false };
  const { source, signature } = noteImportFields(invoice);
  if (source === "pdf_typed") return { noXml: true, unverifiedSignature: false };
  return {
    noXml: false,
    unverifiedSignature:
      source === "xml" && (signature === "invalid" || signature === "absent" || signature === "valid_unchained"),
  };
}
