import { skipToken, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { invoiceKeys } from "@/lib/records/invoices";

import { undoneText } from "./operations";

export type FutureDelivery = components["schemas"]["FutureDeliveryData"];
type PurchaseLink = components["schemas"]["FutureDeliveryLinkData"];

async function isInForce({ kind, id }: PurchaseLink, signal?: AbortSignal): Promise<boolean> {
  const init = { params: { path: { id } }, signal };
  try {
    const { status } =
      kind === "purchase"
        ? dataOf(await api.GET("/purchases/{id}", init)).data
        : dataOf(await api.GET("/input-purchases/{id}", init)).data;
    return undoneText(status) === "";
  } catch {
    return false;
  }
}

async function fetchFutureDelivery(id: string, signal?: AbortSignal): Promise<FutureDelivery> {
  return dataOf(await api.GET("/invoices/{id}/future-delivery", { params: { path: { id } }, signal })).data;
}

export function useFutureDelivery(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  const queryKey = [...invoiceKeys.detail(id), "future-delivery"] as const;
  const sale = useQuery({
    queryKey,
    queryFn: ({ signal }) => fetchFutureDelivery(id, signal),
    enabled,
    retry: false,
    gcTime: 0,
  });
  const link = sale.data?.link_suggestion ?? null;
  const inForce = useQuery({
    queryKey: [...queryKey, link?.id ?? null] as const,
    queryFn: link ? ({ signal }) => isInForce(link, signal) : skipToken,
    gcTime: 0,
  });
  return {
    sale: sale.data,
    samePurchase: inForce.data ? link : null,
    isLoading: sale.isLoading || inForce.isLoading,
  };
}
