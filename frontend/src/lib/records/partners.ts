import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type Partner = components["schemas"]["PartnerData"];
export type PartnerType = components["schemas"]["PartnerType"];
export type PartnerPage = components["schemas"]["PartnerListBody"];
export type PartnerListParams = NonNullable<
  operations["party_partner_list"]["parameters"]["query"]
>;

export const PARTNER_TYPES: readonly PartnerType[] = [
  "customer",
  "producer",
  "carrier",
  "grain_merchant",
  "driver",
  "broker",
];

export const PARTNER_TYPE_LABELS: Readonly<Record<PartnerType, string>> = {
  customer: "Cliente",
  producer: "Produtor",
  carrier: "Transportadora",
  grain_merchant: "Cerealista",
  driver: "Motorista",
  broker: "Corretor",
  employee: "Funcionário",
  supplier: "Fornecedor",
};

export const partnerKeys = {
  all: ["partners"] as const,
  lists: () => [...partnerKeys.all, "list"] as const,
  list: (params: PartnerListParams, scope?: RecordScope) =>
    [...partnerKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
  details: () => [...partnerKeys.all, "detail"] as const,
  detail: (id: string, scope?: RecordScope) =>
    [...partnerKeys.details(), id, scopeKey(scope)] as const,
};

export async function fetchPartners(
  params: PartnerListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<PartnerPage> {
  const result = await api.GET("/partners", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export async function fetchPartner(
  id: string,
  { signal, ...scope }: RequestScope = {},
): Promise<Partner> {
  const result = await api.GET("/partners/{id}", {
    params: { path: { id }, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result).data;
}

export function partnerListQueryOptions(params: PartnerListParams, scope?: RecordScope) {
  return queryOptions({
    queryKey: partnerKeys.list(params, scope),
    queryFn: ({ signal }) => fetchPartners(params, { ...scope, signal }),
  });
}

export function partnerQueryOptions(id: string, scope?: RecordScope) {
  return queryOptions({
    queryKey: partnerKeys.detail(id, scope),
    queryFn: ({ signal }) => fetchPartner(id, { ...scope, signal }),
  });
}
