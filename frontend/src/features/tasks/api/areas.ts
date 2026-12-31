import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { writeApi, type SectorPatchBody, type SectorWriteBody } from "./write-client";
import { toSector, toSectorPage, type Sector, type SectorPage } from "./wire";
import { areaKeys, sectorKeys, tasksKeys, type AreaListParams, type SectorListParams } from "./keys";

export type Area = components["schemas"]["AreaData"];
export type AreaPage = components["schemas"]["AreaListBody"];
export type { Sector, SectorPage } from "./wire";
export type RegisterSectorBody = SectorWriteBody;
export type UpdateSectorBody = SectorPatchBody;

export const AREAS_PAGE_SIZE = 100;
export const SECTORS_PAGE_SIZE = 100;

export async function fetchAreas(params: AreaListParams, signal?: AbortSignal): Promise<AreaPage> {
  return dataOf(await api.GET("/areas", { params: { query: params }, signal }));
}

export async function registerArea(name: string): Promise<Area> {
  return dataOf(await api.POST("/areas", { body: { name } })).data;
}

export async function renameArea(id: string, name: string): Promise<Area> {
  return dataOf(await api.PATCH("/areas/{id}", { params: { path: { id } }, body: { name } })).data;
}

export async function removeArea(id: string): Promise<Area> {
  return dataOf(await api.DELETE("/areas/{id}", { params: { path: { id } } })).data;
}

export async function fetchSectors(params: SectorListParams, signal?: AbortSignal): Promise<SectorPage> {
  return toSectorPage(dataOf(await api.GET("/sectors", { params: { query: params }, signal })));
}

async function fetchEverySector(signal?: AbortSignal): Promise<Sector[]> {
  const all: Sector[] = [];
  for (let page = 1; ; page += 1) {
    const { data, meta } = await fetchSectors({ page, per_page: SECTORS_PAGE_SIZE }, signal);
    all.push(...data);
    if (data.length < SECTORS_PAGE_SIZE || all.length >= meta.total) return all;
  }
}

export async function fetchSector(id: string, signal?: AbortSignal): Promise<Sector> {
  return toSector(dataOf(await api.GET("/sectors/{id}", { params: { path: { id } }, signal })).data);
}

export async function registerSector(body: RegisterSectorBody): Promise<Sector> {
  return toSector(dataOf(await writeApi.POST("/sectors", { body })).data);
}

export async function updateSector(id: string, body: UpdateSectorBody): Promise<Sector> {
  return toSector(dataOf(await writeApi.PATCH("/sectors/{id}", { params: { path: { id } }, body })).data);
}

export async function removeSector(id: string): Promise<Sector> {
  return toSector(dataOf(await api.DELETE("/sectors/{id}", { params: { path: { id } } })).data);
}

export function areaListQueryOptions(params: AreaListParams) {
  return queryOptions({
    queryKey: areaKeys.list(params),
    queryFn: ({ signal }) => fetchAreas(params, signal),
  });
}

export function sectorListQueryOptions(params: SectorListParams) {
  return queryOptions({
    queryKey: sectorKeys.list(params),
    queryFn: ({ signal }) => fetchSectors(params, signal),
  });
}

export function useAreas({ includeRemoved = false }: { includeRemoved?: boolean } = {}) {
  return useQuery(
    areaListQueryOptions({ per_page: AREAS_PAGE_SIZE, ...(includeRemoved ? { include_removed: true } : {}) }),
  );
}

export function useSectors(params: SectorListParams = {}) {
  return useQuery(sectorListQueryOptions({ per_page: SECTORS_PAGE_SIZE, ...params }));
}

export function useEverySector() {
  return useQuery({
    queryKey: sectorKeys.every(),
    queryFn: ({ signal }) => fetchEverySector(signal),
    staleTime: 0,
  });
}

export function useSector(id: string) {
  return useQuery({
    queryKey: sectorKeys.detail(id),
    queryFn: ({ signal }) => fetchSector(id, signal),
  });
}

function useInvalidateTasks() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: tasksKeys.all });
}

export function useRegisterArea() {
  const invalidate = useInvalidateTasks();
  return useMutation({ mutationFn: registerArea, onSuccess: invalidate });
}

export function useRenameArea() {
  const invalidate = useInvalidateTasks();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => renameArea(id, name),
    onSuccess: invalidate,
  });
}

export function useRemoveArea() {
  const invalidate = useInvalidateTasks();
  return useMutation({ mutationFn: removeArea, onSuccess: invalidate });
}

export function useRegisterSector() {
  const invalidate = useInvalidateTasks();
  return useMutation({ mutationFn: registerSector, onSuccess: invalidate });
}

export function useUpdateSector(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateSectorBody) => updateSector(id, body),
    onSuccess: (sector) => {
      queryClient.setQueryData(sectorKeys.detail(id), sector);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useRemoveSector() {
  const invalidate = useInvalidateTasks();
  return useMutation({ mutationFn: removeSector, onSuccess: invalidate });
}
