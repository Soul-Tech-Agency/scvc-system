import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { dryingKeys, shiftKeys, type ShiftListParams } from "./keys";

export type ShiftSummary = components["schemas"]["ShiftSummaryData"];
export type Shift = components["schemas"]["ShiftData"];
export type ShiftPage = components["schemas"]["ShiftListBody"];
export type ShiftPeriod = components["schemas"]["ShiftPeriodData"];
export type Reading = components["schemas"]["ReadingData"];
export type RegisterShiftBody = components["schemas"]["RegisterShiftBody"];
export type UpdateShiftBody = components["schemas"]["UpdateShiftBody"];
export type ReadingBody = components["schemas"]["ReadingBody"];
export type UpdateReadingBody = components["schemas"]["UpdateReadingBody"];

export const SHIFTS_PAGE_SIZE = 20;

export async function fetchShifts(params: ShiftListParams, signal?: AbortSignal): Promise<ShiftPage> {
  return dataOf(await api.GET("/drying-shifts", { params: { query: params }, signal }));
}

export async function fetchShift(id: string, signal?: AbortSignal): Promise<Shift> {
  return dataOf(await api.GET("/drying-shifts/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerShift(body: RegisterShiftBody): Promise<Shift> {
  return dataOf(await api.POST("/drying-shifts", { body })).data;
}

export async function updateShift(id: string, body: UpdateShiftBody): Promise<Shift> {
  return dataOf(await api.PATCH("/drying-shifts/{id}", { params: { path: { id } }, body })).data;
}

export async function removeShift(id: string): Promise<Shift> {
  return dataOf(await api.DELETE("/drying-shifts/{id}", { params: { path: { id } } })).data;
}

export async function addReading(id: string, body: ReadingBody): Promise<Shift> {
  return dataOf(await api.POST("/drying-shifts/{id}/readings", { params: { path: { id } }, body })).data;
}

export async function updateReading(id: string, readingId: string, body: UpdateReadingBody): Promise<Shift> {
  return dataOf(
    await api.PATCH("/drying-shifts/{id}/readings/{reading_id}", {
      params: { path: { id, reading_id: readingId } },
      body,
    }),
  ).data;
}

export async function removeReading(id: string, readingId: string): Promise<Shift> {
  return dataOf(
    await api.DELETE("/drying-shifts/{id}/readings/{reading_id}", { params: { path: { id, reading_id: readingId } } }),
  ).data;
}

export function shiftQueryOptions(id: string) {
  return queryOptions({
    queryKey: shiftKeys.detail(id),
    queryFn: ({ signal }) => fetchShift(id, signal),
  });
}

export function useShifts(params: ShiftListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: shiftKeys.list(params),
    queryFn: ({ signal }) => fetchShifts(params, signal),
    enabled,
  });
}

export function useShift(id: string) {
  return useQuery(shiftQueryOptions(id));
}

function useInvalidateDrying() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: dryingKeys.all });
}

function useSaveShift() {
  const queryClient = useQueryClient();
  return (shift: Shift) => {
    queryClient.setQueryData(shiftKeys.detail(shift.id), shift);
    return queryClient.invalidateQueries({ queryKey: shiftKeys.lists() });
  };
}

export function useRegisterShift() {
  const save = useSaveShift();
  return useMutation({ mutationFn: registerShift, onSuccess: save });
}

export function useUpdateShift(id: string) {
  const save = useSaveShift();
  return useMutation({ mutationFn: (body: UpdateShiftBody) => updateShift(id, body), onSuccess: save });
}

export function useRemoveShift() {
  const invalidate = useInvalidateDrying();
  return useMutation({ mutationFn: removeShift, onSuccess: invalidate });
}

export function useAddReading(id: string) {
  const save = useSaveShift();
  return useMutation({ mutationFn: (body: ReadingBody) => addReading(id, body), onSuccess: save });
}

export function useUpdateReading(id: string) {
  const save = useSaveShift();
  return useMutation({
    mutationFn: ({ readingId, body }: { readingId: string; body: UpdateReadingBody }) =>
      updateReading(id, readingId, body),
    onSuccess: save,
  });
}

export function useRemoveReading(id: string) {
  const save = useSaveShift();
  return useMutation({ mutationFn: (readingId: string) => removeReading(id, readingId), onSuccess: save });
}
