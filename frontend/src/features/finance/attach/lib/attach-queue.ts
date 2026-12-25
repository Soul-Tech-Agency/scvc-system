import { useCallback, useEffect, useReducer, useRef } from "react";

import { BUSY_CODE, isApiError, isNetworkError } from "@/lib/api/api-error";
import { UPLOAD_BUDGET_CODE, cancelUpload, isUploadError } from "@/lib/api/chunked-upload";
import { isReleased } from "@/lib/api/upload-release";
import { formatFileSize } from "@/lib/files";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { againView, cancelingView, failedView, hasRoom, openSizes, plainView, viewOf, viewOfError, type UploadView } from "@/lib/upload-view";
import { useScreenAwake, useUploadComeback } from "@/lib/use-upload-session";

import { checkDuplicates, createDocument, previewXml } from "../../documents/api/documents";
import type { DocumentTarget, DocumentType, DuplicateHit, FinanceDocument, XmlPreview } from "../../documents/api/types";
import { classifyAttachError } from "../../documents/lib/attach-errors";
import { derivedNames, specsOf, toApiFields, validateFields, valuesFromDocument, emptyValues, type FieldErrors, type FieldValueMap } from "../../documents/lib/field-specs";
import { createKeyRing } from "../../documents/lib/idempotency";
import { DocumentPhotoError, prepareUpload } from "../../documents/lib/photo";
import { sha256Hex } from "@/lib/sha256";
import { FILE_MESSAGES } from "../../documents/lib/labels";
import { ATTACH_TEXTS } from "./texts";

export const MAX_CONCURRENT_SENDS = 2;
export const BUSY_RETRY_DELAY_MS = 5_000;
export const BUSY_MAX_RETRIES = 3;

export type RowStatus = "preparing" | "ready" | "waiting" | "sending" | "sent" | "failed" | "refused" | "duplicate";

export type AttachRow = {
  key: number;
  file: File;
  capturedAt: string | null;
  sha: string | null;
  status: RowStatus;
  kept: boolean;
  percent: number;
  message: string | null;
  canRetry: boolean;
  values: FieldValueMap;
  errors: FieldErrors;
  preview: XmlPreview | null;
  needsUnverified: boolean;
  confirmUnverified: boolean;
  hits: DuplicateHit[];
  restricted: number;
  confirmDuplicate: boolean;
  retries: number;
  retryAt: number | null;
  document: FinanceDocument | null;
  open: boolean;
  view: UploadView | null;
  startsAfter: number;
};

export type Blocked = { kind: "forbidden" | "gone"; message: string };

type Action =
  | { type: "add"; rows: AttachRow[] }
  | { type: "patch"; key: number; patch: Partial<AttachRow> }
  | { type: "patchAll"; patch: (row: AttachRow) => Partial<AttachRow> }
  | { type: "remove"; key: number }
  | { type: "clear" };

function reducer(state: AttachRow[], action: Action): AttachRow[] {
  switch (action.type) {
    case "add":
      return [...state, ...action.rows];
    case "patch":
      return state.map((row) => (row.key === action.key ? { ...row, ...action.patch } : row));
    case "patchAll":
      return state.map((row) => ({ ...row, ...action.patch(row) }));
    case "remove":
      return state.filter((row) => row.key !== action.key);
    case "clear":
      return [];
  }
}

export function isRowBusy(row: Pick<AttachRow, "status">): boolean {
  return row.status === "sending" || row.status === "waiting";
}

export function effectiveType(row: Pick<AttachRow, "preview">, type: DocumentType | null): DocumentType | null {
  return row.preview ? "nota_fiscal" : type;
}

export type RowFailure =
  | { kind: "blocked"; blocked: Blocked }
  | { kind: "busy" }
  | { kind: "retry"; message: string }
  | { kind: "duplicate"; hits: DuplicateHit[] }
  | { kind: "unverified"; message: string }
  | { kind: "refused"; message: string }
  | { kind: "field"; field: string; message: string };

const REFUSED_CODES = new Set(["note_already_attached", "conflicting_content", "restricted_note", "verified_xml_available"]);

