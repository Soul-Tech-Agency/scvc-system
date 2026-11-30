import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { cameraKeys, type CameraListParams } from "./keys";

export type Camera = components["schemas"]["CameraData"];
export type CameraStatus = components["schemas"]["CameraStatusData"];
export type CameraRejection = components["schemas"]["LastRejectionData"];
export type CameraPage = components["schemas"]["CameraListBody"];
export type PublishUrls = components["schemas"]["PublishUrlsData"];
export type ViewerToken = components["schemas"]["ViewerTokenData"];
export type UpdateCameraBody = components["schemas"]["UpdateCameraBody"];
type RegisterCameraBody = components["schemas"]["RegisterCameraBody"];
export type RegisterCameraInput = { name: string; location?: string };

export const CAMERAS_PAGE_SIZE = 100;
export const STATUS_REFRESH_MS = 10_000;
const PROBE_STALE_MS = 5 * 60_000;

export type RevealPublish = (publish: PublishUrls) => void;

export async function fetchCameras(params: CameraListParams, signal?: AbortSignal): Promise<CameraPage> {
  return dataOf(await api.GET("/cameras", { params: { query: params }, signal }));
}

export async function fetchCamera(id: string, signal?: AbortSignal): Promise<Camera> {
  return dataOf(await api.GET("/cameras/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerCamera(input: RegisterCameraInput) {
  const body = { name: input.name, ...(input.location ? { location: input.location } : {}) } as RegisterCameraBody;
  return dataOf(await api.POST("/cameras", { body }));
}

export async function updateCamera(id: string, body: UpdateCameraBody): Promise<Camera> {
  return dataOf(await api.PATCH("/cameras/{id}", { params: { path: { id } }, body })).data;
}

export async function rotateCameraKey(id: string) {
  return dataOf(await api.POST("/cameras/{id}/rotate-key", { params: { path: { id } } }));
}

export async function removeCamera(id: string): Promise<Camera> {
  return dataOf(await api.DELETE("/cameras/{id}", { params: { path: { id } } })).data;
}

export async function issueViewerToken(id: string, signal?: AbortSignal): Promise<ViewerToken> {
  return dataOf(
    await api.POST("/cameras/{id}/viewer-tokens", { params: { path: { id } }, body: { action: "read" }, signal }),
  ).data;
}

const polling = {
  refetchInterval: STATUS_REFRESH_MS,
  refetchIntervalInBackground: false,
  refetchOnWindowFocus: true,
} as const;

export function useCameras(page: number, { enabled = true }: { enabled?: boolean } = {}) {
  const query = { page, per_page: CAMERAS_PAGE_SIZE };
  return useQuery({
    queryKey: cameraKeys.list(query),
    queryFn: ({ signal }) => fetchCameras(query, signal),
    enabled,
    ...polling,
  });
}

export function useCamera(id: string) {
  return useQuery({
    queryKey: cameraKeys.detail(id),
    queryFn: ({ signal }) => fetchCamera(id, signal),
    ...polling,
  });
}

export function useCamerasProbe(enabled: boolean) {
  return useQuery({
    queryKey: cameraKeys.probe(),
    queryFn: ({ signal }) => fetchCameras({ per_page: 1 }, signal),
    enabled,
    retry: false,
    staleTime: PROBE_STALE_MS,
  });
}

function useCameraCache() {
  const queryClient = useQueryClient();
  return {
    store(camera: Camera) {
      queryClient.setQueryData(cameraKeys.detail(camera.id), camera);
      return queryClient.invalidateQueries({ queryKey: cameraKeys.lists() });
    },
    drop(id: string) {
      queryClient.removeQueries({ queryKey: cameraKeys.detail(id) });
      return queryClient.invalidateQueries({ queryKey: cameraKeys.lists() });
    },
  };
}

export function useRegisterCamera() {
  const cache = useCameraCache();
  return useMutation({
    gcTime: 0,
    mutationFn: async ({ input, reveal }: { input: RegisterCameraInput; reveal: RevealPublish }) => {
      const body = await registerCamera(input);
      reveal(body.publish);
      return body.data;
    },
    onSuccess: (camera) => cache.store(camera),
  });
}

export function useUpdateCamera() {
  const cache = useCameraCache();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateCameraBody }) => updateCamera(id, body),
    onSuccess: (camera) => cache.store(camera),
  });
}

export function useRotateCameraKey() {
  const cache = useCameraCache();
  return useMutation({
    gcTime: 0,
    mutationFn: async ({ id, reveal }: { id: string; reveal: RevealPublish }) => {
      const body = await rotateCameraKey(id);
      reveal(body.publish);
      return body.data;
    },
    onSuccess: (camera) => cache.store(camera),
  });
}

export function useRemoveCamera() {
  const cache = useCameraCache();
  return useMutation({
    mutationFn: removeCamera,
    onSuccess: (camera) => cache.drop(camera.id),
  });
}
