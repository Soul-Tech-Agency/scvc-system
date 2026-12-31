import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { formatDate, formatMoney } from "@/lib/formatters";
import type { InvoiceOperation } from "@/lib/records/invoices";

import { OPERATION_READ_PERMISSIONS } from "../lib/labels";

export type Sale = components["schemas"]["SaleData"];
export type Purchase = components["schemas"]["PurchaseData"];
export type InputPurchase = components["schemas"]["InputPurchaseData"];
export type Freight = components["schemas"]["FreightData"];

export const RECENT_OPERATIONS = 50;

export type OperationOption = {
  id: string;
  label: string;
  description: string;
  summary: string;
};

export const operationKeys = {
  all: ["fiscal-operations"] as const,
  recent: (kind: InvoiceOperation) => [...operationKeys.all, kind, "recent"] as const,
  detail: (kind: InvoiceOperation, id: string) => [...operationKeys.all, kind, "detail", id] as const,
  tickets: (direction: string, partnerId: string | null, search: string) =>
    [...operationKeys.all, "tickets", direction, partnerId, search] as const,
  ofTicket: (ticketId: string) => [...operationKeys.all, "sale", "ticket", ticketId] as const,
};

function partnerText(name: string | null | undefined): string {
  return name ? ` · ${name}` : "";
}

function productText(prefix: string, product: string | null | undefined): string {
  return product ? `${prefix} de ${product}` : prefix;
}

const UNDONE: Readonly<Record<string, string>> = { canceled: " · Cancelada", reverted: " · Desfeita" };

export function undoneText(status: string): string {
  return UNDONE[status] ?? "";
}

function stands({ status }: { status: string }): boolean {
  return undoneText(status) === "";
}

function describe(date: string, value: number | null | undefined): string {
  const day = formatDate(date);
  return value == null ? day : `${day} · ${formatMoney(value)}`;
}

function option(id: string, label: string, date: string, value: number | null | undefined): OperationOption {
  const description = describe(date, value);
  return { id, label, description, summary: `${label} · ${formatDate(date)}` };
}

export function saleOption(sale: Sale): OperationOption {
  return option(
    sale.id,
    `${productText("Venda", sale.product_name)}${partnerText(sale.buyer_name)}${undoneText(sale.status)}`,
    sale.sold_on,
    sale.value,
  );
}

export function purchaseOption(purchase: Purchase): OperationOption {
  return option(
    purchase.id,
    `${productText("Compra", purchase.product_name)}${partnerText(purchase.producer_name)}${undoneText(purchase.status)}`,
    purchase.purchased_on,
    purchase.value,
  );
}

export function inputPurchaseOption(purchase: InputPurchase): OperationOption {
  return option(
    purchase.id,
    `Compra de insumos${partnerText(purchase.supplier_name)}${undoneText(purchase.status)}`,
    purchase.purchased_on,
    purchase.total,
  );
}

export function freightOption(freight: Freight): OperationOption {
  return option(
    freight.id,
    `Frete${partnerText(freight.carrier_name)}`,
    freight.created_at,
    freight.title_amount ?? freight.informed_value,
  );
}

const RECENT = { page: 1, per_page: RECENT_OPERATIONS };

export async function fetchRecentOperations(
  kind: InvoiceOperation,
  signal?: AbortSignal,
): Promise<OperationOption[]> {
  const init = { params: { query: RECENT }, signal };
  switch (kind) {
    case "sale":
      return dataOf(await api.GET("/sales", init)).data.filter(stands).map(saleOption);
    case "purchase":
      return dataOf(await api.GET("/purchases", init)).data.filter(stands).map(purchaseOption);
    case "input_purchase":
      return dataOf(await api.GET("/input-purchases", init)).data.filter(stands).map(inputPurchaseOption);
    case "freight":
      return dataOf(await api.GET("/freights", init)).data.map(freightOption);
  }
}

export async function fetchSale(id: string, signal?: AbortSignal): Promise<Sale> {
  return dataOf(await api.GET("/sales/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchOperation(
  kind: InvoiceOperation,
  id: string,
  signal?: AbortSignal,
): Promise<OperationOption> {
  const init = { params: { path: { id } }, signal };
  switch (kind) {
    case "sale":
      return saleOption(await fetchSale(id, signal));
    case "purchase":
      return purchaseOption(dataOf(await api.GET("/purchases/{id}", init)).data);
    case "input_purchase":
      return inputPurchaseOption(dataOf(await api.GET("/input-purchases/{id}", init)).data);
    case "freight":
      return freightOption(dataOf(await api.GET("/freights/{id}", init)).data);
  }
}

export function useRecentOperations(kind: InvoiceOperation | null, { enabled = true } = {}) {
  return useQuery({
    queryKey: operationKeys.recent(kind ?? "sale"),
    queryFn: ({ signal }) => fetchRecentOperations(kind ?? "sale", signal),
    enabled: enabled && kind !== null,
  });
}

export function useOperation(kind: InvoiceOperation | null, id: string | null, { enabled = true } = {}) {
  const canRead = useCan(OPERATION_READ_PERMISSIONS[kind ?? "sale"]);
  return useQuery({
    queryKey: operationKeys.detail(kind ?? "sale", id ?? ""),
    queryFn: ({ signal }) => fetchOperation(kind ?? "sale", id ?? "", signal),
    enabled: enabled && kind !== null && id !== null && canRead,
  });
}

export function useSaleBuyer(saleId: string | null, { enabled = true } = {}) {
  const canRead = useCan("sale:read");
  return useQuery({
    queryKey: [...operationKeys.detail("sale", saleId ?? ""), "buyer"] as const,
    queryFn: ({ signal }) => fetchSale(saleId ?? "", signal),
    select: (sale) => ({ id: sale.buyer_id, name: sale.buyer_name, ticketId: sale.ticket_id }),
    enabled: enabled && saleId !== null && canRead,
  });
}
