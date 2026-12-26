import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import { sendInParts, type InPartsOptions } from "@/lib/api/chunked-upload";
import type { components } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";

import { purchaseRequestKeys } from "./keys";

export type QuoteFile = components["schemas"]["QuoteFileData"];
type QuoteFileList = components["schemas"]["QuoteFileListBody"];
export type QuotePath = { requestId: string; quoteId: string };

const pathOf = ({ requestId, quoteId }: QuotePath) => ({ id: requestId, quote_id: quoteId });

async function fetchQuoteFiles(quote: QuotePath, signal: AbortSignal): Promise<QuoteFileList> {
  const result = await api.GET("/purchase-requests/{id}/quotes/{quote_id}/files", { params: { path: pathOf(quote) }, signal });
  return dataOf(result);
}

export function sendQuoteFile(quote: QuotePath, file: File, options: InPartsOptions): Promise<{ alreadyThere: boolean }> {
  return sendInParts(file, { purpose: "procurement_quote_file", target: { request_id: quote.requestId, quote_id: quote.quoteId } }, options, async (uploadId) => {
    const result = await api.POST("/purchase-requests/{id}/quotes/{quote_id}/files", {
      params: { path: pathOf(quote) },
      body: { upload_id: uploadId, file_name: file.name },
      headers: options.companyId ? { [COMPANY_HEADER]: options.companyId } : undefined,
      signal: options.signal,
    });
    dataOf(result);
    return { alreadyThere: result.response.status === 200 };
  });
}

export async function fetchQuoteFile(
  quote: QuotePath,
  fileId: string,
  { preview = false, signal }: { preview?: boolean; signal?: AbortSignal } = {},
): Promise<{ blob: Blob; fileName: string | null }> {
  const options = { params: { path: { ...pathOf(quote), file_id: fileId } }, parseAs: "blob" as const, signal };
  const result = preview
    ? await api.GET("/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}/preview", options)
    : await api.GET("/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}", options);
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")),
  };
}

export function refreshQuoteFiles(queryClient: QueryClient, { requestId, quoteId }: QuotePath) {
  return queryClient.invalidateQueries({ queryKey: purchaseRequestKeys.quoteFiles(requestId, quoteId) });
}

export async function rereadQuoteFiles(queryClient: QueryClient, quote: QuotePath): Promise<QuoteFile[]> {
  await refreshQuoteFiles(queryClient, quote);
  return queryClient.getQueryData<QuoteFileList>(purchaseRequestKeys.quoteFiles(quote.requestId, quote.quoteId))?.data ?? [];
}

export function useQuoteFiles(quote: QuotePath) {
  return useQuery({
    queryKey: purchaseRequestKeys.quoteFiles(quote.requestId, quote.quoteId),
    queryFn: ({ signal }) => fetchQuoteFiles(quote, signal),
  });
}

export function useRemoveQuoteFile(quote: QuotePath) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (fileId: string) => {
      await api.DELETE("/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}", {
        params: { path: { ...pathOf(quote), file_id: fileId } },
      });
    },
    onSettled: () => refreshQuoteFiles(queryClient, quote),
  });
}
