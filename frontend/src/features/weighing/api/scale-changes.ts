import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { scaleReviewKeys, ticketKeys } from "./keys";
import type { TicketLink } from "./scale-removals";
import { fetchTickets, type Ticket, type TicketCorrection, type TicketListParams } from "./tickets";

export type FieldChange = components["schemas"]["FieldChangeData"];

export type ScaleChangeStatus =
  | "open"
  | "in_review"
  | "reverting"
  | "applied"
  | "declined"
  | "superseded"
  | (string & {});

export type ScalePerson = { user_id: string; name: string | null };

export type ScaleChange = {
  id: string;
  status: ScaleChangeStatus;
  detected_at: string;
  changed_at_scale_at: string | null;
  reasons: readonly string[];
  changes: readonly FieldChange[];
  links?: readonly TicketLink[];
  links_checked_at: string | null;
  automatic: boolean;
  reversed_at: string | null;
  applied_at: string | null;
  resolved_at: string | null;
  resolved_by: ScalePerson | null;
  decision_reason: string | null;
  closed_month?: string | null;
};

export type ScaleRedoActor = { kind: "system" | "user" | (string & {}); user_id: string | null; name: string | null };

export type ScaleRedo = {
  id: string;
  role: "old" | "new";
  status: "suggested" | "confirmed" | "rejected";
  other_ticket_id: string;
  other_scale_code: string;
  difference_kg: string;
  matched_on: readonly string[];
  paired_at: string;
  confirmed_by: ScaleRedoActor | null;
  other_removed_at?: string | null;
  rejected_at?: string | null;
  rejected_by?: ScalePerson | null;
};

export type ScaleRedoCandidate = { ticket_id: string; scale_code: string; difference_kg: string };

export type CorrectionSource = "user" | "scale" | "scale_transport" | "scale_redo";

export type ScaleCorrection = Omit<TicketCorrection, "source" | "changes" | "scale_change_id"> & {
  source?: CorrectionSource | null;
  changes?: readonly FieldChange[] | null;
  scale_change_id?: string | null;
};

export type ScaleTicket = Omit<
  Ticket,
  "corrections" | "scale_change" | "scale_changes" | "scale_redos" | "scale_redo_candidates"
> & {
  corrections: readonly ScaleCorrection[];
  scale_change?: ScaleChange | null;
  scale_changes?: readonly ScaleChange[];
  scale_redos?: readonly ScaleRedo[];
  scale_redo_candidates?: readonly ScaleRedoCandidate[];
};

export type ScaleRemovalBody = { reason?: string | null; note?: string | null; redo_ticket_id?: string | null };

type PathId = { query?: never; header?: never; path: { id: string }; cookie?: never };
type ErrorContent = {
  headers: { [name: string]: unknown };
  content: { "application/json": { error: { code: string; message: string; field: string | null } } };
};
type TicketAnswer = {
  200: { headers: { [name: string]: unknown }; content: { "application/json": { data: Ticket } } };
  403: ErrorContent;
  404: ErrorContent;
  409: ErrorContent;
  422: ErrorContent;
};
type BodyRoute = {
  parameters: PathId;
  requestBody: { content: { "application/json": ScaleRemovalBody } };
  responses: TicketAnswer;
};
type DecisionRoute = {
  parameters: PathId;
  requestBody: { content: { "application/json": components["schemas"]["ScaleChangeDecisionBody"] } };
  responses: TicketAnswer;
};
type EmptyRoute = { parameters: PathId; requestBody?: never; responses: TicketAnswer };

export type ScaleB3Paths = {
  "/tickets/{id}/scale-removal/reason": { parameters: PathId; put: BodyRoute };
  "/tickets/{id}/scale-removal/revert": { parameters: PathId; post: BodyRoute };
  "/tickets/{id}/scale-removal/keep": { parameters: PathId; post: BodyRoute };
  "/tickets/{id}/scale-change/apply": { parameters: PathId; post: DecisionRoute };
  "/tickets/{id}/scale-change/decline": { parameters: PathId; post: DecisionRoute };
  "/scale-redos/{id}/reject": { parameters: PathId; post: EmptyRoute };
};

