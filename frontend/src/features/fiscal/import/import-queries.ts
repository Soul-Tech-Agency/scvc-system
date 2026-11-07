import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import type { ImportBatch, ImportBatchSummary, ImportPdfFields, ImportRowData } from "./api-types";
import {
  confirmBatch,
  createBatch,
  discardBatch,
  discardFile,
  fetchBatch,
  listOpenBatches,
  patchFileFields,
} from "./import-api";
import type { ImportConfirmItem } from "./api-types";
import { hasRowInFlight } from "./row-model";

export const POLL_MS = 3_000;

export const importKeys = {
  all: ["invoice-imports"] as const,
  open: () => [...importKeys.all, "open"] as const,
  batch: (id: string) => [...importKeys.all, "batch", id] as const,
};

export function useOpenBatches(enabled: boolean) {
  return useQuery({
    queryKey: importKeys.open(),
    queryFn: ({ signal }) => listOpenBatches(signal),
    enabled,
  });
}

export function useBatch(id: string, { polling }: { polling: boolean }) {
  return useQuery({
    queryKey: importKeys.batch(id),
    queryFn: ({ signal }) => fetchBatch(id, signal),
    refetchInterval: (query) => {
      const batch = query.state.data;
      if (!batch) return false;
      const waiting = batch.status === "confirming" || hasRowInFlight(batch.files);
      return waiting || polling ? POLL_MS : false;
    },
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
  });
}

export function useCreateBatch() {
  return useMutation({ mutationFn: createBatch });
}

export function replaceRow(queryClient: QueryClient, id: string, row: ImportRowData): void {
  queryClient.setQueryData<ImportBatch>(importKeys.batch(id), (batch) => {
    if (!batch) return batch;
    const exists = batch.files.some((file) => file.id === row.id);
    const files = exists ? batch.files.map((file) => (file.id === row.id ? row : file)) : [...batch.files, row];
    return { ...batch, files };
  });
}

export function removeRow(queryClient: QueryClient, id: string, fileId: string): void {
  queryClient.setQueryData<ImportBatch>(importKeys.batch(id), (batch) =>
    batch
      ? { ...batch, files: batch.files.filter((file) => file.id !== fileId && file.parent_file_id !== fileId) }
      : batch,
  );
}

export function usePatchFile(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ fileId, fields }: { fileId: string; fields: ImportPdfFields }) =>
      patchFileFields(id, fileId, fields),
    onSuccess: (row) => replaceRow(queryClient, id, row),
    onSettled: () => queryClient.invalidateQueries({ queryKey: importKeys.batch(id) }),
  });
}

export function useDiscardFile(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (fileId: string) => discardFile(id, fileId),
    onSuccess: (_, fileId) => removeRow(queryClient, id, fileId),
    onSettled: () => queryClient.invalidateQueries({ queryKey: importKeys.batch(id) }),
  });
}

export function useDiscardBatch() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: discardBatch,
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: importKeys.batch(id) });
      return queryClient.invalidateQueries({ queryKey: importKeys.open() });
    },
  });
}

export function useConfirmBatch(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ sha, items }: { sha: string; items: ImportConfirmItem[] }) => confirmBatch(id, sha, items),
    onSettled: () => queryClient.invalidateQueries({ queryKey: importKeys.batch(id) }),
  });
}

export function batchLabel(batch: ImportBatchSummary): number {
  return batch.counts.total;
}
