import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

export type TaxRule = components["schemas"]["TaxRuleData"];
export type TaxRulePage = components["schemas"]["TaxRuleListBody"];
export type TaxRuleListParams = NonNullable<operations["fiscal_tax_rule_list"]["parameters"]["query"]>;
export type RegisterTaxRuleBody = components["schemas"]["RegisterTaxRuleBody"];
export type UpdateTaxRuleBody = components["schemas"]["UpdateTaxRuleBody"];

export const TAX_RULE_PAGE_SIZE = 100;

export const taxRuleKeys = {
  all: ["tax-rules"] as const,
  lists: () => [...taxRuleKeys.all, "list"] as const,
  list: (params: TaxRuleListParams) => [...taxRuleKeys.lists(), params] as const,
  details: () => [...taxRuleKeys.all, "detail"] as const,
  detail: (id: string) => [...taxRuleKeys.details(), id] as const,
};

export async function fetchTaxRules(params: TaxRuleListParams, signal?: AbortSignal): Promise<TaxRulePage> {
  return dataOf(await api.GET("/tax-rules", { params: { query: params }, signal }));
}

export async function fetchTaxRule(id: string, signal?: AbortSignal): Promise<TaxRule> {
  return dataOf(await api.GET("/tax-rules/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerTaxRule(body: RegisterTaxRuleBody): Promise<TaxRule> {
  return dataOf(await api.POST("/tax-rules", { body })).data;
}

export async function updateTaxRule(id: string, body: UpdateTaxRuleBody): Promise<TaxRule> {
  return dataOf(await api.PATCH("/tax-rules/{id}", { params: { path: { id } }, body })).data;
}

export async function removeTaxRule(id: string): Promise<TaxRule> {
  return dataOf(await api.DELETE("/tax-rules/{id}", { params: { path: { id } } })).data;
}

export function taxRulesQueryOptions(params: TaxRuleListParams) {
  return queryOptions({
    queryKey: taxRuleKeys.list(params),
    queryFn: ({ signal }) => fetchTaxRules(params, signal),
  });
}

export function taxRuleQueryOptions(id: string) {
  return queryOptions({
    queryKey: taxRuleKeys.detail(id),
    queryFn: ({ signal }) => fetchTaxRule(id, signal),
  });
}

export function useTaxRules(params: TaxRuleListParams, { enabled = true } = {}) {
  return useQuery({ ...taxRulesQueryOptions(params), enabled });
}

export function useTaxRule(id: string) {
  return useQuery(taxRuleQueryOptions(id));
}

export function useRegisterTaxRule() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerTaxRule,
    onSettled: () => queryClient.invalidateQueries({ queryKey: taxRuleKeys.lists() }),
  });
}

export function useUpdateTaxRule(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateTaxRuleBody) => updateTaxRule(id, body),
    onSuccess: (rule) => {
      queryClient.setQueryData(taxRuleKeys.detail(id), rule);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: taxRuleKeys.lists() }),
  });
}

export function useRemoveTaxRule() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeTaxRule,
    onSettled: () => queryClient.invalidateQueries({ queryKey: taxRuleKeys.all }),
  });
}
