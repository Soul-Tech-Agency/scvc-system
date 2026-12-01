import { useCallback, useEffect, useReducer, useRef } from "react";

import { BUSY_CODE, isApiError, isNetworkError } from "@/lib/api/api-error";
import { fileExtension } from "@/lib/files";
import { MEDIA_MESSAGES, mediaKind, reducePhoto, reducedPhotoProblem } from "@/lib/media";

import { sendContractAttachment } from "../api/contract-attachments";
import type { SendAttachmentOptions, SignedCopiesSource } from "./signed-copies-source";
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
  network: "Não enviada. Sem conexão com o servidor. Confira a internet e tente de novo.",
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

type Action =
  | { type: "add"; items: QueueItem[] }
  | { type: "patch"; key: number; patch: Partial<QueueItem> }
  | { type: "remove"; key: number }
  | { type: "clear" };

function reducer(state: QueueItem[], action: Action): QueueItem[] {
  switch (action.type) {
    case "add":
      return [...state, ...action.items];
    case "patch":
      return state.map((item) => (item.key === action.key ? { ...item, ...action.patch } : item));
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
  sendFile,
}: {
  contractId: string;
  onSent: () => void;
  companyId?: string;
  sendFile?: SignedCopiesSource["send"];
}) {
  const [items, dispatch] = useReducer(reducer, []);
  const sendRef = useRef(sendFile);
  useEffect(() => {
    sendRef.current = sendFile;
  });
  const keys = useRef(0);
  const counters = useRef({ pdf: 0, photo: 0 });
  const inFlight = useRef(new Map<number, AbortController>());
  const timers = useRef(new Set<number>());
  const [tick, bump] = useReducer((count: number) => count + 1, 0);

  const add = useCallback((files: File[]) => {
    const created = files.map((file): QueueItem => {
      const kind = queueKindOf(file);
      const key = (keys.current += 1);
      const base = { key, file, percent: 0, retries: 0, retryAt: null, canResend: false };
      if (kind === null) {
        return { ...base, kind: "pdf", label: "Arquivo", file: null, status: "refused", message: SIGNED_COPY_MESSAGES.type };
      }
      counters.current[kind] += 1;
      const label = `${kind === "pdf" ? "PDF" : "Foto"} ${counters.current[kind]}`;
      if (kind === "pdf") {
        const problem = pdfProblem(file);
        return problem
          ? { ...base, kind, label, file: null, status: "refused", message: problem }
          : { ...base, kind, label, status: "ready", message: null };
      }
      return { ...base, kind, label, status: "preparing", message: null };
    });
    dispatch({ type: "add", items: created });
    for (const item of created) {
      if (item.status !== "preparing" || !item.file) continue;
      const { key, file } = item;
      reducePhoto(file).then(
        (reduced) => {
          const problem = reducedPhotoProblem(reduced);
          dispatch({
            type: "patch",
            key,
            patch: problem ? { status: "refused", file: null, message: problem } : { status: "ready", file: reduced },
          });
        },
        () =>
          dispatch({
            type: "patch",
            key,
            patch: { status: "refused", file: null, message: SIGNED_COPY_MESSAGES.unreadablePhoto },
          }),
      );
    }
  }, []);

  const send = useCallback(() => {
    for (const item of items) {
      if (item.status === "ready") dispatch({ type: "patch", key: item.key, patch: { status: "waiting" } });
    }
  }, [items]);

  const resend = useCallback((key: number) => {
    dispatch({ type: "patch", key, patch: { status: "waiting", message: null, percent: 0, retries: 0, retryAt: null } });
  }, []);

  const remove = useCallback((key: number) => dispatch({ type: "remove", key }), []);

  const clear = useCallback(() => {
    for (const controller of inFlight.current.values()) controller.abort();
    inFlight.current.clear();
    dispatch({ type: "clear" });
  }, []);

  useEffect(() => {
    let running = inFlight.current.size;
    const now = Date.now();
    for (const item of items) {
      if (running >= MAX_CONCURRENT_SENDS) break;
      if (item.status !== "waiting" || !item.file || inFlight.current.has(item.key)) continue;
      if (item.retryAt !== null && item.retryAt > now) continue;
      running += 1;
      const { key, file, retries } = item;
      const controller = new AbortController();
      inFlight.current.set(key, controller);
      dispatch({ type: "patch", key, patch: { status: "sending", percent: 0, retryAt: null } });
      (sendRef.current ?? ((blob: Blob, options: SendAttachmentOptions) => sendContractAttachment(contractId, blob, options)))(file, {
        signal: controller.signal,
        companyId,
        onProgress: ({ loaded, total }) =>
          dispatch({ type: "patch", key, patch: { percent: total > 0 ? Math.floor((loaded / total) * 100) : 0 } }),
      }).then(
        () => {
          inFlight.current.delete(key);
          dispatch({ type: "patch", key, patch: { status: "sent", percent: 100, file: null } });
          onSent();
        },
        (error: unknown) => {
          inFlight.current.delete(key);
          if (controller.signal.aborted) return;
          const failure = failureOf(error);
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
            patch: { status: "failed", message: failure.message, canResend: failure.canResend },
          });
        },
      );
    }
  }, [items, tick, contractId, onSent, companyId]);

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

  return { items, add, send, resend, remove, clear, busy };
}
