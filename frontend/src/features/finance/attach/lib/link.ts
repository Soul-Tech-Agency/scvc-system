import type { DocumentType } from "../../documents/api/types";

export const ATTACH_MAX_TARGETS = 50;
export const ATTACH_LIMIT = 10;

export type AttachKind = "conta" | "baixa" | "contrato";

export type AttachLink = {
  companyId: string;
  kind: AttachKind;
  ids: string[];
  type: DocumentType | null;
};

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const KINDS: readonly AttachKind[] = ["conta", "baixa", "contrato"];
const DOCUMENT_TYPES: readonly DocumentType[] = [
  "nota_fiscal",
  "boleto",
  "cupom",
  "contrato",
  "pedido",
  "comprovante",
  "recibo",
  "outro",
];

type Params = Pick<URLSearchParams, "get">;

function isKind(value: string | null): value is AttachKind {
  return KINDS.includes(value as AttachKind);
}

export function isDocumentType(value: string | null | undefined): value is DocumentType {
  return DOCUMENT_TYPES.includes(value as DocumentType);
}

// Anything missing or malformed is an incomplete link (ADR 0023 Decision 2); unknown parameters are ignored.
export function parseAttachLink(params: Params): AttachLink | null {
  const companyId = params.get("empresa");
  const kind = params.get("alvo");
  const rawIds = params.get("ids");
  if (!companyId || !UUID.test(companyId) || !isKind(kind) || !rawIds) return null;
  const parts = rawIds.split(",");
  if (parts.length > ATTACH_MAX_TARGETS || !parts.every((part) => UUID.test(part))) return null;
  const ids = [...new Set(parts)];
  if (kind === "contrato" && ids.length !== 1) return null;
  const rawType = params.get("tipo");
  const type = kind !== "contrato" && isDocumentType(rawType) ? rawType : null;
  return { companyId, kind, ids, type };
}

export const TARGET_PARAM: Readonly<Record<AttachKind, "title" | "settlement" | "contract">> = {
  conta: "title",
  baixa: "settlement",
  contrato: "contract",
};
