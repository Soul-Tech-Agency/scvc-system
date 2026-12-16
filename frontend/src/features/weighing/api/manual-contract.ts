import type { components } from "@/lib/api/schema";

type TicketData = components["schemas"]["TicketData"];
type ErrorBody = components["schemas"]["ErrorBody"];
type Direction = components["schemas"]["DirectionData"];

export type TicketOrigin = "scale" | "manual";
export type ManualReason = "scale_down" | "other_scale" | "paper_ticket" | "other";

export const MANUAL_REASONS: readonly ManualReason[] = ["scale_down", "other_scale", "paper_ticket", "other"];

export type ManualInfo = {
  number: number;
  reason: ManualReason;
  reason_text: string | null;
  source_document: string | null;
  created_by_user_id: string | null;
  created_by_name: string | null;
  via_assistant: boolean;
};

export type ManualTicketFields = {
  origin: TicketOrigin;
  manual: ManualInfo | null;
};

export type ManualPartners = {
  producer?: string | null;
  customer?: string | null;
  carrier?: string | null;
  driver?: string | null;
  grain_merchant?: string | null;
};

export type ManualTicketBody = {
  direction: Direction;
  product_id: string;
  partners: ManualPartners;
  own_stock: boolean;
  harvest_id: string | null;
  gross_weight_kg: number;
  tare_weight_kg: number;
  first_weighing_at?: string;
  second_weighing_at: string;
  tractor_plate?: string;
  trailer_plates?: string[];
  reason: ManualReason;
  reason_text?: string;
  source_document?: string;
  weight_confirmed: boolean;
};

export type DuplicateCheckBody = {
  tractor_plate: string;
  direction: Direction;
  second_weighing_at: string;
};

export type DuplicateMatch = {
  id: string;
  code: string;
  origin: TicketOrigin;
  second_weighing_at: string;
};

export type DuplicateCheck = {
  count: number;
  matches?: DuplicateMatch[];
};

export type ManualUpdateFields = {
  product_id?: string;
  partners?: ManualPartners;
  own_stock?: boolean;
  source_document?: string | null;
  weight_confirmed?: boolean;
};

export type ManualListParams = {
  origin?: TicketOrigin;
};

type Json<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };
type NoParameters = { query?: never; header?: never; path?: never; cookie?: never };
type PostOnly<TBody, TAnswer, TStatus extends number> = {
  parameters: NoParameters;
  get?: never;
  put?: never;
  post: {
    parameters: NoParameters;
    requestBody: { content: { "application/json": TBody } };
    responses: { [status in TStatus]: Json<{ data: TAnswer }> } & {
      400: Json<ErrorBody>;
      401: Json<ErrorBody>;
      403: Json<ErrorBody>;
      404: Json<ErrorBody>;
      422: Json<ErrorBody>;
      429: Json<ErrorBody>;
    };
  };
  delete?: never;
  options?: never;
  head?: never;
  patch?: never;
  trace?: never;
};

export type ManualPaths = {
  "/manual-tickets": PostOnly<ManualTicketBody, TicketData & ManualTicketFields, 201>;
  "/manual-tickets/duplicate-check": PostOnly<DuplicateCheckBody, DuplicateCheck, 200>;
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isReason(value: unknown): value is ManualReason {
  return MANUAL_REASONS.some((reason) => reason === value);
}

function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

export function manualOf(ticket: object): ManualInfo | null {
  if (!("manual" in ticket)) return null;
  const value = ticket.manual;
  if (!isRecord(value) || typeof value.number !== "number" || !isReason(value.reason)) return null;
  return {
    number: value.number,
    reason: value.reason,
    reason_text: text(value.reason_text),
    source_document: text(value.source_document),
    created_by_user_id: text(value.created_by_user_id),
    created_by_name: text(value.created_by_name),
    via_assistant: value.via_assistant === true,
  };
}

export function isManualTicket(ticket: object): boolean {
  if ("origin" in ticket && ticket.origin === "manual") return true;
  return manualOf(ticket) !== null;
}
