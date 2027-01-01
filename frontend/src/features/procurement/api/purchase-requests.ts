import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { todayInBrasilia } from "@/lib/period";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";
import { movementKeys } from "@/lib/records/movements";
import { procurementSettingsQueryOptions } from "@/lib/records/purchase-approvals";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { useWaitWindow } from "@/lib/wait-window";

import { expenseDescription } from "../lib/expense";
import type { RequestStatus } from "../lib/labels";
import { purchaseRequestKeys, type PurchaseRequestListParams } from "./keys";

export type PurchaseRequest = components["schemas"]["PurchaseRequestData"];
export type PurchaseRequestListItem = components["schemas"]["PurchaseRequestListItemData"];
export type PurchaseRequestPage = components["schemas"]["PurchaseRequestListBody"];
export type Quote = components["schemas"]["QuoteData"];
export type Choice = components["schemas"]["ChoiceData"];
export type RegisterPurchaseRequestBody = components["schemas"]["RegisterPurchaseRequestBody"];
export type UpdatePurchaseRequestBody = components["schemas"]["UpdatePurchaseRequestBody"];
export type RegisterQuoteBody = components["schemas"]["RegisterQuoteBody"];
export type UpdateQuoteBody = components["schemas"]["UpdateQuoteBody"];
export type ChooseBody = components["schemas"]["ChooseBody"];
export type MarkBody = components["schemas"]["MarkBody"];
export type BuyBody = components["schemas"]["BuyBody"];
export type DecisionBody = components["schemas"]["DecisionBody"];

export type PurchaseBill = {
  partner_id: string;
  category_id: string;
  due_on: string;
  amount: number;
  store_name: string;
  stock: { product_id: string; quantity: number; awaits_delivery: boolean } | null;
};
export type Bought = {
  request: PurchaseRequest;
  bill: "created" | "launched" | "missing" | "other_purchase" | "unknown" | null;
  refusal?: unknown;
};

export type ProcurementSettings = components["schemas"]["ProcurementSettingsData"];

export const PURCHASE_REQUESTS_PAGE_SIZE = 20;
export const REGISTER_PURCHASE_REQUEST_PATH = "/purchase-requests";
export const REGISTER_QUOTE_PATH = "/purchase-requests/{id}/quotes";

export async function fetchPurchaseRequests(
  params: PurchaseRequestListParams,
  signal?: AbortSignal,
): Promise<PurchaseRequestPage> {
  return dataOf(await api.GET("/purchase-requests", { params: { query: params }, signal }));
}

export async function fetchPurchaseRequest(id: string, signal?: AbortSignal): Promise<PurchaseRequest> {
  return dataOf(await api.GET("/purchase-requests/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateProcurementSettings(settings: ProcurementSettings): Promise<ProcurementSettings> {
  return dataOf(await api.PATCH("/procurement/settings", { body: settings })).data;
}

export async function fetchStoreNames(term: string, signal: AbortSignal): Promise<readonly string[]> {
  return dataOf(await api.GET("/purchase-requests/store-names", { params: { query: { search: term } }, signal })).data;
}

export async function fetchPersonNames(term: string, signal: AbortSignal): Promise<readonly string[]> {
  return dataOf(await api.GET("/purchase-requests/person-names", { params: { query: { search: term } }, signal }))
    .data;
}

export function usePurchaseRequests(params: PurchaseRequestListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: purchaseRequestKeys.list(params),
    queryFn: ({ signal }) => fetchPurchaseRequests(params, signal),
    enabled,
  });
}

const TASK_REQUESTS_MAX = 100;

export function useTaskRequests(taskId: string, enabled: boolean, statuses: readonly RequestStatus[] = []) {
  const query = usePurchaseRequests(
    { task_id: taskId, per_page: TASK_REQUESTS_MAX, ...(statuses.length > 0 ? { status: statuses.join(",") } : {}) },
    { enabled },
  );
  return { ...query, requests: query.data?.data.map(withQuotes) };
}

function withQuotes(row: PurchaseRequestListItem): PurchaseRequest {
  return { ...row, quotes: row.quotes ?? null };
}

export function usePurchaseRequestCount(params: PurchaseRequestListParams, enabled: boolean) {
  const query = usePurchaseRequests({ ...params, per_page: 1 }, { enabled });
  return { ...query, count: query.data?.meta.total };
}

export function usePurchaseRequest(id: string) {
  return useQuery(purchaseRequestQueryOptions(id));
}

function purchaseRequestQueryOptions(id: string) {
  return queryOptions({
    queryKey: purchaseRequestKeys.detail(id),
    queryFn: ({ signal }) => fetchPurchaseRequest(id, signal),
  });
}

export function useRequestAwaitingExpense(id: string, waiting: boolean) {
  const wait = useWaitWindow();
  const query = useQuery({
    ...purchaseRequestQueryOptions(id),
    refetchInterval: wait.refetchWhile((request: PurchaseRequest) => waiting && request.pending_expense),
    refetchIntervalInBackground: false,
  });
  return { ...query, timedOut: wait.timedOut, restart: wait.restart };
}

