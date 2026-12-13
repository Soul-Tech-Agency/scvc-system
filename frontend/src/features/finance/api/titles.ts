import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import {
  categoryReportKeys,
  fixationKeys,
  purchaseWithholdingKeys,
  freightKeys,
  inputPurchaseKeys,
  purchaseKeys,
  saleKeys,
  titleKeys,
  withdrawalKeys,
  type TitleListParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type Title = components["schemas"]["TitleData"];
export type TitleDetail = components["schemas"]["TitleDetailData"];
export type TitlePaymentAccount = components["schemas"]["TitlePaymentAccountData"];
export type TitleWithPaymentAccount = TitleDetail & {
  partner_payment_account?: TitlePaymentAccount | null;
  shareholder_mark?: components["schemas"]["TitleShareholderMark"] | null;
};
export type TitlePage = components["schemas"]["TitleListBody"];
export type Installment = components["schemas"]["InstallmentData"];
export type RegisterTitleBody = components["schemas"]["RegisterTitleBody"];
export type UpdateTitleBody = components["schemas"]["UpdateTitleBody"];
export type InstallmentBody = components["schemas"]["InstallmentBody"];

export async function fetchTitles(params: TitleListParams, signal?: AbortSignal): Promise<TitlePage> {
  return dataOf(await api.GET("/titles", { params: { query: params }, signal }));
}

export async function fetchTitle(id: string, signal?: AbortSignal): Promise<TitleWithPaymentAccount> {
  return dataOf(await api.GET("/titles/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerTitle(body: RegisterTitleBody): Promise<TitleDetail> {
  return dataOf(await api.POST("/titles", { body })).data;
}

export async function updateTitle(id: string, body: UpdateTitleBody): Promise<TitleDetail> {
  return dataOf(await api.PATCH("/titles/{id}", { params: { path: { id } }, body })).data;
}

export async function removeTitle(id: string): Promise<Title> {
  return dataOf(await api.DELETE("/titles/{id}", { params: { path: { id } } })).data;
}

export function overdueTitleParams(kind: string): TitleListParams {
  return { kind, status: "overdue", page: 1, per_page: 1 };
}

export function titleListQueryOptions(params: TitleListParams) {
  return queryOptions({
    queryKey: titleKeys.list(params),
    queryFn: ({ signal }) => fetchTitles(params, signal),
  });
}

export function titleQueryOptions(id: string) {
  return queryOptions({
    queryKey: titleKeys.detail(id),
    queryFn: ({ signal }) => fetchTitle(id, signal),
  });
}

export function useTitles(params: TitleListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...titleListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useOverdueTitles(kind: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...titleListQueryOptions(overdueTitleParams(kind)), enabled });
}

export function useTitle(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...titleQueryOptions(id), enabled });
}

export function refreshTitleQueries(
  queryClient: QueryClient,
  titles: readonly unknown[] = titleKeys.all,
) {
  return Promise.all(
    [
      titles,
      categoryReportKeys.all,
      purchaseKeys.all,
      saleKeys.all,
      withdrawalKeys.all,
      inputPurchaseKeys.all,
      freightKeys.all,
      fixationKeys.all,
      purchaseWithholdingKeys.all,
    ].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
  );
}

export function useRegisterTitle() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerTitle,
    onSuccess: (title) => {
      queryClient.setQueryData(titleKeys.detail(title.id), title);
      return queryClient.invalidateQueries({ queryKey: titleKeys.lists() });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateTitle(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateTitleBody) => updateTitle(id, body),
    onSuccess: (title) => {
      queryClient.setQueryData(titleKeys.detail(id), title);
      return refreshTitleQueries(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveTitle() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeTitle,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshTitleQueries(queryClient, titleKeys.lists()),
  });
}