export const scaleB3Client = createApiClient<ScaleB3Paths>(API_BASE_URL);

function scaleTicket(ticket: Pick<Ticket, "corrections"> & object): Partial<ScaleTicket> {
  return ticket;
}

export function changeOf(ticket: Pick<Ticket, "corrections">): ScaleChange | null {
  return scaleTicket(ticket).scale_change ?? null;
}

export function changesOf(ticket: Pick<Ticket, "corrections">): readonly ScaleChange[] {
  return scaleTicket(ticket).scale_changes ?? [];
}

export function allRedosOf(ticket: Pick<Ticket, "corrections">): readonly ScaleRedo[] {
  return scaleTicket(ticket).scale_redos ?? [];
}

export function redosOf(ticket: Pick<Ticket, "corrections">): readonly ScaleRedo[] {
  return allRedosOf(ticket).filter((redo) => redo.status !== "rejected");
}

export function candidatesOf(ticket: Pick<Ticket, "corrections">): readonly ScaleRedoCandidate[] {
  return scaleTicket(ticket).scale_redo_candidates ?? [];
}

export function correctionsOf(ticket: Pick<Ticket, "corrections">): readonly ScaleCorrection[] {
  return scaleTicket(ticket).corrections ?? [];
}

export function sourceOf(correction: ScaleCorrection): CorrectionSource {
  return correction.source ?? (correction.user_id === null ? "scale" : "user");
}

export function oldRedoOf(ticket: Pick<Ticket, "corrections">): ScaleRedo | null {
  return redosOf(ticket).find((redo) => redo.role === "old") ?? null;
}

export function isChangeInReview(ticket: Pick<Ticket, "corrections">): boolean {
  return changeOf(ticket)?.status === "in_review";
}

type ChangeDecision = { id: string; reason: string };

export async function applyScaleChange({ id, reason }: ChangeDecision): Promise<Ticket> {
  return dataOf(
    await scaleB3Client.POST("/tickets/{id}/scale-change/apply", { params: { path: { id } }, body: { reason } }),
  ).data;
}

export async function declineScaleChange({ id, reason }: ChangeDecision): Promise<Ticket> {
  return dataOf(
    await scaleB3Client.POST("/tickets/{id}/scale-change/decline", { params: { path: { id } }, body: { reason } }),
  ).data;
}

export async function rejectScaleRedo(id: string): Promise<Ticket> {
  return dataOf(await scaleB3Client.POST("/scale-redos/{id}/reject", { params: { path: { id } } })).data;
}

export function settleTicket(queryClient: QueryClient, ticket: Ticket) {
  queryClient.setQueryData(ticketKeys.detail(ticket.id), ticket);
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: ticketKeys.counts() }),
    queryClient.invalidateQueries({ queryKey: ticketKeys.details() }),
    queryClient.invalidateQueries({ queryKey: scaleReviewKeys.all }),
  ]);
}

export function useApplyScaleChange() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: applyScaleChange,
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}

export function useDeclineScaleChange() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: declineScaleChange,
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}

export function useRejectScaleRedo() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (redoId: string) => rejectScaleRedo(redoId),
    onSuccess: (ticket) => settleTicket(queryClient, ticket),
  });
}

export const REDO_TARGETS_PAGE = 10;

export function redoTargetParams(scaleId: string, search: string): TicketListParams {
  return { scale_id: scaleId, search, scale_redo_target: true, per_page: REDO_TARGETS_PAGE };
}

export function useRedoTargets(scaleId: string | null, search: string, enabled: boolean) {
  const params = redoTargetParams(scaleId ?? "", search);
  return useQuery({
    queryKey: ticketKeys.list(params),
    queryFn: ({ signal }) => fetchTickets(params, signal),
    enabled: enabled && scaleId !== null && search.trim().length > 0,
    placeholderData: keepPreviousData,
  });
}
