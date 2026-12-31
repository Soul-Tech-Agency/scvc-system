import type { components } from "@/lib/api/schema";

export const MANUAL_APPROVAL_OFFERED: boolean = false;

type Schemas = components["schemas"];

export type TicketOrigin = Schemas["TicketOriginData"];
export type ManualReason = Schemas["ManualReasonData"];
export type ManualInfo = Schemas["TicketManualData"];
export type ManualPartners = Schemas["ManualPartnersBody"];
export type ManualTicketBody = Schemas["RegisterManualTicketBody"];
export type DuplicateCheckBody = Schemas["DuplicateCheckBody"];
export type DuplicateMatch = Schemas["DuplicateMatchData"];
export type DuplicateCheck = Schemas["DuplicateCheckData"];

export const MANUAL_REASONS: readonly ManualReason[] = ["scale_down", "other_scale", "paper_ticket", "other"];

type ManualFields = Pick<Schemas["TicketData"], "origin" | "manual">;

export function manualOf(ticket: ManualFields): ManualInfo | null {
  return ticket.manual;
}

export function isManualTicket(ticket: ManualFields): boolean {
  return ticket.origin === "manual" || ticket.manual !== null;
}
