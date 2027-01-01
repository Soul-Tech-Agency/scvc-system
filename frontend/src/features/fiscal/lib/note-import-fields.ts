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
    };

export type NoteDuplicatasTitle = {
  id: string;
  kind: "payable" | "receivable";
  description: string | null;
  hidden: boolean;
};

export type NotePurchase = {
  operation: "purchase" | "input_purchase";
  id: string | null;
  purchasedOn: string | null;
  status: string | null;
  openedFromNote: boolean;
};

export type NoteImportFields = {
  source: NoteSource | null;
  signature: NoteSignature | null;
  signatureProblem: string | null;
  signatureKeptByName: string | null;
  signatureKeptAt: string | null;
  protocol: string | null;
  title: NoteDuplicatasTitle | null;
  purchase: NotePurchase | null | undefined;
  inputPurchase: NotePurchase | null | undefined;
  companyRole: string | null;
  isEntry: boolean;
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
    return {
      state: "read",
      count: typeof raw.count === "number" ? raw.count : 0,
      total: typeof raw.total === "number" ? raw.total : 0,
    };
  }
  if (raw.state === "none" || raw.state === "unreadable") return { state: raw.state };
  return { state: "not_checked" };
}

function titleOf(value: unknown): NoteDuplicatasTitle | null {
  const raw = record(value);
  const kind = raw.kind === "receivable" ? "receivable" : raw.kind === "payable" ? "payable" : null;
  if (typeof raw.id === "string" && kind) {
    return { id: raw.id, kind, description: text(raw.description), hidden: false };
  }
  if (raw.hidden === true) return { id: "", kind: kind ?? "payable", description: null, hidden: true };
  return null;
}

function purchaseOf(operation: NotePurchase["operation"], value: unknown): NotePurchase | null | undefined {
  if (value === undefined) return undefined;
  const raw = record(value);
  const id = text(raw.id);
  if (id === null && raw.hidden !== true) return null;
  return {
    operation,
    id,
    purchasedOn: text(raw.purchased_on),
    status: text(raw.status),
    openedFromNote: raw.opened_from_note === true,
  };
}

function protocolOf(value: unknown): string | null {
  const raw = record(value);
  return raw.status === 100 && typeof raw.number === "string" && raw.number !== "" ? raw.number : null;
}

function suggestionOf(value: unknown): ImportLinkSuggestion | null {
  const raw = record(value);
  if (typeof raw.id !== "string" || typeof raw.label !== "string" || typeof raw.date !== "string") return null;
  const kind = ["purchase", "input_purchase", "freight", "sale"].find((item) => item === raw.kind);
  if (!kind) return null;
  return {
    kind: kind as ImportLinkSuggestion["kind"],
    id: raw.id,
    label: raw.label,
    date: raw.date,
  };
}

export function noteImportFields(invoice: Invoice): NoteImportFields {
  const raw = record(invoice);
  return {
    source: raw.source === "xml" || raw.source === "pdf_typed" ? raw.source : null,
    signature: signatureOf(raw.signature),
    signatureProblem: text(raw.signature_problem),
    signatureKeptByName: text(raw.signature_kept_by_name),
    signatureKeptAt: text(raw.signature_kept_at),
    protocol: protocolOf(raw.protocol),
    title: titleOf(raw.title),
    purchase: purchaseOf("purchase", raw.purchase),
    inputPurchase: purchaseOf("input_purchase", raw.input_purchase),
    companyRole: text(raw.company_role),
    isEntry: raw.is_entry === true,
    linkSuggestion: suggestionOf(raw.link_suggestion),
    duplicatas: duplicatasOf(raw.duplicatas),
  };
}

export type NoteMarks = { noXml: boolean; unverifiedSignature: boolean };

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
