import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { SharedPaths } from "../api/shared-accounts";
import type { components } from "@/lib/api/shared-accounts-contract";

export const sharedHttp = createOpenApiHttp<SharedPaths>({ baseUrl: API_URL });

type Link = components["schemas"]["SharingLink"];

export const LINK_ID = "5a000000-0000-4000-8000-000000000001";
export const OFFERED_ID = "ac000000-0000-4000-8000-0000000000c1";
export const PAYMENT_ID = "1c000000-0000-4000-8000-000000000001";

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

export function serveOffered(rows: components["schemas"]["OfferedAccount"][]): void {
  server.use(sharedHttp.get("/offered-accounts", ({ response }) => response(200).json({ data: rows })));
}

export const CARD_OFFER = { account_id: OFFERED_ID, account_name: "Cartão SCVC", company_name: "Fazenda São Carlos" };
