import { getActiveCompanyId } from "@/lib/active-company";
import { digestHex, sha256Hex } from "@/lib/sha256";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import { ApiError, BUSY_CODE, TOO_MANY_REQUESTS_CODE, isApiError, isNetworkError, networkError } from "./api-error";
import { API_BASE_URL, createApiClient, dataOf } from "./client";
import type { StagedTarget, UploadPaths, UploadSession } from "./upload-paths";

export const PART_RETRY_DELAYS_MS: readonly number[] = [1_000, 3_000, 9_000];
export const PARTS_AT_ONCE = 2;
export const PART_TIMEOUT_MS = 60_000;
export const ATTACH_RETRY_DELAY_MS = 5_000;
export const ATTACH_MAX_RETRIES = 3;

export const UPLOAD_BUDGET_CODE = "upload_budget";

export type UploadStatus = "checking" | "sending" | "retrying" | "offline" | "attaching";

export type UploadSnapshot = {
  status: UploadStatus;
  uploadId: string | null;
  sizeBytes: number;
  receivedBytes: number;
  partsReceived: number;
  partsTotal: number;
  expiresAt: string | null;
  resumedFrom: number | null;
  retry: { attempt: number; of: number } | null;
  inUse: boolean;
};

export type UploadOutcome = "interrupted" | "retry" | "restart" | "refused";

export class UploadError extends ApiError {
  readonly outcome: UploadOutcome;
  readonly snapshot: UploadSnapshot;

  constructor(outcome: UploadOutcome, message: string, snapshot: UploadSnapshot, cause: unknown) {
    const from = isApiError(cause) ? cause : null;
    super({
      status: from?.status ?? 0,
      code: from?.code ?? "upload",
      message,
      field: from?.field,
      reason: from?.reason,
      details: from?.details,
    });
    this.name = "UploadError";
    this.outcome = outcome;
    this.snapshot = snapshot;
    this.cause = cause;
  }
}

export function isUploadError(error: unknown): error is UploadError {
  return error instanceof UploadError;
}

export function percentOf(snapshot: Pick<UploadSnapshot, "receivedBytes" | "sizeBytes">): number {
  return snapshot.sizeBytes > 0 ? Math.floor((snapshot.receivedBytes / snapshot.sizeBytes) * 100) : 0;
}

export type InPartsOptions = {
  companyId?: string;
  signal?: AbortSignal;
  onUpload?: (snapshot: UploadSnapshot) => void;
  onProgress?: (progress: { loaded: number; total: number }) => void;
};

const uploadsApi = createApiClient<UploadPaths>(API_BASE_URL);

type Wake = "elapsed" | "online" | "visible";

function abortError(): DOMException {
  return new DOMException("The upload was aborted.", "AbortError");
}

function throwIfAborted(signal: AbortSignal): void {
  if (signal.aborted) throw abortError();
}

function pause(ms: number | null, signal: AbortSignal): Promise<Wake> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(abortError());
      return;
    }
    const finish = (settle: () => void) => {
      if (timer !== null) globalThis.clearTimeout(timer);
      window.removeEventListener("online", online);
      document.removeEventListener("visibilitychange", visible);
      signal.removeEventListener("abort", aborted);
      settle();
    };
    const online = () => finish(() => resolve("online"));
    const visible = () => {
      if (ms !== null && document.visibilityState === "visible") finish(() => resolve("visible"));
    };
    const aborted = () => finish(() => reject(abortError()));
    const timer = ms === null ? null : globalThis.setTimeout(() => finish(() => resolve("elapsed")), ms);
    window.addEventListener("online", online);
    document.addEventListener("visibilitychange", visible);
    signal.addEventListener("abort", aborted, { once: true });
  });
}

function isTransient(error: unknown): boolean {
  if (isNetworkError(error)) return true;
  return isApiError(error) && (error.status >= 500 || error.status === 408 || error.status === 429);
}

function isOffline(error: unknown): boolean {
  return isNetworkError(error) && !navigator.onLine;
}

