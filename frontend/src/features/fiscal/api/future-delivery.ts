import { useQuery } from "@tanstack/react-query";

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

export async function fetchFutureDelivery(id: string, signal?: AbortSignal): Promise<FutureDelivery> {
  const sale = dataOf(await api.GET("/invoices/{id}/future-delivery", { params: { path: { id } }, signal })).data;
  const link = sale.link_suggestion;
  return link && !(await isInForce(link, signal)) ? { ...sale, link_suggestion: null } : sale;
}

export function useFutureDelivery(id: string) {
  return useQuery({
    queryKey: [...invoiceKeys.detail(id), "future-delivery"] as const,
    queryFn: ({ signal }) => fetchFutureDelivery(id, signal),
    retry: false,
    gcTime: 0,
  });
}
