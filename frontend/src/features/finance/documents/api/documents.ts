import { getActiveCompanyId } from "@/lib/active-company";
import { networkError } from "@/lib/api/api-error";
import { COMPANY_HEADER, apiUrl } from "@/lib/api/client";
import { fileNameFromDisposition } from "@/lib/files";

import { documentErrorFrom, guardSession, rawRequest, requestJson } from "./request";
import type {
  CreateDocumentInput,
  DocumentTarget,
  DuplicateCheck,
  FinanceDocument,
  TitleDocuments,
  UnlinkResult,
  XmlPreview,
} from "./types";

export type UploadProgress = { loaded: number; total: number };

type Wrapped<T> = { data: T };

export async function fetchTitleDocuments(titleId: string, signal?: AbortSignal): Promise<TitleDocuments> {
  return (await requestJson<Wrapped<TitleDocuments>>("GET", `/titles/${titleId}/documents`, { signal })).data;
}

export async function searchDocuments(
  params: { q?: string; title_id?: string; settlement_id?: string; type?: string; page?: number },
  signal?: AbortSignal,
): Promise<FinanceDocument[]> {
  return (await requestJson<Wrapped<FinanceDocument[]>>("GET", "/documents", { query: params, signal })).data;
}

export async function checkDuplicates(
  params: { sha256?: string; access_key?: string; transaction_id?: string },
  signal?: AbortSignal,
): Promise<DuplicateCheck> {
  return requestJson<DuplicateCheck>("GET", "/documents/duplicates", { query: params, signal });
}

export async function previewXml(file: Blob, signal?: AbortSignal): Promise<XmlPreview> {
  const form = new FormData();
  form.append("file", file, (file as File).name ?? "nota.xml");
  const body = await requestJson<XmlPreview | Wrapped<XmlPreview>>("POST", "/documents/xml-preview", { form, signal });
  return "data" in body ? body.data : body;
}

export async function updateDocumentFields(
  id: string,
  input: { version: number; fields: Record<string, string | number | null> },
): Promise<FinanceDocument> {
  const json = { version: input.version, ...input.fields };
  return (await requestJson<Wrapped<FinanceDocument>>("PATCH", `/documents/${id}`, { json })).data;
}

export async function linkDocument(id: string, links: DocumentTarget[]): Promise<FinanceDocument> {
  return (await requestJson<Wrapped<FinanceDocument>>("POST", `/documents/${id}/links`, { json: { links } })).data;
}

export async function unlinkDocument(id: string, linkId: string): Promise<UnlinkResult> {
  const body = await requestJson<UnlinkResult | Wrapped<UnlinkResult>>("DELETE", `/documents/${id}/links/${linkId}`);
  return "data" in body ? body.data : body;
}

export type DownloadedFile = { blob: Blob; fileName: string | null; contentType: string };

export async function fetchDocumentFile(
  id: string,
  { preview = false, version = null, signal }: { preview?: boolean; version?: number | null; signal?: AbortSignal } = {},
): Promise<DownloadedFile> {
  const path =
    version !== null ? `/documents/${id}/versions/${version}/file` : `/documents/${id}/${preview ? "preview" : "file"}`;
  const response = await rawRequest("GET", path, { signal });
  return {
    blob: await response.blob(),
    fileName: fileNameFromDisposition(response.headers.get("Content-Disposition")),
    contentType: response.headers.get("Content-Type") ?? "",
  };
}

export async function fetchPreviousVersions(
  id: string,
  signal?: AbortSignal,
): Promise<{ number: number; file_name: string; original_name: string | null; size_bytes: number; superseded_at: string; superseded_by: { name: string } | null }[]> {
  return (await requestJson<Wrapped<never[]>>("GET", `/documents/${id}/versions`, { signal })).data;
}

function appendFields(form: FormData, fields: Record<string, string | number>): void {
  for (const [name, value] of Object.entries(fields)) {
    if (value !== "") form.append(name, String(value));
  }
}

export function buildCreateForm(input: Omit<CreateDocumentInput, "idempotencyKey">, fileName?: string): FormData {
  const form = new FormData();
  form.append("type", input.type);
  appendFields(form, input.fields);
  form.append("links", JSON.stringify(input.links));
  if (input.capturedAt) form.append("captured_at", input.capturedAt);
  if (input.confirmDuplicate) form.append("confirm_duplicate", "true");
  if (input.confirmUnverifiedSignature) form.append("confirm_unverified_signature", "true");
  if (input.linkExisting) form.append("link_existing", "true");
  if (input.upgradeExisting) form.append("upgrade_existing", "true");
  form.append("file", input.file, fileName ?? input.file.name);
  return form;
}

type SendOptions = { onProgress?: (progress: UploadProgress) => void; signal?: AbortSignal };

function abortError(): DOMException {
  return new DOMException("The upload was aborted.", "AbortError");
}

/** multipart with the real file name (it becomes `original_name`), an Idempotency-Key and progress. */
export function sendMultipart<T>(
  method: "POST",
  path: string,
  form: FormData,
  idempotencyKey: string,
  { onProgress, signal }: SendOptions = {},
): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    if (signal?.aborted) {
      reject(abortError());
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
    const finish = () => signal?.removeEventListener("abort", abort);
    request.open(method, apiUrl(path));
    request.withCredentials = true;
    request.setRequestHeader("Accept", "application/json");
    request.setRequestHeader("Idempotency-Key", idempotencyKey);
    const company = getActiveCompanyId();
    if (company) request.setRequestHeader(COMPANY_HEADER, company);
    request.upload.onprogress = (event) => {
      if (!onProgress || !event.lengthComputable) return;
      onProgress({ loaded: Math.min(event.loaded, event.total), total: event.total });
    };
    request.onload = () => {
      finish();
      const text = typeof request.responseText === "string" ? request.responseText : "";
      if (request.status >= 200 && request.status < 300) {
        try {
          const body = JSON.parse(text) as T | Wrapped<T>;
          resolve((body && typeof body === "object" && "data" in body ? body.data : body) as T);
        } catch {
          reject(networkError());
        }
        return;
      }
      const response = new Response(text === "" ? null : text, {
        status: request.status,
        headers: { "Content-Type": request.getResponseHeader("Content-Type") ?? "application/json" },
      });
      void documentErrorFrom(response).then(reject, () => reject(networkError()));
    };
    request.onerror = () => {
      finish();
      reject(networkError());
    };
    request.ontimeout = request.onerror;
    request.onabort = () => {
      finish();
      reject(abortError());
    };
    signal?.addEventListener("abort", abort, { once: true });
    request.send(form);
  });
}

export function createDocument(input: CreateDocumentInput, options: SendOptions = {}): Promise<FinanceDocument> {
  const { idempotencyKey, ...rest } = input;
  return sendMultipart<FinanceDocument>("POST", "/documents", buildCreateForm(rest), idempotencyKey, options);
}

export function replaceDocument(
  id: string,
  input: { file: File; capturedAt?: string | null; idempotencyKey: string; fields?: Record<string, string | number> },
  options: SendOptions = {},
): Promise<FinanceDocument> {
  const form = new FormData();
  if (input.capturedAt) form.append("captured_at", input.capturedAt);
  form.append("file", input.file, input.file.name);
  return sendMultipart<FinanceDocument>("POST", `/documents/${id}/replace`, form, input.idempotencyKey, options);
}
