import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type FiscalProfile = components["schemas"]["ProfileData"];

export const FISCAL_PROFILE_STALE_TIME = 5 * 60_000;

export const fiscalProfileKeys = {
  all: ["fiscal-profile"] as const,
  detail: (scope?: RecordScope) => [...fiscalProfileKeys.all, "detail", scopeKey(scope)] as const,
};

export async function fetchFiscalProfile({ signal, ...scope }: RequestScope = {}): Promise<FiscalProfile> {
  return dataOf(
    await api.GET("/fiscal-profile", { params: { header: companyHeader(scope) }, signal }),
  ).data;
}
