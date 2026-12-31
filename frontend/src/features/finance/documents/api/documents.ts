import { companyHeaders, createApiClient, API_BASE_URL, dataOf } from "@/lib/api/client";
import { singleUpload, uploadWithProgress, type UploadOptions, type UploadProgress } from "@/lib/api/upload";
import { fileNameFromDisposition } from "@/lib/files";

import { MAX_DOCUMENTS } from "../lib/labels";
import type { DocumentPaths } from "./paths";
import type {
  CreateDocumentInput,
  DocumentTarget,
  DuplicateCheck,
  FinanceDocument,
  PreviousVersion,
  TitleDocuments,
  UnlinkResult,
  XmlPreview,
} from "./types";

export type { UploadProgress };

const documentsApi = createApiClient<DocumentPaths>(API_BASE_URL);

type Wrapped<T> = { data: T };

type SendOptions = Pick<UploadOptions, "onProgress" | "onUpload" | "signal" | "companyId">;

export async function fetchTitleDocuments(titleId: string, signal?: AbortSignal, companyId?: string): Promise<TitleDocuments> {
  return dataOf(
    await documentsApi.GET("/titles/{id}/documents", { params: { path: { id: titleId } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export async function fetchCardBillPaymentDocuments(
  paymentId: string,
  signal?: AbortSignal,
  companyId?: string,
): Promise<FinanceDocument[]> {
  return dataOf(
    await documentsApi.GET("/documents", {
      params: { query: { card_bill_payment_id: paymentId, per_page: MAX_DOCUMENTS } },
      signal,
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function checkDuplicates(
  query: { sha256?: string; access_key?: string; transaction_id?: string },
  signal?: AbortSignal,
  companyId?: string,
): Promise<DuplicateCheck> {
  return dataOf(await documentsApi.GET("/documents/duplicates", { params: { query }, signal, headers: companyHeaders(companyId) }));
}

export async function previewXml(file: File, signal?: AbortSignal, companyId?: string): Promise<XmlPreview> {
  const body = await singleUpload(
    uploadWithProgress<XmlPreview | Wrapped<XmlPreview>>("/documents/xml-preview", file, {
      signal,
      companyId,
      fileName: file.name,
    }),
  );
  return "data" in body ? body.data : body;
}

export async function updateDocumentFields(
  id: string,
  input: { version: number; fields: Record<string, string | number | null> },
  companyId?: string,
): Promise<FinanceDocument> {
  const body = { version: input.version, ...input.fields };
  return dataOf(await documentsApi.PATCH("/documents/{id}", { params: { path: { id } }, body, headers: companyHeaders(companyId) })).data;
}

export async function linkDocument(id: string, links: DocumentTarget[], companyId?: string): Promise<FinanceDocument> {
  return dataOf(
    await documentsApi.POST("/documents/{id}/links", {
      params: { path: { id } },
      body: { links },
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export async function unlinkDocument(id: string, linkId: string): Promise<UnlinkResult> {
  return dataOf(
    await documentsApi.DELETE("/documents/{id}/links/{link_id}", { params: { path: { id, link_id: linkId } } }),
  ).data;
}

export type DownloadedFile = { blob: Blob; fileName: string | null };

export async function fetchDocumentFile(
  id: string,
  { preview = false, version = null, signal }: { preview?: boolean; version?: number | null; signal?: AbortSignal } = {},
): Promise<DownloadedFile> {
  const options = { parseAs: "blob" as const, signal };
  const result =
    version !== null
      ? await documentsApi.GET("/documents/{id}/versions/{number}/file", { params: { path: { id, number: version } }, ...options })
      : preview
        ? await documentsApi.GET("/documents/{id}/preview", { params: { path: { id } }, ...options })
        : await documentsApi.GET("/documents/{id}/file", { params: { path: { id } }, ...options });
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export async function fetchPreviousVersions(id: string, signal?: AbortSignal): Promise<PreviousVersion[]> {
  return dataOf(await documentsApi.GET("/documents/{id}/versions", { params: { path: { id } }, signal })).data;
}

export function createFormParts(input: Omit<CreateDocumentInput, "idempotencyKey" | "file">): [string, string][] {
  const parts: [string, string][] = [["type", input.type]];
  for (const [name, value] of Object.entries(input.fields)) {
    if (value !== "") parts.push([name, String(value)]);
  }
  parts.push(["links", JSON.stringify(input.links)]);
  if (input.capturedAt) parts.push(["captured_at", input.capturedAt]);
  if (input.confirmDuplicate) parts.push(["confirm_duplicate", "true"]);
  if (input.confirmUnverifiedSignature) parts.push(["confirm_unverified_signature", "true"]);
  if (input.linkExisting) parts.push(["link_existing", "true"]);
  if (input.upgradeExisting) parts.push(["upgrade_existing", "true"]);
  if (input.refund) parts.push(["refund", "true"]);
  return parts;
}

export async function createDocument(input: CreateDocumentInput, options: SendOptions = {}): Promise<FinanceDocument> {
  const { idempotencyKey, file, ...rest } = input;
  const body = await uploadWithProgress<Wrapped<FinanceDocument>>("/documents", file, {
    ...options,
    fileName: file.name,
    parts: createFormParts(rest),
    headers: { "Idempotency-Key": idempotencyKey },
    staged: { purpose: "finance_document", target: { links: rest.links, type: rest.type, ...(rest.refund ? { refund: true } : {}) } },
  });
  return body.data;
}

export async function replaceDocument(
  id: string,
  input: { file: File; capturedAt?: string | null; idempotencyKey: string },
  options: SendOptions = {},
): Promise<FinanceDocument> {
  const body = await uploadWithProgress<Wrapped<FinanceDocument>>(`/documents/${id}/replace`, input.file, {
    ...options,
    fileName: input.file.name,
    parts: input.capturedAt ? [["captured_at", input.capturedAt]] : [],
    headers: { "Idempotency-Key": input.idempotencyKey },
    staged: { purpose: "finance_document_replace", target: { document_id: id } },
  });
  return body.data;
}