export async function cancelUpload(uploadId: string, companyId?: string): Promise<void> {
  const company = companyId ?? getActiveCompanyId() ?? "";
  const remove = () =>
    uploadsApi.DELETE("/uploads/{id}", { params: { path: { id: uploadId }, header: { "X-Company-Id": company } } });
  try {
    await remove();
  } catch {
    await remove().catch(() => undefined);
  }
}

class PartsUpload {
  private session: UploadSession | null = null;
  private received = new Set<number>();
  private retries = new Map<string, number>();
  private waitingOnline = 0;
  private attaching = false;
  private inUse = false;
  private resumedFrom: number | null = null;
  private expiresAt: string | null = null;

  constructor(
    private readonly file: Blob,
    private readonly staged: StagedTarget,
    private readonly company: string,
    private readonly signal: AbortSignal,
    private readonly options: InPartsOptions,
  ) {}

  snapshot(): UploadSnapshot {
    const attempts = [...this.retries.values()];
    const status: UploadStatus = this.attaching
      ? "attaching"
      : this.waitingOnline > 0
        ? "offline"
        : attempts.length > 0
          ? "retrying"
          : this.received.size > 0
            ? "sending"
            : "checking";
    return {
      status,
      uploadId: this.session?.id ?? null,
      sizeBytes: this.file.size,
      receivedBytes: [...this.received].reduce((sum, part) => sum + this.partBytes(part), 0),
      partsReceived: this.received.size,
      partsTotal: this.session?.parts_total ?? 0,
      expiresAt: this.received.size > 0 ? this.expiresAt : null,
      resumedFrom: this.resumedFrom,
      retry: status === "retrying" ? { attempt: Math.max(...attempts), of: PART_RETRY_DELAYS_MS.length } : null,
      inUse: this.inUse,
    };
  }

  fail(outcome: UploadOutcome, message: string, cause: unknown): UploadError {
    return new UploadError(outcome, message, this.snapshot(), cause);
  }

  interrupted(cause: unknown): UploadError {
    const snapshot = this.snapshot();
    const message =
      snapshot.partsReceived > 0 ? UPLOAD_TEXTS.interrupted(percentOf(snapshot)) : UPLOAD_TEXTS.interruptedAtStart;
    return new UploadError("interrupted", message, snapshot, cause);
  }

  private emit(): void {
    if (this.signal.aborted) return;
    const snapshot = this.snapshot();
    this.options.onUpload?.(snapshot);
    this.options.onProgress?.({ loaded: snapshot.receivedBytes, total: snapshot.sizeBytes });
  }

  private partBytes(part: number): number {
    if (!this.session) return 0;
    const start = (part - 1) * this.session.part_size;
    return Math.max(0, Math.min(this.session.part_size, this.file.size - start));
  }

  private accept(received: readonly number[], expiresAt: string): void {
    for (const part of received) this.received.add(part);
    this.expiresAt = expiresAt;
  }

  private async persist<T>(key: string, run: () => Promise<T>, transient: (error: unknown) => Promise<boolean> | boolean) {
    let attempt = 0;
    for (;;) {
      throwIfAborted(this.signal);
      try {
        const result = await run();
        this.retries.delete(key);
        return result;
      } catch (error) {
        throwIfAborted(this.signal);
        if (!(await transient(error))) {
          this.retries.delete(key);
          throw error;
        }
        if (isOffline(error)) {
          this.waitingOnline += 1;
          this.emit();
          try {
            await pause(null, this.signal);
          } finally {
            this.waitingOnline -= 1;
          }
          attempt = 0;
          this.retries.delete(key);
          this.emit();
          continue;
        }
        if (attempt >= PART_RETRY_DELAYS_MS.length) {
          this.retries.delete(key);
          throw this.interrupted(error);
        }
        const delay = PART_RETRY_DELAYS_MS[attempt];
        attempt += 1;
        this.retries.set(key, attempt);
        this.emit();
        if ((await pause(delay, this.signal)) === "online") attempt = 0;
      }
    }
  }

