import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { dryerKeys, dryingKeys, siloKeys, type DryerListParams, type SiloListParams } from "./keys";

export type Dryer = components["schemas"]["DryerData"];
export type DryerPage = components["schemas"]["DryerListBody"];
export type RegisterDryerBody = components["schemas"]["RegisterDryerBody"];
export type UpdateDryerBody = components["schemas"]["UpdateDryerBody"];
export type Silo = components["schemas"]["SiloData"];
export type SiloPage = components["schemas"]["SiloListBody"];

export const DRYERS_PAGE_SIZE = 100;
export const SILOS_PAGE_SIZE = 100;

export async function fetchDryers(params: DryerListParams, signal?: AbortSignal): Promise<DryerPage> {
  return dataOf(await api.GET("/dryers", { params: { query: params }, signal }));
}

export async function registerDryer(body: RegisterDryerBody): Promise<Dryer> {
  return dataOf(await api.POST("/dryers", { body })).data;
}

export async function updateDryer(id: string, body: UpdateDryerBody): Promise<Dryer> {
  return dataOf(await api.PATCH("/dryers/{id}", { params: { path: { id } }, body })).data;
}

export async function removeDryer(id: string): Promise<Dryer> {
  return dataOf(await api.DELETE("/dryers/{id}", { params: { path: { id } } })).data;
}

export async function fetchSilos(params: SiloListParams, signal?: AbortSignal): Promise<SiloPage> {
  return dataOf(await api.GET("/silos", { params: { query: params }, signal }));
}

export async function registerSilo(name: string): Promise<Silo> {
  return dataOf(await api.POST("/silos", { body: { name } })).data;
}

export async function renameSilo(id: string, name: string): Promise<Silo> {
  return dataOf(await api.PATCH("/silos/{id}", { params: { path: { id } }, body: { name } })).data;
}

export async function removeSilo(id: string): Promise<Silo> {
  return dataOf(await api.DELETE("/silos/{id}", { params: { path: { id } } })).data;
}

export function useDryers(params: DryerListParams = {}, { enabled = true }: { enabled?: boolean } = {}) {
  const query = { per_page: DRYERS_PAGE_SIZE, ...params };
  return useQuery({
    queryKey: dryerKeys.list(query),
    queryFn: ({ signal }) => fetchDryers(query, signal),
    enabled,
  });
}

export function useSilos(params: SiloListParams = {}, { enabled = true }: { enabled?: boolean } = {}) {
  const query = { per_page: SILOS_PAGE_SIZE, ...params };
  return useQuery({
    queryKey: siloKeys.list(query),
    queryFn: ({ signal }) => fetchSilos(query, signal),
    enabled,
  });
}

function useInvalidateDrying() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: dryingKeys.all });
}

export function useRegisterDryer() {
  const invalidate = useInvalidateDrying();
  return useMutation({ mutationFn: registerDryer, onSuccess: invalidate });
}

export function useUpdateDryer() {
  const invalidate = useInvalidateDrying();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateDryerBody }) => updateDryer(id, body),
    onSuccess: invalidate,
  });
}

export function useRemoveDryer() {
  const invalidate = useInvalidateDrying();
  return useMutation({ mutationFn: removeDryer, onSuccess: invalidate });
}

export function useRegisterSilo() {
  const invalidate = useInvalidateDrying();
  return useMutation({ mutationFn: registerSilo, onSuccess: invalidate });
}

export function useRenameSilo() {
  const invalidate = useInvalidateDrying();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => renameSilo(id, name),
    onSuccess: invalidate,
  });
}

export function useRemoveSilo() {
  const invalidate = useInvalidateDrying();
  return useMutation({ mutationFn: removeSilo, onSuccess: invalidate });
}
