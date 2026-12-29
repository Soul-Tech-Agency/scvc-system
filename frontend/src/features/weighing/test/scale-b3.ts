import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";

import type { ScaleB3Paths, ScaleChange, ScaleRedo, ScaleTicket } from "../api/scale-changes";
import type { Ticket } from "../api/tickets";
import { aTicket } from "./factories";

export const b3Http = createOpenApiHttp<ScaleB3Paths>({ baseUrl: API_URL });

export const OLD_ID = "01960000-0000-7000-8000-000000000e01";
export const NEW_ID = "01960000-0000-7000-8000-000000000e02";
export const REDO_ID = "01960000-0000-7000-8000-000000000f91";

export function aScaleChange(overrides: Partial<ScaleChange> = {}): ScaleChange {
  return {
    id: "01960000-0000-7000-8000-000000000c91",
    status: "in_review",
    detected_at: "2026-12-03T17:25:00Z",
    changed_at_scale_at: "2026-12-03T17:20:00Z",
    reasons: ["producer_change"],
    changes: [
      {
        field: "participants.producer",
        before: { alias_id: "a1", external_id: "15", name: "Beltrano Exemplo" },
        after: { alias_id: "a2", external_id: "16", name: "Ciclano Exemplo" },
      },
      { field: "gross_weight_kg", before: "34300", after: "34180" },
    ],
    links: [],
    links_checked_at: "2026-12-03T17:26:00Z",
    automatic: false,
    reversed_at: null,
    applied_at: null,
    resolved_at: null,
    resolved_by: null,
    decision_reason: null,
    ...overrides,
  };
}

export function aScaleRedo(overrides: Partial<ScaleRedo> = {}): ScaleRedo {
  return {
    id: REDO_ID,
    role: "old",
    status: "suggested",
    other_ticket_id: NEW_ID,
    other_scale_code: "48214",
    difference_kg: "120",
    matched_on: ["tractor_plate"],
    paired_at: "2026-12-03T14:00:00Z",
    confirmed_by: null,
    other_removed_at: null,
    rejected_at: null,
    rejected_by: null,
    ...overrides,
  };
}

export function aB3Ticket(overrides: Partial<ScaleTicket> = {}): Ticket {
  const ticket: ScaleTicket = { ...aTicket(), ...overrides };
  return ticket as unknown as Ticket;
}