  private async open(sha256: string): Promise<UploadSession> {
    try {
      return await this.persist(
        "open",
        async () =>
          dataOf(
            await uploadsApi.POST("/uploads", {
              params: { header: { "X-Company-Id": this.company } },
              body: { ...this.staged, size_bytes: this.file.size, sha256 },
              signal: this.signal,
            }),
          ).data,
        (error) => isTransient(error) && !(isApiError(error) && error.status === 429),
      );
    } catch (error) {
      if (!isApiError(error) || isUploadError(error)) throw error;
      if (error.code === UPLOAD_BUDGET_CODE || error.code === TOO_MANY_REQUESTS_CODE) {
        throw this.fail("retry", error.message, error);
      }
      if (error.status === 422 && (error.field === "size_bytes" || error.field === "file")) {
        throw this.fail("refused", error.message, error);
      }
      throw error;
    }
  }

  private async readPart(part: number): Promise<{ bytes: ArrayBuffer; digest: string }> {
    const size = this.session?.part_size ?? 0;
    const start = (part - 1) * size;
    const slice = this.file.slice(start, start + size);
    const bytes = await slice.arrayBuffer().catch(() => null);
    const digest = bytes === null ? null : await digestHex(bytes);
    if (bytes === null || digest === null) throw this.fail("restart", UPLOAD_TEXTS.corrupt, null);
    return { bytes, digest };
  }

  private async putPart(id: string, part: number, content: { bytes: ArrayBuffer; digest: string }): Promise<void> {
    const request = new AbortController();
    let expired = false;
    const abort = () => request.abort();
    this.signal.addEventListener("abort", abort, { once: true });
    const timer = globalThis.setTimeout(() => {
      expired = true;
      request.abort();
    }, PART_TIMEOUT_MS);
    try {
      const { data } = dataOf(
        await uploadsApi.PUT("/uploads/{id}/parts/{n}", {
          params: { path: { id, n: part }, header: { "X-Company-Id": this.company, "Part-Sha256": content.digest } },
          body: content.bytes,
          bodySerializer: (body) => body,
          headers: { "Content-Type": "application/octet-stream" },
          signal: request.signal,
        }),
      );
      this.accept([part, ...data.received], data.expires_at);
    } catch (error) {
      if (expired && !this.signal.aborted) throw networkError();
      throw error;
    } finally {
      globalThis.clearTimeout(timer);
      this.signal.removeEventListener("abort", abort);
    }
  }

  private async refusedByFirstPart(id: string): Promise<boolean> {
    try {
      const { data } = dataOf(
        await uploadsApi.GET("/uploads/{id}", {
          params: { path: { id }, header: { "X-Company-Id": this.company } },
          signal: this.signal,
        }),
      );
      return data.state === "failed";
    } catch {
      return true;
    }
  }

  private async sendPart(id: string, part: number): Promise<void> {
    const content = await this.readPart(part);
    try {
      await this.persist(
        `part-${part}`,
        () => this.putPart(id, part, content),
        async (error) => {
          if (isTransient(error)) return true;
          if (!isApiError(error) || error.status !== 422) return false;
          return part !== 1 || !(await this.refusedByFirstPart(id));
        },
      );
    } catch (error) {
      if (!isApiError(error) || isUploadError(error)) throw error;
      if (error.status === 410) throw this.fail("restart", UPLOAD_TEXTS.expired, error);
      if (error.status === 404) throw this.fail("restart", UPLOAD_TEXTS.unknown, error);
      if (error.status === 422) throw this.fail("refused", error.message, error);
      if (error.status === 409) {
        await cancelUpload(id, this.company);
        throw this.fail("restart", UPLOAD_TEXTS.conflict, error);
      }
      throw error;
    }
    this.emit();
  }

