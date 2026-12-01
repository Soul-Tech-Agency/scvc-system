import type { operations } from "@/lib/api/schema";

export type CameraListParams = NonNullable<operations["monitoring_camera_list"]["parameters"]["query"]>;

const ROOT = ["monitoring"] as const;

export const monitoringKeys = {
  all: ROOT,
  catalog: () => [...ROOT, "catalog"] as const,
};

export const cameraKeys = {
  all: [...ROOT, "cameras"] as const,
  lists: () => [...cameraKeys.all, "list"] as const,
  list: (params: CameraListParams) => [...cameraKeys.lists(), params] as const,
  probe: () => [...cameraKeys.all, "probe"] as const,
  details: () => [...cameraKeys.all, "detail"] as const,
  detail: (id: string) => [...cameraKeys.details(), id] as const,
};
