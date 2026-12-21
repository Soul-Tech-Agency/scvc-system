import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";
import { fileNameFromDisposition } from "@/lib/files";

import { formsApi, unwrap, unwrapPage } from "./client";
import { formsKeys } from "./keys";
import type {
  ContractPick,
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

export type PdfFile = { blob: Blob; fileName: string | null };

export async function fetchDocumentPreview(definition: DocumentDefinition, signal?: AbortSignal): Promise<DocumentBuilderPreview> {
  return unwrap(await formsApi.POST("/printable-forms/templates/document-preview", { body: { definition }, signal }));
}

export async function fetchIssuePreview(
  templateId: string,
  body: IssuePreviewBody,
  signal?: AbortSignal,
): Promise<DocumentIssuePreview> {
  return unwrap(
    await formsApi.POST("/printable-forms/templates/{id}/issue-preview", {
      params: { path: { id: templateId } },
      body,
      signal,
    }),
  );
}

export async function fetchContractPicks(
  templateId: string,
  search: string,
  page = 1,
  signal?: AbortSignal,
): Promise<Page<ContractPick>> {
  return unwrapPage(
    await formsApi.GET("/printable-forms/templates/{id}/contracts", {
      params: { path: { id: templateId }, query: { ...(search ? { search } : {}), page } },
      signal,
    }),
  );
}

export async function issueDocument(body: IssueBody): Promise<IssuedForm> {
  return unwrap(await formsApi.POST("/printable-forms/issued", { body }));
}

export async function fetchIssuedForms(query: IssuedListQuery, signal?: AbortSignal): Promise<Page<IssuedFormRow>> {
  return unwrapPage(await formsApi.GET("/printable-forms/issued", { params: { query }, signal }));
}

export async function fetchIssuedForm(id: string, signal?: AbortSignal): Promise<IssuedForm> {
  return unwrap(await formsApi.GET("/printable-forms/issued/{id}", { params: { path: { id } }, signal }));
}

export async function fetchIssuedPdf(id: string): Promise<PdfFile> {
  const result = await formsApi.GET("/printable-forms/issued/{id}/pdf", { params: { path: { id } }, parseAs: "blob" });
  const blob = dataOf(result) as unknown as Blob;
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

export function useIssueDocument() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: issueDocument,
    onSuccess: (form) => {
      queryClient.setQueryData(formsKeys.issuedForm(form.id), form);
      void queryClient.invalidateQueries({ queryKey: formsKeys.issuedLists() });
      return queryClient.invalidateQueries({ queryKey: formsKeys.templateLists() });
    },
  });
}
