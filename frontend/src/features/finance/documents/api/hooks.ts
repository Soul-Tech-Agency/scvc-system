import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { settlementKeys, titleKeys } from "@/features/finance/api/keys";

import { fetchTitleDocuments, linkDocument, unlinkDocument, updateDocumentFields } from "./documents";
import { documentKeys } from "./keys";
import type { DocumentTarget } from "./types";

export function useTitleDocuments(titleId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: documentKeys.ofTitle(titleId),
    queryFn: ({ signal }) => fetchTitleDocuments(titleId, signal),
    enabled,
  });
}

export function refreshAfterDocumentChange(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: documentKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: settlementKeys.all }),
  ]);
}

export function useUnlinkDocument() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, linkId }: { id: string; linkId: string }) => unlinkDocument(id, linkId),
    onSuccess: () => refreshAfterDocumentChange(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useLinkDocument() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, links, companyId }: { id: string; links: DocumentTarget[]; companyId?: string }) =>
      linkDocument(id, links, companyId),
    onSuccess: () => refreshAfterDocumentChange(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateDocumentFields() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      id,
      version,
      fields,
      companyId,
    }: {
      id: string;
      version: number;
      fields: Record<string, string | number | null>;
      companyId?: string;
    }) => updateDocumentFields(id, { version, fields }, companyId),
    onSuccess: () => refreshAfterDocumentChange(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
