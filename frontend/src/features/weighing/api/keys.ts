import type { operations } from "@/lib/api/schema";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";

import type { DuplicateCheckBody } from "../lib/manual-ticket";

export type ScaleListParams = NonNullable<operations["weighing_scale_list"]["parameters"]["query"]>;
export type TicketListParams = NonNullable<operations["weighing_ticket_list"]["parameters"]["query"]>;
export type RefusedTicketListParams = NonNullable<
  operations["weighing_ticket_refused_list"]["parameters"]["query"]
>;
export type ParticipantAliasListParams = NonNullable<
  operations["weighing_participant_alias_list"]["parameters"]["query"]
>;
export type ProductAliasListParams = NonNullable<
  operations["weighing_product_alias_list"]["parameters"]["query"]
>;
export type DiscountAliasListParams = NonNullable<
  operations["weighing_discount_alias_list"]["parameters"]["query"]
>;

const ROOT = ["weighing"] as const;

export const weighingKeys = {
  all: ROOT,
};

export const scaleProgramKeys = {
  all: [...ROOT, "scale-program"] as const,
};

export const scaleKeys = {
  all: [...ROOT, "scales"] as const,
  lists: () => [...scaleKeys.all, "list"] as const,
  list: (params: ScaleListParams) => [...scaleKeys.lists(), params] as const,
  details: () => [...scaleKeys.all, "detail"] as const,
  detail: (id: string) => [...scaleKeys.details(), id] as const,
};

export const ticketKeys = {
  all: [...ROOT, "tickets"] as const,
  lists: () => [...ticketKeys.all, "list"] as const,
  list: (params: TicketListParams) => [...ticketKeys.lists(), params] as const,
  refused: (params: RefusedTicketListParams) => [...ticketKeys.lists(), "refused", params] as const,
  counts: () => [...ticketKeys.all, "count"] as const,
  count: (status: string) => [...ticketKeys.counts(), status] as const,
  details: () => [...ticketKeys.all, "detail"] as const,
  detail: (id: string) => [...ticketKeys.details(), id] as const,
  links: (id: string) => [...ticketKeys.all, "links", id] as const,
  entryReversal: (movementId: string) => [...ticketKeys.all, "entry-reversal", movementId] as const,
  coveringExits: (id: string) => [...ticketKeys.all, "covering-exits", id] as const,
};

export const openTicketKeys = {
  all: [...ROOT, "open-tickets"] as const,
};

export const manualTicketKeys = {
  all: [...ROOT, "manual-tickets"] as const,
  duplicates: (body: DuplicateCheckBody) => [...manualTicketKeys.all, "duplicates", body] as const,
};

export const scaleReviewKeys = {
  all: [...ROOT, "scale-reviews"] as const,
  summary: () => SCALE_REVIEW_SUMMARY_KEY,
};

export const participantAliasKeys = {
  all: [...ROOT, "participant-aliases"] as const,
  lists: () => [...participantAliasKeys.all, "list"] as const,
  list: (params: ParticipantAliasListParams) => [...participantAliasKeys.lists(), params] as const,
  details: () => [...participantAliasKeys.all, "detail"] as const,
  detail: (id: string) => [...participantAliasKeys.details(), id] as const,
};

export const productAliasKeys = {
  all: [...ROOT, "product-aliases"] as const,
  lists: () => [...productAliasKeys.all, "list"] as const,
  list: (params: ProductAliasListParams) => [...productAliasKeys.lists(), params] as const,
  details: () => [...productAliasKeys.all, "detail"] as const,
  detail: (id: string) => [...productAliasKeys.details(), id] as const,
};

export const discountAliasKeys = {
  all: [...ROOT, "discount-aliases"] as const,
  lists: () => [...discountAliasKeys.all, "list"] as const,
  list: (params: DiscountAliasListParams) => [...discountAliasKeys.lists(), params] as const,
  details: () => [...discountAliasKeys.all, "detail"] as const,
  detail: (id: string) => [...discountAliasKeys.details(), id] as const,
  received: (id: string) => [...discountAliasKeys.all, "received", id] as const,
  receivedWith: (id: string, moisture: boolean) => [...discountAliasKeys.received(id), moisture] as const,
};

export const responsibleKeys = {
  all: [...ROOT, "responsibles"] as const,
};