export function useProcurementSettings({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...procurementSettingsQueryOptions(), enabled });
}

export function useUpdateProcurementSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateProcurementSettings,
    onSuccess: (settings) => queryClient.setQueryData(procurementSettingsQueryOptions().queryKey, settings),
  });
}

function useSaveRequest() {
  const queryClient = useQueryClient();
  return (request: PurchaseRequest) => {
    queryClient.setQueryData(purchaseRequestKeys.detail(request.id), request);
    return queryClient.invalidateQueries({ queryKey: purchaseRequestKeys.lists() });
  };
}

type Registered = { request: PurchaseRequest; alreadySaved: boolean };
type Retry = { answerLost?: boolean };

function useRefreshAfterLostAnswer() {
  const queryClient = useQueryClient();
  return (error: unknown) => {
    if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: purchaseRequestKeys.all });
  };
}

export function useRegisterPurchaseRequest(taskId?: string) {
  const save = useSaveRequest();
  const refresh = useRefreshAfterLostAnswer();
  const { companyId, send } = useRegisterKey(REGISTER_PURCHASE_REQUEST_PATH, taskId);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterPurchaseRequestBody & Retry) =>
      send(async (key): Promise<Registered> => {
        const result = await api.POST(REGISTER_PURCHASE_REQUEST_PATH, {
          body,
          params: { header: { "Idempotency-Key": key } },
          headers: companyHeaders(companyId),
        });
        const saved = { request: dataOf(result).data, alreadySaved: result.response.status === 200 };
        return refuseUnexpectedRepeat(saved, answerLost);
      }),
    onSuccess: ({ request }) => save(request),
    onError: refresh,
  });
}

export function useUpdatePurchaseRequest(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async (body: UpdatePurchaseRequestBody) =>
      dataOf(await api.PATCH("/purchase-requests/{id}", { params: { path: { id } }, body })).data,
    onSuccess: save,
  });
}

export function useRegisterQuote(id: string) {
  const save = useSaveRequest();
  const refresh = useRefreshAfterLostAnswer();
  const { companyId, send } = useRegisterKey(REGISTER_QUOTE_PATH, id);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterQuoteBody & Retry) =>
      send(async (key, version): Promise<Registered> => {
        const result = await api.POST(REGISTER_QUOTE_PATH, {
          body: version ? { ...body, version: Number(version) } : body,
          params: { path: { id }, header: { "Idempotency-Key": key } },
          headers: companyHeaders(companyId),
        });
        const saved = { request: dataOf(result).data, alreadySaved: result.response.status === 200 };
        return refuseUnexpectedRepeat(saved, answerLost);
      }, String(body.version ?? "")),
    onSuccess: ({ request }) => save(request),
    onError: refresh,
  });
}

export function useUpdateQuote(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ quoteId, body }: { quoteId: string; body: UpdateQuoteBody }) =>
      dataOf(
        await api.PATCH("/purchase-requests/{id}/quotes/{quote_id}", {
          params: { path: { id, quote_id: quoteId } },
          body,
        }),
      ).data,
    onSuccess: save,
  });
}

export function useRemoveQuote(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ quoteId, version }: { quoteId: string; version: number }) =>
      dataOf(
        await api.DELETE("/purchase-requests/{id}/quotes/{quote_id}", {
          params: { path: { id, quote_id: quoteId }, query: { version } },
        }),
      ).data,
    onSuccess: save,
  });
}

export function useMark(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async (body: MarkBody) =>
      dataOf(await api.POST("/purchase-requests/{id}/mark", { params: { path: { id } }, body })).data,
    onSuccess: save,
  });
}

export function useUnmark(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(await api.POST("/purchase-requests/{id}/unmark", { params: { path: { id } }, body: { version } })).data,
    onSuccess: save,
  });
}

export function useChooseStore(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async (body: ChooseBody) =>
      dataOf(await api.POST("/purchase-requests/{id}/choose", { params: { path: { id } }, body })).data,
    onSuccess: save,
  });
}

const EXPENSE_READS = 12;
const EXPENSE_READ_INTERVAL_MS = 500;
const REREAD_LIMIT_MS = 3_000;

const reread = (id: string) => fetchPurchaseRequest(id, AbortSignal.timeout(REREAD_LIMIT_MS));

async function readUntilExpense(id: string): Promise<PurchaseRequest | null> {
  let request: PurchaseRequest | null = null;
  for (let read = 0; read < EXPENSE_READS; read += 1) {
    if (read > 0) await new Promise((resolve) => setTimeout(resolve, EXPENSE_READ_INTERVAL_MS));
    request = await reread(id).catch(() => request);
    if (request?.pending_expense === false) return request;
  }
  return request;
}

