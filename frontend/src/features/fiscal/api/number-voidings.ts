import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { fileNameFromDisposition } from "@/lib/files";
import { invoiceKeys, type DownloadedFile } from "@/lib/records/invoices";

export type NumberVoiding = components["schemas"]["NumberVoidingItemData"];
export type VoidingPreview = components["schemas"]["VoidingPreviewData"];
export type VoidNumbersBody = components["schemas"]["VoidNumbersBody"];
export type VoidingPreviewBody = components["schemas"]["VoidingPreviewRequestBody"];
export type NumberVoidingListParams = NonNullable<
  operations["fiscal_number_voiding_list"]["parameters"]["query"]
>;

export const numberVoidingKeys = {
  all: ["number-voidings"] as const,
  list: (params: NumberVoidingListParams) => [...numberVoidingKeys.all, "list", params] as const,
};

export async function downloadVoidingFile({ id }: Pick<NumberVoiding, "id">): Promise<DownloadedFile> {
  const result = await api.GET("/number-voidings/{id}/xml", { params: { path: { id } }, parseAs: "blob" });
  return {
    blob: dataOf(result),
    fileName: fileNameFromDisposition(result.response.headers.get("Content-Disposition")) ?? `inutilizacao-${id}.xml`,
  };
}

export function useNumberVoidings(params: NumberVoidingListParams) {
  return useQuery({
    queryKey: numberVoidingKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/number-voidings", { params: { query: params }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function usePreviewVoiding() {
  return useMutation({
    mutationFn: async (body: VoidingPreviewBody) => dataOf(await api.POST("/number-voidings/preview", { body })).data,
  });
}

export function useVoidNumbers() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: VoidNumbersBody) => dataOf(await api.POST("/number-voidings", { body })).data,
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: numberVoidingKeys.all }),
        queryClient.invalidateQueries({ queryKey: invoiceKeys.all }),
      ]),
  });
}
