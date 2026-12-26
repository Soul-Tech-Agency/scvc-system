import { timesSessionWasLeft } from "@/lib/active-company";
import { isApiError, isNetworkError } from "@/lib/api/api-error";
import { fileExtension } from "@/lib/files";

import { uploadFile, type UploadResult } from "./import-api";

export const MAX_BATCH_FILES = 100;
export const CONCURRENT_UPLOADS = 2;
const MEGABYTE = 1024 * 1024;

export const FILE_LIMITS = {
  ".xml": { bytes: MEGABYTE, message: "O XML passa de 1 MB." },
  ".pdf": { bytes: 5 * MEGABYTE, message: "O PDF passa de 5 MB." },
  ".zip": { bytes: 50 * MEGABYTE, message: "O .zip passa de 50 MB." },
} as const;

export const QUEUE_TEXTS = {
  extension: "Envie arquivos XML, PDF ou .zip.",
  empty: "O arquivo está vazio.",
  failed: "Não conseguimos enviar este arquivo.",
  aborted: "Envio cancelado.",
} as const;

export type LocalStatus = "queued" | "sending" | "failed" | "refused";

export type LocalFile = {
  localId: string;
  file: File;
  status: LocalStatus;
  progress: number;
  message: string | null;
  idempotencyKey: string;
  retryable: boolean;
};

export type QueueSnapshot = {
  items: readonly LocalFile[];
  blocked: string | null;
  running: boolean;
  leftOut: readonly string[];
};

export type UploadedEvent = { file: File; result: UploadResult };

export type QueueEvents = {
  onUploaded?: (event: UploadedEvent) => void;
  onSessionEnded?: () => void;
  onBatchClosed?: () => void;
};

export type Overflow = { kept: File[]; left: File[] };

export function deviceCheck(file: File): string | null {
  const extension = fileExtension(file.name);
  if (!(extension in FILE_LIMITS)) return QUEUE_TEXTS.extension;
  if (file.size === 0) return QUEUE_TEXTS.empty;
  const limit = FILE_LIMITS[extension as keyof typeof FILE_LIMITS];
  return file.size > limit.bytes ? limit.message : null;
}

export function splitByCapacity(files: readonly File[], room: number): Overflow {
  const capacity = Math.max(room, 0);
  return { kept: files.slice(0, capacity), left: files.slice(capacity) };
}

function newId(): string {
  return crypto.randomUUID();
}

export type UploadQueue = {
  subscribe: (listener: () => void) => () => void;
  getSnapshot: () => QueueSnapshot;
  add: (files: readonly File[]) => void;
  cancel: (localId: string) => void;
  retry: (localId: string) => void;
  remove: (localId: string) => void;
  abort: () => void;
  noteLeftOut: (names: readonly string[]) => void;
  setEvents: (events: QueueEvents) => void;
};

type Sender = typeof uploadFile;

export function createUploadQueue(batchId: string, send: Sender = uploadFile): UploadQueue {
  let items: LocalFile[] = [];
  let blocked: string | null = null;
  let leftOut: readonly string[] = [];
  let events: QueueEvents = {};
  let snapshot: QueueSnapshot = { items, blocked, running: false, leftOut };
  const listeners = new Set<() => void>();
  const controllers = new Map<string, AbortController>();

  const publish = () => {
    snapshot = {
      items,
      blocked,
      leftOut,
      running: items.some((item) => item.status === "queued" || item.status === "sending"),
    };
    for (const listener of listeners) listener();
  };

  const patch = (localId: string, change: Partial<LocalFile>) => {
    items = items.map((item) => (item.localId === localId ? { ...item, ...change } : item));
    publish();
  };

  const drop = (localId: string) => {
    items = items.filter((item) => item.localId !== localId);
    publish();
  };

  const failQueued = (message: string, retryable = false) => {
    items = items.map((item) =>
      item.status === "queued"
        ? { ...item, status: retryable ? "failed" : "refused", message, retryable }
        : item,
    );
    publish();
  };

  const pump = () => {
    if (blocked) return;
    let sending = items.filter((item) => item.status === "sending").length;
    for (const item of items) {
      if (sending >= CONCURRENT_UPLOADS) return;
      if (item.status !== "queued") continue;
      sending += 1;
      void start(item);
    }
  };

  const start = async (item: LocalFile) => {
    const controller = new AbortController();
    controllers.set(item.localId, controller);
    patch(item.localId, { status: "sending", progress: 0, message: null });
    let lastStep = 0;
    try {
      const result = await send(batchId, item.file, item.idempotencyKey, {
        signal: controller.signal,
        onProgress: (fraction) => {
          const step = Math.floor(fraction * 10);
          if (step === lastStep) return;
          lastStep = step;
          patch(item.localId, { progress: step * 10 });
        },
      });
      drop(item.localId);
      events.onUploaded?.({ file: item.file, result });
    } catch (error) {
      if (controller.signal.aborted) {
        drop(item.localId);
      } else if (isApiError(error) && error.status === 422 && error.code === "invoice_import_limit") {
        blocked = error.message;
        patch(item.localId, { status: "failed", message: error.message, retryable: true });
        failQueued(error.message, true);
      } else if (isApiError(error) && error.status === 401) {
        blocked = error.message;
        patch(item.localId, { status: "failed", message: error.message, retryable: true });
        failQueued(error.message, true);
        events.onSessionEnded?.();
      } else if (isApiError(error) && (error.code === "invoice_import_closed" || error.code === "invoice_import_in_progress")) {
        blocked = error.message;
        patch(item.localId, { status: "refused", message: error.message, retryable: false });
        failQueued(error.message);
        events.onBatchClosed?.();
      } else if (isApiError(error) && error.status >= 400 && error.status < 500 && error.status !== 408 && error.status !== 429) {
        patch(item.localId, { status: "refused", message: error.message, retryable: false });
      } else {
        patch(item.localId, {
          status: "failed",
          message: isApiError(error) && isNetworkError(error) ? error.message : QUEUE_TEXTS.failed,
          retryable: true,
        });
      }
    } finally {
      controllers.delete(item.localId);
      pump();
    }
  };

  return {
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    getSnapshot: () => snapshot,
    add(files) {
      const added: LocalFile[] = files.map((file) => {
        const problem = deviceCheck(file);
        return {
          localId: newId(),
          file,
          status: problem ? "refused" : "queued",
          progress: 0,
          message: problem,
          idempotencyKey: newId(),
          retryable: false,
        };
      });
      blocked = null;
      items = [...items, ...added];
      publish();
      pump();
    },
    cancel(localId) {
      const controller = controllers.get(localId);
      if (controller) controller.abort();
      else drop(localId);
    },
    retry(localId) {
      blocked = null;
      patch(localId, { status: "queued", message: null, progress: 0 });
      pump();
    },
    remove: drop,
    abort() {
      for (const controller of controllers.values()) controller.abort();
      items = items.filter((item) => item.status === "refused");
      publish();
    },
    noteLeftOut(names) {
      leftOut = names;
      publish();
    },
    setEvents(next) {
      events = next;
    },
  };
}

const registry = new Map<string, UploadQueue>();
let registrySession = timesSessionWasLeft();

export function queueFor(batchId: string): UploadQueue {
  if (registrySession !== timesSessionWasLeft()) {
    registrySession = timesSessionWasLeft();
    registry.clear();
  }
  let queue = registry.get(batchId);
  if (!queue) {
    queue = createUploadQueue(batchId);
    registry.set(batchId, queue);
  }
  return queue;
}