async function registerBill(
  request: PurchaseRequest,
  { partner_id, category_id, due_on, amount, stock }: PurchaseBill,
): Promise<void> {
  const cost = request.choice?.amount ?? amount;
  const params = { header: { "Idempotency-Key": crypto.randomUUID() } };
  const expense = {
    category_id,
    installments: [{ due_on, amount: cost }],
    purchase_request_id: request.id,
    purchase_request_version: request.version,
  };
  if (stock) {
    await api.POST("/input-purchases", {
      body: {
        ...expense,
        supplier_id: partner_id,
        purchased_on: request.bought?.bought_on ?? todayInBrasilia(),
        items: [{ product_id: stock.product_id, quantity: stock.quantity, cost }],
        awaits_delivery: stock.awaits_delivery,
      },
      params,
    });
    return;
  }
  await api.POST("/titles", {
    body: { ...expense, kind: "payable", partner_id, description: expenseDescription(request) },
    params,
  });
}

async function createBill(request: PurchaseRequest, bill: PurchaseBill): Promise<Bought> {
  try {
    await registerBill(request, bill);
  } catch (refusal) {
    if (isApiError(refusal) && refusal.code === "purchase_request_has_expense") {
      return { request: (await readUntilExpense(request.id)) ?? request, bill: "launched" };
    }
    if (!isLostAnswer(refusal)) return { request, bill: "missing", refusal };
    const current = await readUntilExpense(request.id);
    if (!current) return { request, bill: "unknown", refusal };
    const launched = current.status === "bought" && !current.pending_expense;
    return { request: current, bill: launched ? "created" : "missing", refusal };
  }
  return { request: (await readUntilExpense(request.id)) ?? request, bill: "created" };
}

function isBoughtAsSent({ status, bought }: PurchaseRequest, sent: BuyBody): boolean {
  return (
    status === "bought" &&
    bought?.bought_by === sent.bought_by &&
    bought?.bought_on === (sent.bought_on ?? todayInBrasilia())
  );
}

function isBoughtAsShown({ choice }: PurchaseRequest, { quote_id }: BuyBody, shown: PurchaseBill): boolean {
  return (
    choice?.store_name === shown.store_name &&
    choice.amount === shown.amount &&
    (!quote_id || choice.quote_id === quote_id)
  );
}

async function buy(id: string, body: BuyBody): Promise<PurchaseRequest> {
  return dataOf(await api.POST("/purchase-requests/{id}/buy", { params: { path: { id } }, body })).data;
}

async function buyWithBill(id: string, body: BuyBody, bill: PurchaseBill): Promise<Bought> {
  let request: PurchaseRequest;
  try {
    request = await buy(id, body);
  } catch (error) {
    const current = await reread(id).catch(() => null);
    if (!current?.choice || !isBoughtAsSent(current, body)) throw error;
    if (!isBoughtAsShown(current, body, bill)) return { request: current, bill: "other_purchase" };
    if (!current.pending_expense) return { request: current, bill: "launched" };
    request = current;
  }
  return createBill(request, bill);
}

export function useBuy(id: string) {
  const queryClient = useQueryClient();
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ bill, ...body }: BuyBody & { bill: PurchaseBill | null }): Promise<Bought> =>
      bill ? buyWithBill(id, body, bill) : { request: await buy(id, body), bill: null },
    onSuccess: ({ request, bill, refusal }, sent) => {
      const saved = save(request);
      if (bill) {
        refreshPermissionsOnForbidden(queryClient, refusal);
        void queryClient.invalidateQueries({ queryKey: purchaseRequestKeys.detail(id) });
        void queryClient.invalidateQueries({ queryKey: [FINANCE_SCOPE] });
      }
      if (sent.bill?.stock) {
        void queryClient.invalidateQueries({ queryKey: movementKeys.all });
        void queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });
      }
      return saved;
    },
  });
}

export function useDecide(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ approve, body }: { approve: boolean; body: DecisionBody }) =>
      dataOf(
        approve
          ? await api.POST("/purchase-requests/{id}/approve", { params: { path: { id } }, body })
          : await api.POST("/purchase-requests/{id}/reject", { params: { path: { id } }, body }),
      ).data,
    onSuccess: save,
  });
}

export function useCancelRequest(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ reason, version }: { reason: string; version: number }) =>
      dataOf(await api.POST("/purchase-requests/{id}/cancel", { params: { path: { id } }, body: { reason, version } }))
        .data,
    onSuccess: save,
  });
}

export function useUndo(id: string) {
  const save = useSaveRequest();
  return useMutation({
    mutationFn: async ({ step, version }: { step: "choice" | "buy"; version: number }) =>
      dataOf(
        step === "choice"
          ? await api.POST("/purchase-requests/{id}/undo-choice", { params: { path: { id } }, body: { version } })
          : await api.POST("/purchase-requests/{id}/undo-buy", { params: { path: { id } }, body: { version } }),
      ).data,
    onSuccess: save,
  });
}
