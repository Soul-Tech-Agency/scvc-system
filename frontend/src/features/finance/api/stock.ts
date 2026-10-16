import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { movementKeys, type MovementListParams } from "@/lib/records/movements";

import { financeTicketKeys } from "./keys";

export type MovementPage = components["schemas"]["MovementListBody"];
export type Ticket = components["schemas"]["TicketData"];

export const OPERATION_MOVEMENTS_PAGE_SIZE = 100;
export const TICKET_LOOKUP_PAGE_SIZE = 20;

export function operationMovementParams(
  origin: MovementListParams["origin"],
  originId: string,
): MovementListParams {
  return { origin, origin_id: originId, page: 1, per_page: OPERATION_MOVEMENTS_PAGE_SIZE };
}

export async function fetchOperationMovements(
  params: MovementListParams,
  signal?: AbortSignal,
): Promise<MovementPage> {
  return dataOf(await api.GET("/movements", { params: { query: params }, signal }));
}

export function operationMovementsQueryOptions(params: MovementListParams) {
  return queryOptions({
    queryKey: movementKeys.list(params),
    queryFn: ({ signal }) => fetchOperationMovements(params, signal),
  });
}

export async function fetchTicketsByCode(code: string, signal?: AbortSignal): Promise<Ticket[]> {
  const result = await api.GET("/tickets", {
    params: { query: { scale_code: code, page: 1, per_page: TICKET_LOOKUP_PAGE_SIZE } },
    signal,
  });
  return dataOf(result).data;
}

export async function fetchTicket(id: string, signal?: AbortSignal): Promise<Ticket> {
  return dataOf(await api.GET("/tickets/{id}", { params: { path: { id } }, signal })).data;
}

export function ticketsByCodeQueryOptions(code: string) {
  return queryOptions({
    queryKey: financeTicketKeys.byCode(code),
    queryFn: ({ signal }) => fetchTicketsByCode(code, signal),
    staleTime: 0,
  });
}

export function ticketQueryOptions(id: string) {
  return queryOptions({
    queryKey: financeTicketKeys.detail(id),
    queryFn: ({ signal }) => fetchTicket(id, signal),
  });
}
