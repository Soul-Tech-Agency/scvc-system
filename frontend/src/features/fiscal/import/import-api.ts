import { getActiveCompanyId, timesSessionWasLeft } from "@/lib/active-company";
import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  apiErrorFromResponse,
  networkError,
  sessionEndedError,
} from "@/lib/api/api-error";
import { API_BASE_URL, COMPANY_HEADER, createApiClient } from "@/lib/api/client";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { blocksRequestsFrom, isSessionGateClosed, openSessionGate } from "@/lib/session-gate";

import type {
  ImportBatch,
  ImportBatchSummary,
  ImportConfirmItem,
  ImportConfirmResult,
  ImportPage,
  ImportPdfFields,
  ImportRowData,
} from "./api-types";

const IMPORTS = "/invoice-imports";

function currentPathname(): string {
  return typeof window === "undefined" ? "/" : window.location.pathname;
}

function guardSession(): void {
  if (!isSessionGateClosed()) return;
  if (blocksRequestsFrom(currentPathname())) throw sessionEndedError();
  openSessionGate();
}

type Requester = (
  method: string,
  path: string,
  init: { body?: unknown; signal?: AbortSignal; parseAs: "stream" },
) => Promise<{ response: Response }>;

const request = createApiClient(API_BASE_URL).request as unknown as Requester;

export async function send(
  method: string,
  path: string,
  { body, signal }: { body?: unknown; signal?: AbortSignal } = {},
): Promise<Response> {
  const { response } = await request(method, path, { body, signal, parseAs: "stream" });
  return response;
}

export async function json<T>(response: Response): Promise<T> {
  try {
    return (await response.json()) as T;
  } catch {
    throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  }
}

export async function createBatch(): Promise<ImportBatchSummary> {
  const response = await send("POST", IMPORTS, { body: {} });
  return (await json<{ data: ImportBatchSummary }>(response)).data;
}

export async function listOpenBatches(signal?: AbortSignal): Promise<ImportBatchSummary[]> {
  const response = await send("GET", `${IMPORTS}?status=open`, { signal });
  return (await json<ImportPage<ImportBatchSummary[]>>(response)).data;
}

export async function fetchBatch(id: string, signal?: AbortSignal): Promise<ImportBatch> {
  let page = 1;
  let batch: ImportBatch | null = null;
  const files: ImportRowData[] = [];
  for (;;) {
    const response = await send("GET", `${IMPORTS}/${id}?page=${page}`, { signal });
    const body = await json<ImportPage<ImportBatch>>(response);
    batch ??= body.data;
    files.push(...body.data.files);
    const total = body.meta?.total ?? files.length;
    if (body.data.files.length === 0 || files.length >= total) break;
    page += 1;
  }
  return { ...batch, files };
}

export async function discardBatch(id: string): Promise<void> {
  await send("DELETE", `${IMPORTS}/${id}`);
}

export async function discardFile(id: string, fileId: string): Promise<void> {
  await send("DELETE", `${IMPORTS}/${id}/files/${fileId}`);
}

export async function patchFileFields(
  id: string,
  fileId: string,
  fields: ImportPdfFields,
): Promise<ImportRowData> {
  const response = await send("PATCH", `${IMPORTS}/${id}/files/${fileId}`, { body: { fields } });
  return (await json<{ data: ImportRowData }>(response)).data;
}

export async function confirmBatch(
  id: string,
  analysisSha256: string,
  items: ImportConfirmItem[],
): Promise<ImportRowData[]> {
  const response = await send("POST", `${IMPORTS}/${id}/confirm`, {
    body: { analysis_sha256: analysisSha256, items },
  });
  return (await json<ImportConfirmResult>(response)).data.summary;
}

export async function downloadFileContent(
  id: string,
  fileId: string,
  signal?: AbortSignal,
): Promise<Blob> {
  const response = await send("GET", `${IMPORTS}/${id}/files/${fileId}/content`, { signal });
  return response.blob();
}

export async function downloadSummaryCsv(id: string): Promise<{ blob: Blob; fileName: string | null }> {
  const response = await send("GET", `${IMPORTS}/${id}/summary.csv`);
  return { blob: await response.blob(), fileName: response.headers.get("Content-Disposition") };
}

export type UploadResult = { status: number; row: ImportRowData };

export function uploadFile(
  id: string,
  file: File,
  idempotencyKey: string,
  { signal, onProgress }: { signal?: AbortSignal; onProgress?: (fraction: number) => void } = {},
): Promise<UploadResult> {
  return new Promise<UploadResult>((resolve, reject) => {
    if (signal?.aborted) {
      reject(new DOMException("The upload was aborted.", "AbortError"));
      return;
    }
    try {
      guardSession();
    } catch (error) {
      reject(error);
      return;
    }
    const request = new XMLHttpRequest();
    const abort = () => request.abort();
    const timesLeft = timesSessionWasLeft();
    const finish = () => signal?.removeEventListener("abort", abort);
    const signedOut = () => timesLeft !== timesSessionWasLeft();
    request.open("POST", `${API_BASE_URL}${IMPORTS}/${id}/files`);
    request.withCredentials = true;
    request.setRequestHeader("Accept", "application/json");
    request.setRequestHeader("Idempotency-Key", idempotencyKey);
    const company = getActiveCompanyId();
    if (company) request.setRequestHeader(COMPANY_HEADER, company);
    request.upload.onprogress = (event) => {
      if (!onProgress) return;
      const total = event.lengthComputable ? event.total : file.size;
      onProgress(total > 0 ? Math.min(event.loaded / total, 1) : 1);
    };
    request.onload = () => {
      finish();
      if (signedOut()) return;
      const text = typeof request.responseText === "string" ? request.responseText : "";
      if (request.status >= 200 && request.status < 300) {
        try {
          const body = JSON.parse(text) as { data: ImportRowData };
          resolve({ status: request.status, row: body.data });
        } catch {
          reject(new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE }));
        }
        return;
      }
      const response = new Response(text === "" ? null : text, {
        status: request.status,
        headers: { "Content-Type": request.getResponseHeader("Content-Type") ?? "application/json" },
      });
      void apiErrorFromResponse(response).then(reject, () => reject(networkError(UPLOAD_TEXTS.cut)));
    };
    request.onerror = () => {
      finish();
      if (signedOut()) return;
      reject(networkError(UPLOAD_TEXTS.cut));
    };
    request.ontimeout = request.onerror;
    request.onabort = () => {
      finish();
      reject(new DOMException("The upload was aborted.", "AbortError"));
    };
    signal?.addEventListener("abort", abort, { once: true });
    const form = new FormData();
    form.append("file", file, file.name);
    request.send(form);
  });
}

export async function linkInvoice(invoiceId: string, operation: string, operationId: string): Promise<void> {
  await send("PATCH", `/invoices/${invoiceId}`, {
    body: { operation, operation_id: operationId, expected_operation_id: null },
  });
}
