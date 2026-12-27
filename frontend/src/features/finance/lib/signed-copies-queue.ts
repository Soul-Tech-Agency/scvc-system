import { useCallback, useEffect, useReducer, useRef } from "react";

import { BUSY_CODE, isApiError, isNetworkError } from "@/lib/api/api-error";
import { UPLOAD_BUDGET_CODE, cancelUpload, isUploadError } from "@/lib/api/chunked-upload";
import type { UploadPurpose } from "@/lib/api/upload-paths";
import { isReleased } from "@/lib/api/upload-release";
import { fileExtension } from "@/lib/files";
import { HeicLoadError } from "@/lib/heic";
import { MEDIA_MESSAGES, mediaKind, reducePhoto, reducedPhotoProblem } from "@/lib/media";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import {
  againView,
  cancelingView,
  failedView,
  hasRoom,
  openSizes,
  plainView,
  viewOf,
  viewOfError,
  type UploadView,
} from "@/lib/upload-view";
import { useScreenAwake, useUploadComeback } from "@/lib/use-upload-session";

import { sendContractAttachment } from "../api/contract-attachments";
import type { SendAttachmentOptions, SignedCopiesSource } from "./signed-copies-source";
import { jpegNameOf } from "../documents/lib/photo";
import { CONTRACT_ATTACHMENT_LIMIT_CODE } from "../api/contract-attachments-contract";

export const SIGNED_COPIES_LIMIT = 10;
export const SIGNED_COPY_MAX_BYTES = 20 * 1_024 * 1_024;
export const MAX_CONCURRENT_SENDS = 2;
export const BUSY_RETRY_DELAY_MS = 5_000;
export const BUSY_MAX_RETRIES = 3;

export const SIGNED_COPY_MESSAGES = {
  type: "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).",
  empty: MEDIA_MESSAGES.empty,
  pdfTooLarge: "O arquivo passa de 20 MB.",
  photoTooLarge: MEDIA_MESSAGES.photoTooLarge,
  unreadablePhoto: MEDIA_MESSAGES.unreadablePhoto,
  limit: "Este contrato já tem 10 arquivos.",
  network: UPLOAD_TEXTS.cut,
  forbidden: "Você não pode anexar arquivos a este contrato.",
  gone: "Este contrato não existe mais.",
} as const;

export type QueueKind = "pdf" | "photo";

export type QueueStatus =
  | "preparing"
  | "ready"
  | "waiting"
  | "sending"
  | "sent"
  | "failed"
  | "refused";

export type QueueItem = {
  key: number;
  label: string;
  kind: QueueKind;
  file: File | null;
  status: QueueStatus;
  percent: number;
  message: string | null;
  retries: number;
  retryAt: number | null;
  canResend: boolean;
  view: UploadView | null;
  startsAfter: number;
};

export function isPdf(file: Pick<File, "type" | "name">): boolean {
  return file.type === "application/pdf" || (file.type === "" && fileExtension(file.name) === ".pdf");
}

export function queueKindOf(file: Pick<File, "type" | "name">): QueueKind | null {
  if (isPdf(file)) return "pdf";
  return mediaKind(file) === "photo" ? "photo" : null;
}

export function pdfProblem(file: Pick<File, "size">): string | null {
  if (file.size === 0) return SIGNED_COPY_MESSAGES.empty;
  return file.size > SIGNED_COPY_MAX_BYTES ? SIGNED_COPY_MESSAGES.pdfTooLarge : null;
}

export type SendFailure = { message: string; canResend: boolean; busy: boolean };

export function failureOf(error: unknown): SendFailure {
  if (isNetworkError(error)) return { message: SIGNED_COPY_MESSAGES.network, canResend: true, busy: false };
  if (isApiError(error)) {
    if (error.status === 503 && error.code === BUSY_CODE) return { message: error.message, canResend: true, busy: true };
    if (error.code === CONTRACT_ATTACHMENT_LIMIT_CODE) {
      return { message: SIGNED_COPY_MESSAGES.limit, canResend: false, busy: false };
    }
    if (error.status === 403) return { message: SIGNED_COPY_MESSAGES.forbidden, canResend: false, busy: false };
    if (error.status === 404) return { message: SIGNED_COPY_MESSAGES.gone, canResend: false, busy: false };
    if (error.status === 422) return { message: error.message, canResend: false, busy: false };
    return { message: error.message, canResend: true, busy: false };
  }
  return { message: SIGNED_COPY_MESSAGES.network, canResend: true, busy: false };
}

export type QueueRules = {
  labelOf?: (file: File) => string;
  reducePhotos: boolean;
  typeMessage: string;
  failureOf: (error: unknown) => SendFailure;
};

const SIGNED_COPY_RULES: QueueRules = { reducePhotos: true, typeMessage: SIGNED_COPY_MESSAGES.type, failureOf };

type Action =
  | { type: "add"; items: QueueItem[] }
  | { type: "patch"; key: number; patch: Partial<QueueItem> }
  | { type: "again"; key: number }
  | { type: "remove"; key: number }
  | { type: "clear" };

