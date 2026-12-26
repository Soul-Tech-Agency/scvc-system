import { http as sharedHttp } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { components } from "@/lib/api/schema";

export { sharedHttp };
export { PAYMENT_ID } from "./card-payment";

type Link = components["schemas"]["SharingLinkData"];

export const LINK_ID = "5a000000-0000-4000-8000-000000000001";
export const OFFERED_ID = "ac000000-0000-4000-8000-0000000000c1";

export function aLink(overrides: Partial<Link> = {}): Link {
  return {
    id: LINK_ID,
    other_company: { name: "Fazenda São Carlos" },
    shared_owner: true,
    created_at: "2026-11-11T17:00:00Z",
    offered_by_us: [],
    offered_to_us: [{ account_id: OFFERED_ID, account_name: "Cartão SCVC" }],
    ...overrides,
  };
}

export function failure(status: number, code: string, message: string, field?: string): Response {
  return Response.json({ error: { code, message, ...(field ? { field } : {}) } }, { status });
}

export function serveLinks(rows: Link[]): void {
  server.use(sharedHttp.get("/sharing-links", ({ response }) => response(200).json({ data: rows })));
}

export function serveOffered(rows: components["schemas"]["OfferedAccountData"][]): void {
  server.use(sharedHttp.get("/offered-accounts", ({ response }) => response(200).json({ data: rows })));
}

export const CARD_OFFER = { account_id: OFFERED_ID, account_name: "Cartão SCVC", company_name: "Fazenda São Carlos", credit_card: false };

export const CREDIT_OFFER = {
  account_id: OFFERED_ID,
  account_name: "Cartão Exemplo",
  company_name: "Fazenda Modelo",
  credit_card: true,
};

export { aCardPayment } from "./card-payment";
