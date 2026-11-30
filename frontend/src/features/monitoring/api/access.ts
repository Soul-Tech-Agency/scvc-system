import { useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";

import { monitoringKeys } from "./keys";

export const CAMERA_READ = "camera:read";
export const CAMERA_CREATE = "camera:create";
export const CAMERA_UPDATE = "camera:update";
export const CAMERA_DELETE = "camera:delete";
export const CAMERA_WATCH = "camera:watch";

export type CameraFeature = "off" | "not_configured" | "on";

export type PermissionCatalog = {
  codes: readonly string[];
  implied: Readonly<Record<string, readonly string[]>>;
  notConfigured: readonly string[];
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stringList(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];
}

export function parsePermissionCatalog(body: unknown): PermissionCatalog {
  if (!isRecord(body)) return { codes: [], implied: {}, notConfigured: [] };
  const codes = stringList(body.data);
  const implied: Record<string, string[]> = {};
  if (isRecord(body.implied)) {
    for (const [code, values] of Object.entries(body.implied)) implied[code] = stringList(values);
  }
  return { codes, implied, notConfigured: stringList(body.not_configured) };
}

export function cameraFeature(catalog: PermissionCatalog): CameraFeature {
  if (!catalog.codes.includes(CAMERA_READ)) return "off";
  return catalog.notConfigured.includes(CAMERA_READ) ? "not_configured" : "on";
}

export function impliedBy(catalog: PermissionCatalog, code: string): string[] {
  return Object.entries(catalog.implied)
    .filter(([, values]) => values.includes(code))
    .map(([key]) => key);
}

export async function fetchPermissionCatalog(signal?: AbortSignal): Promise<PermissionCatalog> {
  return parsePermissionCatalog(dataOf(await api.GET("/permissions", { signal })));
}

export function usePermissionCatalog() {
  return useQuery({
    queryKey: monitoringKeys.catalog(),
    queryFn: ({ signal }) => fetchPermissionCatalog(signal),
  });
}

export function effectivePermissions(membership: unknown): readonly string[] {
  if (!isRecord(membership)) return [];
  if (Array.isArray(membership.effective_permissions)) return stringList(membership.effective_permissions);
  return stringList(membership.permissions);
}

export function canWithMembership(membership: unknown, code: string): boolean {
  if (!isRecord(membership)) return false;
  return membership.role === "owner" || effectivePermissions(membership).includes(code);
}

export function useCameraCan(code: string): boolean {
  return canWithMembership(useActiveCompany()?.membership, code);
}

export function useCameraAccess() {
  const membership = useActiveCompany()?.membership;
  return {
    read: canWithMembership(membership, CAMERA_READ),
    create: canWithMembership(membership, CAMERA_CREATE),
    update: canWithMembership(membership, CAMERA_UPDATE),
    remove: canWithMembership(membership, CAMERA_DELETE),
    watch: canWithMembership(membership, CAMERA_WATCH),
  };
}
