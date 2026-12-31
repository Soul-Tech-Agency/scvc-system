import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, INTERNAL_ERROR_MESSAGE, isApiError } from "@/lib/api/api-error";
import { companyHeaders, dataOf } from "@/lib/api/client";
import { refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";

import { body, formsApi, page, wire, type WireObject } from "./client";
import { formsKeys } from "./keys";
import type {
  ContractPick,
  DocumentValues,
  DocumentBuilderPreview,
  DocumentDefinition,
  DocumentIssuePreview,
  IssueBody,
  IssuePreviewBody,
  IssuedForm,
  IssuedFormRow,
  IssuedListQuery,
  Page,
} from "./types";

export const ISSUED_PAGE_SIZE = 20;
export const ISSUE_DOCUMENT_PATH = "/printable-forms/issued";

import type { PdfFile } from "@/lib/use-pdf-file";

export type { PdfFile };

export async function fetchDocumentPreview(definition: DocumentDefinition, signal?: AbortSignal): Promise<DocumentBuilderPreview> {
  return body(await formsApi.POST("/printable-forms/templates/document-preview", { body: { definition: wire<WireObject>(definition) }, signal }));
}

export async function fetchIssuePreview(
  templateId: string,
  preview: IssuePreviewBody,
  signal?: AbortSignal,
): Promise<DocumentIssuePreview> {
  return body(
    await formsApi.POST("/printable-forms/templates/{id}/issue-preview", {
      params: { path: { id: templateId } },
      body: { ...preview, free_values: wire<WireObject>(preview.free_values) },
      signal,
    }),
  );
}

type ContractPickWire = components["schemas"]["ContractPickData"];
type IssuedRowWire = components["schemas"]["IssuedFormRowData"];

function contractPick(pick: ContractPickWire): ContractPick {
  const { closed, ...rest } = pick;
  return { ...rest, status: closed ? "closed" : "open" };
}

type IssuedFormWire = components["schemas"]["IssuedFormData"];

function issuedRow(row: IssuedRowWire): IssuedFormRow {
  return { ...row };
}

function issuedForm(form: IssuedFormWire): IssuedForm {
  return { ...issuedRow(form), file_size: form.file_size, document_values: wire<DocumentValues | null>(form.document_values) };
}

export async function fetchContractPicks(
  templateId: string,
  search: string,
  pageNumber = 1,
  signal?: AbortSignal,
): Promise<Page<ContractPick>> {
  const picks = page<ContractPickWire>(
    await formsApi.GET("/printable-forms/templates/{id}/contracts", {
      params: { path: { id: templateId }, query: { ...(search ? { search } : {}), page: pageNumber } },
      signal,
    }),
  );
  return { ...picks, items: picks.items.map(contractPick) };
}

export function useIsContractByValue(id: string | null, { enabled }: { enabled: boolean }): boolean {
  const contract = useQuery({
    queryKey: formsKeys.contract(id ?? ""),
    queryFn: async ({ signal }) => dataOf(await formsApi.GET("/contracts/{id}", { params: { path: { id: id ?? "" } }, signal })).data,
    enabled: enabled && id !== null,
  });
  return contract.data?.quantity === null;
}

type IssueRequest = Omit<IssueBody, "request_id" | "template_id"> & { answerLost: boolean };

export async function fetchIssuedForms(query: IssuedListQuery, signal?: AbortSignal): Promise<Page<IssuedFormRow>> {
  const rows = page<IssuedRowWire>(await formsApi.GET("/printable-forms/issued", { params: { query }, signal }));
  return { ...rows, items: rows.items.map(issuedRow) };
}

export async function fetchIssuedForm(id: string, signal?: AbortSignal): Promise<IssuedForm> {
  return issuedForm(body(await formsApi.GET("/printable-forms/issued/{id}", { params: { path: { id } }, signal })));
}

export async function fetchIssuedPdf(id: string): Promise<PdfFile> {
  const result = await formsApi.GET("/printable-forms/issued/{id}/pdf", { params: { path: { id } }, parseAs: "blob" });
  const type = (result.response.headers.get("Content-Type") ?? "").split(";")[0].trim().toLowerCase();
  if (type !== "application/pdf") {
    throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  }
  const bytes = dataOf(result) as unknown as Blob;
  const blob = new Blob([bytes], { type: "application/pdf" });
  return { blob, fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")) };
}

export function useIssuedForms(query: IssuedListQuery) {
  return useQuery({
    queryKey: formsKeys.issuedList(query),
    queryFn: ({ signal }) => fetchIssuedForms(query, signal),
    placeholderData: keepPreviousData,
  });
}

export function useIssuedForm(id: string) {
  return useQuery({ queryKey: formsKeys.issuedForm(id), queryFn: ({ signal }) => fetchIssuedForm(id, signal) });
}

export function useIssueDocument(templateId: string) {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(ISSUE_DOCUMENT_PATH, templateId);
  return useMutation({
    mutationFn: ({ answerLost, ...issue }: IssueRequest) =>
      send(async (key) => {
        const result = await formsApi
          .POST(ISSUE_DOCUMENT_PATH, {
            body: { ...issue, request_id: key, template_id: templateId, free_values: wire<WireObject>(issue.free_values) },
            headers: companyHeaders(companyId),
          })
          .catch((error: unknown) => {
            if (!isApiError(error) || error.code !== "render_busy") throw error;
            throw new ApiError({ status: 422, code: error.code, message: error.message });
          });
        return refuseUnexpectedRepeat({ form: issuedForm(body(result)), alreadySaved: result.response.status === 200 }, answerLost);
      }),
    onSuccess: ({ form }) => {
      queryClient.setQueryData(formsKeys.issuedForm(form.id), form);
      void queryClient.invalidateQueries({ queryKey: formsKeys.issuedLists() });
      return queryClient.invalidateQueries({ queryKey: formsKeys.templateLists() });
    },
  });
}
