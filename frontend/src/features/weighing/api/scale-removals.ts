import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { scaleReviewKeys } from "./keys";
import { scaleB3Client, settleTicket, type ScaleRemovalBody } from "./scale-changes";
import type { Ticket } from "./tickets";

export type ScaleRemovalData = components["schemas"]["ScaleRemovalData"];
export type ScaleRemovalStatus = components["schemas"]["ScaleRemovalStatusData"];
export type RemovalOutcome = components["schemas"]["RemovalOutcomeData"];
export type DeletionReason = components["schemas"]["DeletionReasonData"];
export type ScaleReviewSummary = components["schemas"]["ScaleReviewSummaryData"];
export type ScaleRemovalEvent = components["schemas"]["ScaleRemovalEventData"];

export type TicketLinkKind =
  | "nfe"
  | "sale"
  | "withdrawal"
  | "freight"
  | "service_contract"
  | "harvest_closing"
  | "closed_harvest"
  | "title";

export type TicketLinkDetail = {
  contract_id?: string | null;
  contract_number?: string | null;
  fixation_ids?: string[] | null;
  title_id?: string | null;
  title_amount_cents?: number | null;
  title_settled_cents?: number | null;
  number?: string | null;
  series?: string | null;
  status?: string | null;
};

export type TicketLink = {
  kind: TicketLinkKind | (string & {});
  reference: string | null;
  record_id: string | null;
  detail: TicketLinkDetail | null;
};

export type ScaleRemoval = Omit<ScaleRemovalData, "reasons"> & {
  reasons: readonly string[];
  links?: TicketLink[];
};

export type ScaleRemovalReasonInput = { reason: DeletionReason; note?: string; redo_ticket_id?: string };

export const HELD_STATUSES: readonly ScaleRemovalStatus[] = ["open", "reverting", "in_review", "excluded"];

export function removalOf(ticket: Pick<Ticket, "scale_removal">): ScaleRemoval | null {
  return ticket.scale_removal;
}

export function linksOf(ticket: Pick<Ticket, "scale_removal">): readonly TicketLink[] {
  return removalOf(ticket)?.links ?? [];
}

export function isHeldAtScale(ticket: Pick<Ticket, "scale_removal">): boolean {
  const removal = ticket.scale_removal;
  return removal !== null && HELD_STATUSES.includes(removal.status);
}

export function bodyOf(input: ScaleRemovalReasonInput | undefined): ScaleRemovalBody {
  if (!input) return {};
  if (input.reason === "other") return { reason: input.reason, note: input.note ?? null };
  if (input.reason === "wrong_weight_redone" && input.redo_ticket_id) {
    return { reason: input.reason, redo_ticket_id: input.redo_ticket_id };
  }
  return { reason: input.reason };
}

export async function fetchScaleReviewSummary(signal?: AbortSignal): Promise<ScaleReviewSummary> {
  return dataOf(await api.GET("/scale-reviews/summary", { signal })).data;
}

export async function setScaleRemovalReason(id: string, input: ScaleRemovalReasonInput): Promise<Ticket> {
  return dataOf(
    await scaleB3Client.PUT("/tickets/{id}/scale-removal/reason", { params: { path: { id } }, body: bodyOf(input) }),
  ).data;
}

export async function keepScaleRemoval(id: string, input?: ScaleRemovalReasonInput): Promise<Ticket> {
  return dataOf(
    await scaleB3Client.POST("/tickets/{id}/scale-removal/keep", { params: { path: { id } }, body: bodyOf(input) }),
  ).data;
}

export async function revertScaleRemoval(id: string, input?: ScaleRemovalReasonInput): Promise<Ticket> {
  return dataOf(
    await scaleB3Client.POST("/tickets/{id}/scale-removal/revert", { params: { path: { id } }, body: bodyOf(input) }),
  ).data;
}

export const SUMMARY_REFRESH_MS = 60_000;

export function scaleReviewSummaryQueryOptions() {
  return queryOptions({
    queryKey: scaleReviewKeys.summary(),
    queryFn: ({ signal }) => fetchScaleReviewSummary(signal),
  });
}

export function useScaleReviewSummary() {
  return useQuery({ ...scaleReviewSummaryQueryOptions(), refetchInterval: SUMMARY_REFRESH_MS });
}

type DecisionVariables = { id: string; input?: ScaleRemovalReasonInput };

export function useSetScaleRemovalReason() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: ScaleRemovalReasonInput }) => setScaleRemovalReason(id, input),
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}

export function useKeepScaleRemoval() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: DecisionVariables) => keepScaleRemoval(id, input),
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}

export function useRevertScaleRemoval() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: DecisionVariables) => revertScaleRemoval(id, input),
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}
