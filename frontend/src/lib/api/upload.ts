import { getActiveCompanyId, timesSessionWasLeft } from "@/lib/active-company";
import { neutralFileName } from "@/lib/media";
import {
  blocksRequestsFrom,
  isSessionGateClosed,
  openSessionGate,
} from "@/lib/session-gate";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import {
  INTERNAL_ERROR_MESSAGE,
  ApiError,
  apiErrorFromResponse,
  isNetworkError,
  networkError,
  sessionEndedError,
} from "./api-error";
import { sendInParts, type UploadSnapshot } from "./chunked-upload";
import { COMPANY_HEADER, apiUrl } from "./client";
import type { StagedTarget } from "./upload-paths";
import { isReleased } from "./upload-release";

export const UPLOAD_FIELD = "file";

const RESERVED_HEADERS: ReadonlySet<string> = new Set(["accept", COMPANY_HEADER.toLowerCase()]);

export type UploadProgress = { loaded: number; total: number };

export type UploadOptions = {
  method?: "POST" | "PUT";
  onProgress?: (progress: UploadProgress) => void;
  signal?: AbortSignal;
  companyId?: string;
  field?: string;
  fileName?: string;
  parts?: readonly (readonly [string, string])[];
  headers?: Readonly<Record<string, string>>;
  staged?: StagedTarget;
  onUpload?: (snapshot: UploadSnapshot) => void;
  onStored?: (status: number) => void;
};

export async function singleUpload<T>(sent: Promise<T>): Promise<T> {
  try {
    return await sent;
  } catch (error) {
    throw isNetworkError(error) ? networkError(UPLOAD_TEXTS.cut) : error;
  }
}

function abortError(): DOMException {
  return new DOMException("The upload was aborted.", "AbortError");
}

function currentPathname(): string {
  return typeof window === "undefined" ? "/" : window.location.pathname;
}

function parseBody(text: string): unknown {
  if (text === "") return null;
  try {
    return JSON.parse(text);
  } catch {
    throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  }
}

export function uploadWithProgress<T = unknown>(path: string, file: Blob, options: UploadOptions = {}): Promise<T> {
  const { staged, onUpload, onProgress, signal, companyId, field = UPLOAD_FIELD, fileName, ...request } = options;
  const name = fileName ?? neutralFileName(file.type);
  if (!staged || !isReleased(staged.purpose)) {
    const sent = postMultipart<T>(path, (body) => body.append(field, file, name), file.size, {
      ...request,
      onProgress,
      signal,
      companyId,
    });
    return staged ? singleUpload(sent) : sent;
  }
  const company = companyId ?? getActiveCompanyId() ?? undefined;
  return sendInParts(file, staged, { onUpload, onProgress, signal, companyId: company }, (uploadId) =>
    postMultipart<T>(
      path,
      (body) => {
        body.append("upload_id", uploadId);
        body.append("file_name", name);
      },
      file.size,
      { ...request, signal, companyId: company },
    ),
  );
}

type MultipartOptions = Pick<UploadOptions, "method" | "onProgress" | "onStored" | "signal" | "companyId" | "parts" | "headers">;

function postMultipart<T>(
  path: string,
  appendFile: (body: FormData) => void,
  size: number,
  { method = "POST", onProgress, onStored, signal, companyId, parts = [], headers = {} }: MultipartOptions,
): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    if (signal?.aborted) {
      reject(abortError());
      return;
    }
    if (isSessionGateClosed()) {
      if (blocksRequestsFrom(currentPathname())) {
        reject(sessionEndedError());
        return;
      }
      openSessionGate();
    }

    const request = new XMLHttpRequest();
    const abort = () => request.abort();

    const timesLeft = timesSessionWasLeft();
    const finish = () => signal?.removeEventListener("abort", abort);
    const signedOut = () => timesLeft !== timesSessionWasLeft();

    request.open(method, apiUrl(path));
    request.withCredentials = true;
    request.setRequestHeader("Accept", "application/json");
    const company = companyId ?? getActiveCompanyId();
    if (company) request.setRequestHeader(COMPANY_HEADER, company);
    for (const [name, value] of Object.entries(headers)) {
      if (!RESERVED_HEADERS.has(name.toLowerCase())) request.setRequestHeader(name, value);
    }

    request.upload.onprogress = (event) => {
      if (!onProgress) return;
      const total = event.lengthComputable ? event.total : size;
      onProgress({ loaded: Math.min(event.loaded, total), total });
    };

    request.onload = () => {
      finish();
      if (signedOut()) return;
      const text = typeof request.responseText === "string" ? request.responseText : "";
      if (request.status >= 200 && request.status < 300) {
        try {
          const stored = parseBody(text) as T;
          onStored?.(request.status);
          resolve(stored);
        } catch (error) {
          reject(error);
        }
        return;
      }
      const response = new Response(text === "" ? null : text, {
        status: request.status,
        headers: { "Content-Type": request.getResponseHeader("Content-Type") ?? "application/json" },
      });
      void apiErrorFromResponse(response).then(reject, () => reject(networkError()));
    };
    request.onerror = () => {
      finish();
      if (signedOut()) return;
      reject(networkError());
    };
    request.ontimeout = () => {
      finish();
      if (signedOut()) return;
      reject(networkError());
    };
    request.onabort = () => {
      finish();
      reject(abortError());
    };

    signal?.addEventListener("abort", abort, { once: true });

    const body = new FormData();
    for (const [name, value] of parts) body.append(name, value);
    appendFile(body);
    request.send(body);
  });
}