export function failureOfRow(error: unknown, where: string, forbiddenMessage: string, missingMessage: string): RowFailure {
  if (isNetworkError(error)) return { kind: "retry", message: UPLOAD_TEXTS.cut };
  if (isApiError(error)) {
    if (error.status === 403) return { kind: "blocked", blocked: { kind: "forbidden", message: forbiddenMessage } };
    if (error.status === 404) return { kind: "blocked", blocked: { kind: "gone", message: missingMessage } };
    if (error.status === 503 && error.code === BUSY_CODE) return { kind: "busy" };
    if (error.status >= 500 || error.status === 401) return { kind: "retry", message: ATTACH_TEXTS.nothingStored };
    if (error.code === "attachment_limit") return { kind: "refused", message: ATTACH_TEXTS.limitRow(where) };
    if (REFUSED_CODES.has(error.code)) return { kind: "refused", message: error.message };
  }
  const failure = classifyAttachError(error);
  switch (failure.kind) {
    case "duplicate":
      return { kind: "duplicate", hits: failure.hits };
    case "unverified":
      return { kind: "unverified", message: failure.message };
    case "field":
      return { kind: "field", field: failure.field, message: failure.message };
    case "key_reused":
      return { kind: "retry", message: ATTACH_TEXTS.nothingStored };
    default:
      return { kind: "refused", message: failure.message };
  }
}

function waitingView(row: Pick<AttachRow, "view" | "file">): UploadView {
  return row.view ? againView(row.view) : plainView("waiting", row.file.size);
}