function reducer(state: QueueItem[], action: Action): QueueItem[] {
  switch (action.type) {
    case "add":
      return [...state, ...action.items];
    case "patch":
      return state.map((item) => (item.key === action.key ? { ...item, ...action.patch } : item));
    case "again":
      return state.map((item) =>
        item.key === action.key
          ? {
              ...item,
              status: "waiting",
              message: null,
              percent: 0,
              retries: 0,
              retryAt: null,
              view: item.view && againView(item.view),
            }
          : item,
      );
    case "remove":
      return state.filter((item) => item.key !== action.key);
    case "clear":
      return [];
  }
}

export function isBusy(item: Pick<QueueItem, "status">): boolean {
  return item.status === "sending" || item.status === "waiting";
}

export function useSignedCopiesQueue({
  contractId,
  onSent,
  companyId,
  asking = false,
  sendFile,
  purpose = "finance_contract_attachment",
  rules = SIGNED_COPY_RULES,
}: {
  contractId: string;
  onSent: () => void;
  companyId?: string;
  asking?: boolean;
  sendFile?: SignedCopiesSource["send"];
  purpose?: UploadPurpose;
  rules?: QueueRules;
}) {
  const staged = isReleased(purpose);
  const [items, dispatch] = useReducer(reducer, []);
  const sendRef = useRef(sendFile);
  useEffect(() => {
    sendRef.current = sendFile;
  });
  const keys = useRef(0);
  const counters = useRef({ pdf: 0, photo: 0 });
  const inFlight = useRef(new Map<number, AbortController>());
  const unprepared = useRef(new Map<number, File>());
  const timers = useRef(new Set<number>());
  const ends = useRef(0);
  const [tick, bump] = useReducer((count: number) => count + 1, 0);

  const prepare = useCallback((key: number, file: File) => {
    reducePhoto(file).then(
      (reduced) => {
        const problem = reducedPhotoProblem(reduced);
        dispatch({
          type: "patch",
          key,
          patch: problem
            ? { status: "refused", file: null, message: problem, view: staged ? plainView("refused", reduced.size, problem) : null }
            : { status: "ready", file: new File([reduced], jpegNameOf(file.name), { type: reduced.type }), view: null },
        });
      },
      (error: unknown) => {
        if (error instanceof HeicLoadError) {
          unprepared.current.set(key, file);
          dispatch({
            type: "patch",
            key,
            patch: { status: "failed", message: error.message, canResend: true, view: staged ? failedView(file.size, error.message, true) : null },
          });
          return;
        }
        dispatch({
          type: "patch",
          key,
          patch: {
            status: "refused",
            file: null,
            message: SIGNED_COPY_MESSAGES.unreadablePhoto,
            view: staged ? plainView("refused", file.size, SIGNED_COPY_MESSAGES.unreadablePhoto) : null,
          },
        });
      },
    );
  }, [staged]);

  const add = useCallback((files: File[]) => {
    const created = files.map((file): QueueItem => {
      const kind = queueKindOf(file);
      const key = (keys.current += 1);
      const base = { key, file, percent: 0, retries: 0, retryAt: null, canResend: false, view: null, startsAfter: 0 };
      const refused = (message: string) => (staged ? plainView("refused", file.size, message) : null);
      if (kind === null) {
        return { ...base, kind: "pdf", label: rules.labelOf?.(file) ?? "Arquivo", file: null, status: "refused", message: rules.typeMessage, view: refused(rules.typeMessage) };
      }
      counters.current[kind] += 1;
      const label = rules.labelOf?.(file) ?? `${kind === "pdf" ? "PDF" : "Foto"} ${counters.current[kind]}`;
      if (kind === "pdf" || !rules.reducePhotos) {
        const problem = pdfProblem(file);
        return problem
          ? { ...base, kind, label, file: null, status: "refused", message: problem, view: refused(problem) }
          : { ...base, kind, label, status: "ready", message: null };
      }
      return { ...base, kind, label, status: "preparing", message: null, view: staged ? plainView("preparing", file.size) : null };
    });
    dispatch({ type: "add", items: created });
    for (const item of created) {
      if (item.status !== "preparing" || !item.file) continue;
      const { key, file } = item;
      prepare(key, file);
    }
  }, [staged, rules, prepare]);

  const send = useCallback(() => {
    for (const item of items) {
      if (item.status !== "ready") continue;
      const view = staged ? plainView("waiting", item.file?.size ?? 0) : null;
      dispatch({ type: "patch", key: item.key, patch: { status: "waiting", view } });
    }
  }, [items, staged]);

  const resend = useCallback((key: number) => {
    const file = unprepared.current.get(key);
    if (!file) {
      dispatch({ type: "again", key });
      return;
    }
    unprepared.current.delete(key);
    dispatch({ type: "patch", key, patch: { status: "preparing", message: null, canResend: false, view: staged ? plainView("preparing", file.size) : null } });
    prepare(key, file);
  }, [staged, prepare]);

  const remove = useCallback((key: number) => {
    ends.current += 1;
    unprepared.current.delete(key);
    dispatch({ type: "remove", key });
  }, []);

  const cancel = useCallback(
    async (item: QueueItem) => {
      inFlight.current.get(item.key)?.abort();
      if (item.view?.uploadId) {
        dispatch({
          type: "patch",
          key: item.key,
          patch: { status: "sending", view: cancelingView(item.view) },
        });
        await cancelUpload(item.view.uploadId, companyId);
      }
      inFlight.current.delete(item.key);
      remove(item.key);
    },
    [companyId, remove],
  );

  const clear = useCallback(() => {
    for (const controller of inFlight.current.values()) controller.abort();
    inFlight.current.clear();
    unprepared.current.clear();
    dispatch({ type: "clear" });
  }, []);

  useEffect(() => {
    let running = inFlight.current.size;
    const now = Date.now();
    const starting: number[] = [];
    for (const item of items) {
      if (running >= MAX_CONCURRENT_SENDS) break;
      if (item.status !== "waiting" || !item.file || inFlight.current.has(item.key)) continue;
      if (item.retryAt !== null && item.retryAt > now) continue;
      if (item.startsAfter > ends.current) continue;
      if (staged && !hasRoom([...openSizes(items, item.key), ...starting], item.file.size)) continue;
      starting.push(item.file.size);
      running += 1;
      const { key, file, retries } = item;
      const controller = new AbortController();
      inFlight.current.set(key, controller);
      dispatch({ type: "patch", key, patch: { status: "sending", percent: 0, retryAt: null, view: staged ? plainView("checking", file.size) : null } });
      (sendRef.current ?? ((copy: File, options: SendAttachmentOptions) => sendContractAttachment(contractId, copy, options)))(file, {
        signal: controller.signal,
        companyId,
        onUpload: (snapshot) => dispatch({ type: "patch", key, patch: { view: viewOf(snapshot) } }),
        onProgress: ({ loaded, total }) =>
          dispatch({ type: "patch", key, patch: { percent: total > 0 ? Math.floor((loaded / total) * 100) : 0 } }),
      }, key).then(
        () => {
          inFlight.current.delete(key);
          ends.current += 1;
          const view = staged ? plainView("done", file.size) : null;
          dispatch({ type: "patch", key, patch: { status: "sent", percent: 100, file: null, view } });
          onSent();
        },
        (error: unknown) => {
          if (controller.signal.aborted) return;
          inFlight.current.delete(key);
          ends.current += 1;
          if (isUploadError(error)) {
            if (error.code === UPLOAD_BUDGET_CODE && inFlight.current.size > 0) {
              const view = plainView("waiting", file.size, UPLOAD_TEXTS.waitingForRoom);
              dispatch({ type: "patch", key, patch: { status: "waiting", view, startsAfter: ends.current + 1 } });
              return;
            }
            const view = viewOfError(error);
            const status = view.status === "refused" ? "refused" : "failed";
            dispatch({ type: "patch", key, patch: { status, message: error.message, canResend: view.action !== null, view } });
            return;
          }
          const failure = rules.failureOf(error);
          if (failure.busy && retries < BUSY_MAX_RETRIES) {
            dispatch({
              type: "patch",
              key,
              patch: { status: "waiting", retries: retries + 1, retryAt: Date.now() + BUSY_RETRY_DELAY_MS },
            });
            const timer = window.setTimeout(() => {
              timers.current.delete(timer);
              bump();
            }, BUSY_RETRY_DELAY_MS);
            timers.current.add(timer);
            return;
          }
          dispatch({
            type: "patch",
            key,
            patch: {
              status: "failed",
              message: failure.message,
              canResend: failure.canResend,
              view: staged ? failedView(file.size, failure.message, failure.canResend) : null,
            },
          });
        },
      );
    }
  }, [items, tick, contractId, onSent, companyId, staged, rules]);

  useEffect(() => {
    const controllers = inFlight.current;
    const pending = timers.current;
    return () => {
      for (const controller of controllers.values()) controller.abort();
      for (const timer of pending) window.clearTimeout(timer);
    };
  }, []);

  const busy = items.some(isBusy);
  useEffect(() => {
    if (!busy) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [busy]);

  const interrupted = items.filter((item) => item.view?.status === "interrupted");
  useUploadComeback(interrupted.length > 0, () => {
    for (const item of interrupted) resend(item.key);
  }, asking);
  useScreenAwake(staged && busy);

  const shown = items.map((item): QueueItem => {
    if (!staged || item.status !== "waiting" || !item.file || item.view?.message) return item;
    if (hasRoom(openSizes(items, item.key), item.file.size)) return item;
    return { ...item, view: plainView("waiting", item.file.size, UPLOAD_TEXTS.waitingForRoom) };
  });

  return { items: shown, add, send, resend, remove, cancel, clear, busy, staged };
}
