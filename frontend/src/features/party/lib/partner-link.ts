import { safeReturnPath } from "@/lib/return-path";

import type { NoteSource } from "../api/note-partner";

const CHOSEN_PARTNER = "parceiro";
const ANY_ORIGIN = "http://app.invalid";

type Search = Pick<URLSearchParams, "get">;

export function noteSourceOf(search: Search): NoteSource | null {
  const batchId = search.get("lote");
  const fileId = search.get("arquivo");
  const noteId = search.get("nota");
  if (batchId) return fileId ? { batchId, fileId } : null;
  return noteId ? { noteId } : null;
}

export function returnPathOf(search: Search): string | null {
  const path = safeReturnPath(search.get("retorno"));
  if (!path) return null;
  const url = new URL(path, ANY_ORIGIN);
  url.searchParams.delete(CHOSEN_PARTNER);
  return safeReturnPath(`${url.pathname}${url.search}`);
}

export function withPartner(returnPath: string, partnerId: string): string {
  const url = new URL(returnPath, ANY_ORIGIN);
  url.searchParams.set(CHOSEN_PARTNER, partnerId);
  return `${url.pathname}${url.search}`;
}
