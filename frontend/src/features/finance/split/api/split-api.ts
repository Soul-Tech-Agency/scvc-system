import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { contractsTotalsKeys } from "../../api/keys";
import { refreshAfterPurchase } from "../../api/purchases";
import { refreshAfterSale } from "../../api/sales";
import { splitApi } from "./client";
import { splitKeys } from "./keys";
import type {
  AllocationSuggestion,
  FixPurchaseBody,
  LinkPurchaseBody,
  PurchaseSplitBody,
  PurchaseSplitView,
  PurchaseTicketOption,
  PurchaseTicketParams,
  SetAllocationsBody,
  SplitPurchase,
  SplitSale,
} from "./types";

export async function fetchAllocationSuggestion(id: string, signal?: AbortSignal): Promise<AllocationSuggestion> {
  return dataOf(await splitApi.GET("/sales/{id}/allocation-suggestion", { params: { path: { id } }, signal })).data;
}

export async function setAllocations(id: string, body: SetAllocationsBody): Promise<SplitSale> {
  return dataOf(await splitApi.PUT("/sales/{id}/allocations", { params: { path: { id } }, body })).data;
}

export async function fetchPurchaseSplit(ticketId: string, signal?: AbortSignal): Promise<PurchaseSplitView> {
  return dataOf(
    await splitApi.GET("/purchase-splits/{ticket_id}", { params: { path: { ticket_id: ticketId } }, signal }),
  ).data;
}

export async function registerPurchaseSplit(body: PurchaseSplitBody): Promise<PurchaseSplitView> {
  return dataOf(await splitApi.POST("/purchase-splits", { body })).data;
}

export async function fetchPurchaseTickets(
  params: PurchaseTicketParams,
  signal?: AbortSignal,
): Promise<PurchaseTicketOption[]> {
  return dataOf(await splitApi.GET("/purchase-splits", { params: { query: params }, signal })).data;
}

export async function fixPurchase(id: string, body: FixPurchaseBody): Promise<SplitPurchase> {
  return dataOf(await splitApi.POST("/purchases/{id}/fixation", { params: { path: { id } }, body })).data;
}

export async function linkPurchaseTicket(id: string, body: LinkPurchaseBody): Promise<SplitPurchase> {
  return dataOf(await splitApi.PATCH("/purchases/{id}", { params: { path: { id } }, body })).data;
}

function refreshSplitViews(queryClient: QueryClient) {
  return Promise.all(
    [contractsTotalsKeys.all, splitKeys.all].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
  );
}

export function refreshAfterSaleSplit(queryClient: QueryClient) {
  return Promise.all([refreshAfterSale(queryClient), refreshSplitViews(queryClient)]);
}

export function refreshAfterPurchaseSplit(queryClient: QueryClient) {
  return Promise.all([refreshAfterPurchase(queryClient), refreshSplitViews(queryClient)]);
}

export function useAllocationSuggestion(saleId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: splitKeys.suggestion(saleId),
    queryFn: ({ signal }) => fetchAllocationSuggestion(saleId, signal),
    enabled,
    staleTime: 0,
  });
}

export function useSetAllocations(saleId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: SetAllocationsBody) => setAllocations(saleId, body),
    onSuccess: () => refreshAfterSaleSplit(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function usePurchaseSplit(ticketId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: splitKeys.purchaseSplit(ticketId),
    queryFn: ({ signal }) => fetchPurchaseSplit(ticketId, signal),
    enabled,
  });
}

export function useRegisterPurchaseSplit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerPurchaseSplit,
    onSuccess: () => refreshAfterPurchaseSplit(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function usePurchaseTickets(params: PurchaseTicketParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: splitKeys.purchaseTickets(params),
    queryFn: ({ signal }) => fetchPurchaseTickets(params, signal),
    enabled,
  });
}

export function useFixPurchase(purchaseId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: FixPurchaseBody) => fixPurchase(purchaseId, body),
    onSuccess: () => refreshAfterPurchaseSplit(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useLinkPurchaseTicket(purchaseId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: LinkPurchaseBody) => linkPurchaseTicket(purchaseId, body),
    onSuccess: () => refreshAfterPurchaseSplit(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
