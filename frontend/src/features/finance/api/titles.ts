import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { getActiveCompanyId } from "@/lib/active-company";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import {
  fixationKeys,
  purchaseWithholdingKeys,
  freightKeys,
  inCompany,
  inputPurchaseKeys,
  purchaseKeys,
  saleKeys,
  titleKeys,
  withdrawalKeys,
  type TitleListParams,
} from "./keys";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type Title = components["schemas"]["TitleData"];
export type TitleDetail = components["schemas"]["TitleDetailData"];
export type TitlePaymentAccount = components["schemas"]["TitlePaymentAccountData"];
export type PaymentLoad = components["schemas"]["TitlePaymentLoadData"];
export type TitleWithPaymentAccount = TitleDetail & {
  partner_payment_account?: TitlePaymentAccount | null;
  shareholder_mark?: components["schemas"]["TitleShareholderMark"] | null;
  contract_sales_open_amount?: number | null;
  author?: components["schemas"]["TitleAuthor"] | null;
  can_encontro?: boolean;
  encontros?: components["schemas"]["TitleEncontroData"][];
  customer_credits?: components["schemas"]["TitleCustomerCreditData"][];
  payment_loads?: PaymentLoad[];
  reversed_payments?: components["schemas"]["TitleReversedPaymentData"][];
  reversals?: components["schemas"]["TitleReversalLineData"][];
  waiting_for_note?: components["schemas"]["TitleWaitingForNoteData"] | null;
  guide_reversal_active?: boolean | null;
  second_guide_active?: boolean | null;
  advance_amount?: number | null;
  contract_advance?: components["schemas"]["TitleContractAdvanceData"] | null;
};
export type TitlePage = components["schemas"]["TitleListBody"];
export type TitleRow = components["schemas"]["PayableData"];
export type TitleRowPage = components["schemas"]["PayableListBody"];
export type Installment = components["schemas"]["InstallmentData"];
export type RegisterTitleBody = components["schemas"]["RegisterTitleBody"];
export type UpdateTitleBody = components["schemas"]["UpdateTitleBody"];
export type InstallmentBody = components["schemas"]["InstallmentBody"];

export async function fetchTitles(params: TitleListParams, signal?: AbortSignal, companyId?: string): Promise<TitlePage> {
  return dataOf(await api.GET("/titles", { params: { query: params }, signal, headers: companyHeaders(companyId) }));
}

export function listsCardBills(kind: string | undefined): boolean {
  return CREDIT_CARDS_OFFERED && kind === "payable";
}

async function fetchTitleRows(params: TitleListParams, signal?: AbortSignal): Promise<TitleRowPage> {
  const { kind, ...query } = params;
  if (listsCardBills(kind)) return dataOf(await api.GET("/payables", { params: { query }, signal }));
  const page = await fetchTitles(params, signal);
  return { ...page, data: page.data.map((title) => ({ type: "title", title, bill: null })) };
}

export async function fetchTitle(id: string, signal?: AbortSignal, companyId?: string): Promise<TitleWithPaymentAccount> {
  return dataOf(
    await api.GET("/titles/{id}", { params: { path: { id } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export const REGISTER_TITLE_PATH = "/titles";

export async function registerTitle(
  body: RegisterTitleBody,
  key: string,
  companyId?: string,
): Promise<{ title: TitleDetail; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_TITLE_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { title: dataOf(result).data, alreadySaved: result.response.status === 200 };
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

export function titleListQueryOptions(params: TitleListParams, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(titleKeys.list(params), companyId),
    queryFn: ({ signal }) => fetchTitles(params, signal, companyId),
  });
}

export function titleQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(titleKeys.detail(id), companyId),
    queryFn: ({ signal }) => fetchTitle(id, signal, companyId),
  });
}

export function useTitles(
  params: TitleListParams,
  { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {},
) {
  return useQuery({ ...titleListQueryOptions(params, companyId), placeholderData: keepPreviousData, enabled });
}

function titleRowsQueryOptions(params: TitleListParams) {
  return queryOptions({
    queryKey: [...titleKeys.list(params), "rows", listsCardBills(params.kind)] as const,
    queryFn: ({ signal }) => fetchTitleRows(params, signal),
  });
}

export function useTitleRows(params: TitleListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...titleRowsQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useOverdueTitles(kind: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...titleRowsQueryOptions(overdueTitleParams(kind)), enabled });
}

export function useTitle(
  id: string,
  { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {},
) {
  return useQuery({ ...titleQueryOptions(id, companyId), enabled });
}

export function refreshTitleQueries(
  queryClient: QueryClient,
  titles: readonly unknown[] = titleKeys.all,
) {
  return Promise.all(
    [
      titles,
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

function keepTitle(queryClient: QueryClient, title: TitleDetail, companyId: string | undefined) {
  queryClient.setQueryData(titleKeys.detail(title.id), title);
  queryClient.setQueryData(inCompany(titleKeys.detail(title.id), companyId), title);
}

export function useRegisterTitle(kind: RegisterTitleBody["kind"]) {
  const queryClient = useQueryClient();
  const { companyId: company, send } = useRegisterKey(REGISTER_TITLE_PATH, kind);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterTitleBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerTitle(body, key, company), answerLost)),
    onMutate: () => company ?? getActiveCompanyId() ?? undefined,
    onSuccess: ({ title, alreadySaved }, _body, companyId) => {
      if (alreadySaved) return queryClient.invalidateQueries({ queryKey: titleKeys.all });
      keepTitle(queryClient, title, companyId);
      return queryClient.invalidateQueries({ queryKey: titleKeys.lists() });
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: titleKeys.lists() });
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdateTitle(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateTitleBody) => updateTitle(id, body),
    onMutate: () => getActiveCompanyId() ?? undefined,
    onSuccess: (title, _body, companyId) => {
      keepTitle(queryClient, title, companyId);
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