export function useAttachQueue({
  companyId,
  links,
  type,
  allowXml,
  where,
  forbiddenMessage,
  missingMessage,
  onBlocked,
  asking = false,
}: {
  companyId: string;
  links: DocumentTarget[];
  type: DocumentType | null;
  allowXml: boolean;
  where: string;
  forbiddenMessage: string;
  missingMessage: string;
  onBlocked: (blocked: Blocked) => void;
  asking?: boolean;
}) {
  const staged = isReleased("finance_document");
  const [rows, dispatch] = useReducer(reducer, []);
  const ends = useRef(0);
  const keys = useRef(0);
  const inFlight = useRef(new Map<number, AbortController>());
  const rings = useRef(new Map<number, ReturnType<typeof createKeyRing>>());
  const timers = useRef(new Set<number>());
  const [tick, bump] = useReducer((count: number) => count + 1, 0);
  const latest = useRef({ type, links, onBlocked });
  useEffect(() => {
    latest.current = { type, links, onBlocked };
  });

  const prepare = useCallback(
    async (key: number, chosen: File) => {
      let ready = chosen;
      let capturedAt: string | null = null;
      try {
        const prepared = await prepareUpload(chosen);
        ready = prepared.file;
        capturedAt = prepared.capturedAt;
      } catch (error) {
        dispatch({
          type: "patch",
          key,
          patch: { status: "refused", kept: false, message: error instanceof DocumentPhotoError ? error.message : FILE_MESSAGES.type },
        });
        return;
      }
      const sha = await sha256Hex(ready);
      dispatch({ type: "patch", key, patch: { file: ready, capturedAt, sha } });
      if (ready.name.toLowerCase().endsWith(".xml") && allowXml) {
        try {
          const preview = await previewXml(ready, undefined, companyId);
          dispatch({
            type: "patch",
            key,
            patch: {
              status: "ready",
              preview,
              values: valuesFromDocument("nota_fiscal", preview.fields),
              hits: preview.duplicates ?? [],
              needsUnverified: preview.signature !== "valid",
            },
          });
        } catch (error) {
          dispatch({
            type: "patch",
            key,
            patch: { status: "refused", kept: false, message: isApiError(error) ? error.message : "Este XML não é uma nota fiscal que o sistema consiga ler." },
          });
        }
        return;
      }
      try {
        const found = sha ? await checkDuplicates({ sha256: sha }, undefined, companyId) : { duplicates: [], restricted_count: 0 };
        dispatch({ type: "patch", key, patch: { status: "ready", hits: found.duplicates, restricted: found.restricted_count } });
      } catch {
        dispatch({ type: "patch", key, patch: { status: "ready" } });
      }
    },
    [allowXml, companyId],
  );

  const add = useCallback(
    (files: File[]) => {
      const created = files.map((file): AttachRow => {
        keys.current += 1;
        return {
          key: keys.current,
          file,
          capturedAt: null,
          sha: null,
          status: "preparing",
          kept: true,
          percent: 0,
          message: null,
          canRetry: false,
          values: emptyValues(latest.current.type),
          errors: {},
          preview: null,
          needsUnverified: false,
          confirmUnverified: false,
          hits: [],
          restricted: 0,
          confirmDuplicate: false,
          retries: 0,
          retryAt: null,
          document: null,
          open: false,
          view: null,
          startsAfter: 0,
        };
      });
      dispatch({ type: "add", rows: created });
      for (const row of created) void prepare(row.key, row.file);
    },
    [prepare],
  );

  const patch = useCallback((key: number, changes: Partial<AttachRow>) => dispatch({ type: "patch", key, patch: changes }), []);
  const remove = useCallback((key: number) => {
    inFlight.current.get(key)?.abort();
    inFlight.current.delete(key);
    ends.current += 1;
    dispatch({ type: "remove", key });
  }, []);
  const cancel = useCallback(
    async (row: AttachRow) => {
      inFlight.current.get(row.key)?.abort();
      if (row.view?.uploadId) {
        dispatch({ type: "patch", key: row.key, patch: { status: "sending", view: cancelingView(row.view) } });
        await cancelUpload(row.view.uploadId, companyId);
      }
      remove(row.key);
    },
    [companyId, remove],
  );
  const clear = useCallback(() => {
    for (const controller of inFlight.current.values()) controller.abort();
    inFlight.current.clear();
    dispatch({ type: "clear" });
  }, []);

  const resetFields = useCallback((next: DocumentType | null) => {
    dispatch({ type: "patchAll", patch: (row) => (row.preview ? {} : { values: emptyValues(next), errors: {} }) });
  }, []);

  const send = useCallback((): boolean => {
    if (rows.some((row) => row.status === "preparing")) return false;
    let valid = true;
    const chosen = rows.filter((row) => row.status === "ready" || row.status === "failed" || row.status === "duplicate");
    for (const row of chosen) {
      const kind = effectiveType(row, type);
      const locked = row.preview ? new Set(specsOf("nota_fiscal").map((spec) => spec.name)) : derivedNames(kind, row.values);
      const errors = row.status === "ready" ? validateFields(kind, row.values, locked) : {};
      if (row.needsUnverified && !row.confirmUnverified && row.status === "ready") errors.unverified = "Confirme para anexar o XML sem a assinatura verificada.";
      if (Object.keys(errors).length > 0) {
        valid = false;
        dispatch({ type: "patch", key: row.key, patch: { errors, open: true } });
      }
    }
    if (!valid) return false;
    for (const row of chosen) {
      const view = staged ? waitingView(row) : null;
      if (row.status === "ready") dispatch({ type: "patch", key: row.key, patch: { status: "waiting", errors: {}, message: null, view } });
      if (row.status === "failed" && row.canRetry) dispatch({ type: "patch", key: row.key, patch: { status: "waiting", message: null, retries: 0, retryAt: null, view } });
    }
    return true;
  }, [rows, type, staged]);

  const again = useCallback(
    (key: number, patch: Partial<AttachRow>) =>
      dispatch({
        type: "patchAll",
        patch: (row) => (row.key === key ? { status: "waiting", message: null, percent: 0, view: staged ? waitingView(row) : null, ...patch } : {}),
      }),
    [staged],
  );

  const retry = useCallback((key: number) => again(key, { retries: 0, retryAt: null }), [again]);

  const attachAnyway = useCallback((key: number) => again(key, { confirmDuplicate: true }), [again]);

  useEffect(() => {
    let running = inFlight.current.size;
    const now = Date.now();
    const starting: number[] = [];
    for (const row of rows) {
      if (running >= MAX_CONCURRENT_SENDS) break;
      if (row.status !== "waiting" || inFlight.current.has(row.key)) continue;
      if (row.retryAt !== null && row.retryAt > now) continue;
      const kind = effectiveType(row, latest.current.type);
      if (!kind) continue;
      if (row.startsAfter > ends.current) continue;
      if (staged && !hasRoom([...openSizes(rows, row.key), ...starting], row.file.size)) continue;
      starting.push(row.file.size);
      running += 1;
      const controller = new AbortController();
      inFlight.current.set(row.key, controller);
      dispatch({ type: "patch", key: row.key, patch: { status: "sending", percent: 0, retryAt: null, view: staged ? { ...waitingView(row), status: "checking" } : null } });
      const locked = row.preview ? new Set<string>() : derivedNames(kind, row.values);
      const body = {
        type: kind,
        fields: row.preview ? {} : toApiFields(kind, row.values, locked),
        links: latest.current.links,
        file: row.file,
        capturedAt: row.capturedAt,
        confirmDuplicate: row.confirmDuplicate || undefined,
        confirmUnverifiedSignature: row.needsUnverified && row.confirmUnverified ? true : undefined,
      };
      let ring = rings.current.get(row.key);
      if (!ring) {
        ring = createKeyRing();
        rings.current.set(row.key, ring);
      }
      const idempotencyKey = ring.keyFor(
        JSON.stringify([row.sha, body.type, body.fields, body.links, body.capturedAt, body.confirmDuplicate, body.confirmUnverifiedSignature]),
      );
      createDocument(
        { ...body, idempotencyKey },
        {
          signal: controller.signal,
          companyId,
          onUpload: (snapshot) => {
            if (!controller.signal.aborted) dispatch({ type: "patch", key: row.key, patch: { view: viewOf(snapshot) } });
          },
          onProgress: ({ loaded, total }) =>
            dispatch({ type: "patch", key: row.key, patch: { percent: total > 0 ? Math.floor((loaded / total) * 100) : 0 } }),
        },
      ).then(
        (document) => {
          inFlight.current.delete(row.key);
          ends.current += 1;
          const view = staged ? plainView("done", row.file.size) : null;
          dispatch({ type: "patch", key: row.key, patch: { status: "sent", percent: 100, document, message: null, view } });
        },
        (error: unknown) => {
          if (controller.signal.aborted) return;
          inFlight.current.delete(row.key);
          ends.current += 1;
          const key = row.key;
          const size = row.file.size;
          if (isUploadError(error)) {
            if (error.code === UPLOAD_BUDGET_CODE && inFlight.current.size > 0) {
              const view = plainView("waiting", size, UPLOAD_TEXTS.waitingForRoom);
              dispatch({ type: "patch", key, patch: { status: "waiting", view, startsAfter: ends.current + 1 } });
              return;
            }
            const view = viewOfError(error);
            const status = view.status === "refused" ? "refused" : "failed";
            dispatch({ type: "patch", key, patch: { status, canRetry: view.action !== null, message: error.message, view } });
            return;
          }
          const failure = failureOfRow(error, where, forbiddenMessage, missingMessage);
          const failed = (message: string, canRetry: boolean) => (staged ? failedView(size, message, canRetry) : null);
          switch (failure.kind) {
            case "blocked":
              dispatch({ type: "patch", key, patch: { status: "failed", canRetry: false, message: failure.blocked.message, view: failed(failure.blocked.message, false) } });
              dispatch({ type: "patchAll", patch: (each) => (each.status === "waiting" ? { status: "ready", view: null } : {}) });
              latest.current.onBlocked(failure.blocked);
              return;
            case "busy":
              if (row.retries < BUSY_MAX_RETRIES) {
                dispatch({ type: "patch", key, patch: { status: "waiting", retries: row.retries + 1, retryAt: Date.now() + BUSY_RETRY_DELAY_MS } });
                const timer = window.setTimeout(() => {
                  timers.current.delete(timer);
                  bump();
                }, BUSY_RETRY_DELAY_MS);
                timers.current.add(timer);
              } else {
                dispatch({ type: "patch", key, patch: { status: "failed", canRetry: true, message: ATTACH_TEXTS.nothingStored } });
              }
              return;
            case "retry":
              dispatch({ type: "patch", key, patch: { status: "failed", canRetry: true, message: failure.message, view: failed(failure.message, true) } });
              return;
            case "duplicate":
              dispatch({ type: "patch", key, patch: { status: "duplicate", hits: failure.hits, view: null } });
              return;
            case "unverified":
              dispatch({ type: "patch", key, patch: { status: "ready", needsUnverified: true, errors: { unverified: failure.message }, open: true, view: null } });
              return;
            case "field":
              dispatch({ type: "patch", key, patch: { status: "ready", errors: { [failure.field]: failure.message }, open: true, view: null } });
              return;
            case "refused":
              dispatch({ type: "patch", key, patch: { status: "refused", message: failure.message, view: staged ? plainView("refused", size, failure.message) : null } });
          }
        },
      );
    }
  }, [rows, tick, companyId, where, forbiddenMessage, missingMessage, staged]);

  useEffect(() => {
    const controllers = inFlight.current;
    const pending = timers.current;
    return () => {
      for (const controller of controllers.values()) controller.abort();
      for (const timer of pending) window.clearTimeout(timer);
    };
  }, []);

  const busy = rows.some(isRowBusy);
  const interrupted = rows.filter((row) => row.view?.status === "interrupted");
  useUploadComeback(interrupted.length > 0, () => {
    for (const row of interrupted) retry(row.key);
  }, asking);
  useScreenAwake(staged && busy);

  const shown = rows.map((row): AttachRow => {
    if (!staged || row.status !== "waiting" || row.view?.message) return row;
    if (hasRoom(openSizes(rows, row.key), row.file.size)) return row;
    return { ...row, view: plainView("waiting", row.file.size, UPLOAD_TEXTS.waitingForRoom) };
  });

  return { rows: shown, add, patch, remove, cancel, clear, resetFields, send, retry, attachAnyway, busy, staged };
}

export function rowSummary(row: AttachRow): string {
  return `${row.file.name} · ${formatFileSize(row.file.size)}`;
}
