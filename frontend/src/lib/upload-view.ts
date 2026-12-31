import { BUSY_CODE, TOO_MANY_REQUESTS_CODE } from "@/lib/api/api-error";
import {
  UPLOAD_BUDGET_CODE,
  percentOf,
  type UploadError,
  type UploadSnapshot,
  type UploadStatus,
} from "@/lib/api/chunked-upload";
import { formatDeadline } from "@/lib/formatters";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

export const TOO_MANY_OPENS_WAIT_MS = 60_000;

export type UploadRowStatus =
  | UploadStatus
  | "preparing"
  | "waiting"
  | "interrupted"
  | "done"
  | "failed"
  | "refused"
  | "canceling";

export type UploadView = Omit<UploadSnapshot, "status"> & {
  status: UploadRowStatus;
  message: string | null;
  hint: string | null;
  action: "retry" | "restart" | null;
  retryFrom: number | null;
};

export function plainView(status: UploadRowStatus, sizeBytes: number, message: string | null = null): UploadView {
  return {
    status,
    uploadId: null,
    sizeBytes,
    receivedBytes: 0,
    partsReceived: 0,
    partsTotal: 0,
    expiresAt: null,
    resumedFrom: null,
    retry: null,
    inUse: false,
    message,
    hint: null,
    action: null,
    retryFrom: null,
  };
}

export function viewOf(snapshot: UploadSnapshot): UploadView {
  return {
    ...snapshot,
    message: snapshot.inUse ? UPLOAD_TEXTS.inUse : null,
    hint: null,
    action: null,
    retryFrom: null,
  };
}

function interruptedHint(error: UploadError): string | null {
  const { partsReceived, partsTotal, expiresAt } = error.snapshot;
  if (partsReceived === 0) return null;
  if (error.code === BUSY_CODE) return UPLOAD_TEXTS.busy;
  return partsTotal > 1 && expiresAt ? UPLOAD_TEXTS.interruptedBody(formatDeadline(expiresAt)) : null;
}

export function viewOfError(error: UploadError, now: number = Date.now()): UploadView {
  const base = { ...viewOf(error.snapshot), message: error.message, retry: null };
  switch (error.outcome) {
    case "interrupted":
      return { ...base, status: "interrupted", action: "retry", hint: interruptedHint(error) };
    case "restart":
      return { ...base, status: "failed", action: "restart" };
    case "retry":
      return {
        ...base,
        status: "failed",
        action: "retry",
        hint: error.code === UPLOAD_BUDGET_CODE ? UPLOAD_TEXTS.budgetHint : null,
        retryFrom: error.code === TOO_MANY_REQUESTS_CODE ? now + TOO_MANY_OPENS_WAIT_MS : null,
      };
    case "refused":
      return { ...base, status: error.field === "upload_id" ? "failed" : "refused" };
  }
}

export function isOverBudget(view: UploadView): boolean {
  return view.hint === UPLOAD_TEXTS.budgetHint;
}

export function failedView(sizeBytes: number, message: string, canRetry: boolean): UploadView {
  return { ...plainView("failed", sizeBytes, message), action: canRetry ? "retry" : null };
}

export function viewPercent(view: UploadView): number {
  return percentOf(view);
}

export function keptUntil(view: UploadView): string | null {
  return view.partsReceived > 0 && view.partsTotal > 1 && view.expiresAt ? formatDeadline(view.expiresAt) : null;
}

export function againView(view: UploadView): UploadView {
  if (view.action === "restart") return plainView("waiting", view.sizeBytes);
  return { ...view, status: "waiting", message: null, hint: null, action: null, retryFrom: null, retry: null, inUse: false };
}

export function cancelingView(view: UploadView): UploadView {
  return { ...againView({ ...view, action: null }), status: "canceling" };
}

export function isResumable(view: UploadView | null): boolean {
  return view !== null && (view.status === "interrupted" || (view.action === "retry" && view.uploadId !== null));
}

export function mayBeStored(view: UploadView | null): boolean {
  return view !== null && view.partsTotal > 0 && view.partsReceived >= view.partsTotal;
}

export function holdsRoom(view: UploadView | null): boolean {
  if (!view) return false;
  if (view.status === "waiting") return view.uploadId !== null;
  return isMoving(view) || view.status === "interrupted";
}

export function openSizes(uploads: readonly { key: number; view: UploadView | null }[], except: number): number[] {
  return uploads.flatMap(({ key, view }) => (key !== except && view && holdsRoom(view) ? [view.sizeBytes] : []));
}

const MOVING: ReadonlySet<UploadRowStatus> = new Set<UploadRowStatus>([
  "waiting",
  "checking",
  "sending",
  "retrying",
  "offline",
  "attaching",
  "canceling",
]);

export function isMoving(view: Pick<UploadView, "status">): boolean {
  return MOVING.has(view.status);
}

export const UPLOAD_ROOM_BYTES = 100 * 1_024 * 1_024;

export function hasRoom(openSizes: readonly number[], size: number): boolean {
  return openSizes.reduce((sum, each) => sum + each, 0) + size <= UPLOAD_ROOM_BYTES;
}