  async send(): Promise<string> {
    this.attaching = false;
    this.inUse = false;
    this.received = new Set();
    this.emit();
    const sha256 = await sha256Hex(this.file);
    throwIfAborted(this.signal);
    if (sha256 === null) throw this.fail("restart", UPLOAD_TEXTS.corrupt, null);
    const session = await this.open(sha256);
    this.session = session;
    this.accept(session.received, session.expires_at);
    if (session.state === "complete" || session.state === "claimed") return session.id;
    if (this.received.size > 0) this.resumedFrom = percentOf(this.snapshot());
    this.emit();

    if (!this.received.has(1)) await this.sendPart(session.id, 1);
    const missing = Array.from({ length: session.parts_total }, (_, index) => index + 1).filter(
      (part) => !this.received.has(part),
    );
    let next = 0;
    let failed = false;
    const worker = async () => {
      while (!failed && next < missing.length) {
        const part = missing[next];
        next += 1;
        try {
          await this.sendPart(session.id, part);
        } catch (error) {
          failed = true;
          throw error;
        }
      }
    };
    await Promise.all(Array.from({ length: PARTS_AT_ONCE }, worker));
    return session.id;
  }

  async attach<T>(uploadId: string, request: (uploadId: string) => Promise<T>): Promise<T> {
    this.attaching = true;
    this.emit();
    for (let attempt = 0; ; attempt += 1) {
      try {
        return await request(uploadId);
      } catch (error) {
        throwIfAborted(this.signal);
        if (!isApiError(error)) throw error;
        const inUse = error.code === "upload_in_use";
        if (inUse || (error.status === 503 && error.code === BUSY_CODE)) {
          if (attempt >= ATTACH_MAX_RETRIES) {
            throw this.fail("retry", inUse ? UPLOAD_TEXTS.inUse : UPLOAD_TEXTS.busy, error);
          }
          this.inUse = inUse;
          this.emit();
          await pause(ATTACH_RETRY_DELAY_MS, this.signal);
          continue;
        }
        if (isNetworkError(error) || error.status >= 500) throw this.interrupted(error);
        if (error.code === "upload_expired") throw this.fail("restart", UPLOAD_TEXTS.expired, error);
        if (error.code === "upload_corrupt") throw this.fail("restart", UPLOAD_TEXTS.corrupt, error);
        if (error.field === "upload_id") {
          if (error.status === 404) throw this.fail("restart", UPLOAD_TEXTS.unknown, error);
          if (error.status === 422) throw this.fail("refused", UPLOAD_TEXTS.wrongRecord, error);
        }
        throw error;
      }
    }
  }
}

async function withLinkedSignal<T>(outer: AbortSignal | undefined, run: (signal: AbortSignal) => Promise<T>): Promise<T> {
  const controller = new AbortController();
  const abort = () => controller.abort();
  if (outer?.aborted) throw abortError();
  outer?.addEventListener("abort", abort, { once: true });
  try {
    return await run(controller.signal);
  } catch (error) {
    if (outer?.aborted) throw abortError();
    throw error;
  } finally {
    outer?.removeEventListener("abort", abort);
    controller.abort();
  }
}

function startOf(file: Blob, staged: StagedTarget, options: InPartsOptions, signal: AbortSignal): PartsUpload {
  return new PartsUpload(file, staged, options.companyId ?? getActiveCompanyId() ?? "", signal, options);
}

export function uploadInParts(file: Blob, staged: StagedTarget, options: InPartsOptions = {}): Promise<string> {
  return withLinkedSignal(options.signal, (signal) => startOf(file, staged, options, signal).send());
}

export function sendInParts<T>(
  file: Blob,
  staged: StagedTarget,
  options: InPartsOptions,
  request: (uploadId: string) => Promise<T>,
): Promise<T> {
  return withLinkedSignal(options.signal, async (signal) => {
    const upload = startOf(file, staged, options, signal);
    for (let round = 0; ; round += 1) {
      const uploadId = await upload.send();
      try {
        return await upload.attach(uploadId, request);
      } catch (error) {
        if (!isApiError(error) || error.code !== "upload_incomplete") throw error;
        if (round > 0) throw upload.interrupted(error);
      }
    }
  });
}
