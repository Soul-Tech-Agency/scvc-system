import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type CompanyPurgeRequest = components["schemas"]["CompanyPurgeRequestData"];

export type PurgeTarget = { kind: "active"; companyId: string } | { kind: "removed"; companyId: string };

export const companyPurgeKeys = {
  all: ["company-purge"] as const,
  cancel: (target: PurgeTarget) =>
    [...companyPurgeKeys.all, "cancel", target.kind, target.companyId] as const,
};

export async function cancelPurge(target: PurgeTarget): Promise<CompanyPurgeRequest> {
  if (target.kind === "active") {
    return dataOf(await api.POST("/company/purge/cancel", { headers: companyHeaders(target.companyId) })).data;
  }
  return dataOf(
    await api.POST("/companies/{id}/purge/cancel", {
      params: { path: { id: target.companyId } },
    }),
  ).data;
}
