import { isApiError } from "@/lib/api/api-error";
import { isUploadError, percentOf } from "@/lib/api/chunked-upload";

import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import type { DuplicateHit } from "../api/types";
import { FILE_MESSAGES } from "./labels";

export const ATTACH_TEXTS = {
  forbidden: "Você não tem permissão para anexar documentos nesta conta.",
  notFound: "A conta não existe mais.",
  conflict: "Este documento foi alterado por outra pessoa.",
  unverified: "Não foi possível verificar a assinatura digital deste XML.",
  keyReused: "Esta tentativa já foi usada para outro arquivo. Tente de novo.",
  limit: "Esta conta já tem 10 documentos.",
  restrictedNote: "Nota já registrada em conta restrita.",
} as const;

export type AttachFailure =
  | { kind: "network"; message: string }
  | { kind: "canceled"; message: string }
  | { kind: "interrupted"; message: string; percent: number }
  | { kind: "forbidden"; message: string }
  | { kind: "gone"; message: string }
  | { kind: "duplicate"; message: string; hits: DuplicateHit[] }
  | { kind: "unverified"; message: string }
  | { kind: "conflicting_content"; message: string }
  | { kind: "verified_xml_available"; message: string }
  | { kind: "restricted_note"; message: string }
  | { kind: "conflict"; message: string }
  | { kind: "key_reused"; message: string }
  | { kind: "field"; field: string; message: string }
  | { kind: "alert"; message: string };

function hitsOf(error: unknown): DuplicateHit[] {
  const raw = isApiError(error) ? error.details.duplicates : undefined;
  return Array.isArray(raw) ? (raw as DuplicateHit[]) : [];
}

export function classifyAttachError(error: unknown): AttachFailure {
  if (error instanceof DOMException && error.name === "AbortError") return { kind: "canceled", message: UPLOAD_TEXTS.canceled };
  if (!isApiError(error)) return { kind: "alert", message: "Erro interno. Tente novamente." };
  const { code, status, message, field } = error;
  if (isUploadError(error)) {
    if (error.outcome === "interrupted") return { kind: "interrupted", message, percent: percentOf(error.snapshot) };
    if (error.outcome === "refused") return { kind: "field", field: "file", message };
    return { kind: "alert", message };
  }
  if (code === "network") return { kind: "network", message };
  if (status === 403) return { kind: "forbidden", message: ATTACH_TEXTS.forbidden };
  if (status === 404) return { kind: "gone", message: ATTACH_TEXTS.notFound };
  if (code === "possible_duplicate") return { kind: "duplicate", message, hits: hitsOf(error) };
  if (code === "signature_not_verified") return { kind: "unverified", message: message || ATTACH_TEXTS.unverified };
  if (code === "conflicting_content") return { kind: "conflicting_content", message };
  if (code === "verified_xml_available") return { kind: "verified_xml_available", message };
  if (code === "idempotency_key_reused") return { kind: "key_reused", message: message || ATTACH_TEXTS.keyReused };
  if (code === "restricted_note") return { kind: "restricted_note", message: ATTACH_TEXTS.restrictedNote };
  if (status === 409) return { kind: "conflict", message: ATTACH_TEXTS.conflict };
  if (status === 413) return { kind: "field", field: "file", message: FILE_MESSAGES.tooLarge };
  if (status === 415) return { kind: "field", field: "file", message };
  if (code === "attachment_limit") return { kind: "field", field: "file", message: message || ATTACH_TEXTS.limit };
  if (field) return { kind: "field", field, message };
  return { kind: "alert", message };
}
