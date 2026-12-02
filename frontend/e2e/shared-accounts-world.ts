import { aTitle, aTransaction, anAccount, anInstallment, aCategory, ACCOUNT_ID, TITLE_ID, aSettlement } from "@/features/finance/test/factories";
import { aCompany, errorBody, pageOf } from "@/test/factories";

import { signedIn, type Handlers, type Reply } from "./support/mock-api";

export const OTHER = "Fazenda São Carlos";
export const LINK_ID = "5a000000-0000-4000-8000-000000000001";
export const OFFERED_ID = "ac000000-0000-4000-8000-0000000000c1";
export const PAYMENT_ID = "1c000000-0000-4000-8000-000000000001";
export const CARD_OFFER = { account_id: OFFERED_ID, account_name: "Cartão SCVC", company_name: OTHER };

export const ownerCompany = aCompany({ id: "c1", name: "Cerealista Pioneiro" });
export const farmOwned = aCompany({
  id: "c2",
  name: OTHER,
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "owner", permissions: [], effective_permissions: [] },
});

export function memberOf(permissions: string[]) {
  return aCompany({
    id: "c1",
    name: "Cerealista Pioneiro",
    membership: { member_id: "m9", role: "restricted", permissions, effective_permissions: permissions },
  });
}

export const failure = (status: number, code: string, message: string, field?: string): Reply => ({
  status,
  body: errorBody(code, message, field),
});

export function link(overrides: Record<string, unknown> = {}) {
  return {
    id: LINK_ID,
    other_company: { name: OTHER },
    shared_owner: true,
    created_at: "2026-11-11T17:00:00Z",
    offered_by_us: [] as { account_id: string; account_name: string }[],
    offered_to_us: [{ account_id: OFFERED_ID, account_name: "Cartão SCVC" }],
    ...overrides,
  };
}

export const SICREDI = anAccount();
export const payable = aTitle({ installments: [anInstallment()] });

export function baseHandlers(companies = [ownerCompany, farmOwned], extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /accounts": () => ({ status: 200, body: pageOf([SICREDI]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: SICREDI } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /titles": () => ({
      status: 200,
      body: { data: [payable], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 184000, overdue_amount: 0 } } },
    }),
    "GET /titles/*": () => ({ status: 200, body: { data: payable } }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

export { aSettlement, aTransaction, ACCOUNT_ID, TITLE_ID, anInstallment, aTitle };
