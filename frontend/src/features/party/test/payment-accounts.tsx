import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { aCompany, aPartner, aPartnerDetail, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, renderInCompany } from "@/test/render";

type PaymentAccountData = components["schemas"]["PaymentAccountData"];
type PartnerData = components["schemas"]["PartnerData"];

export const PARTNER = aPartner();
export const PARTNER_ID = PARTNER.id;
export const USER = aUser();
export const COMPANY = aCompany();

export function aPixAccount(overrides: Partial<PaymentAccountData> = {}): PaymentAccountData {
  return {
    id: "01960000-0000-7000-8000-0000000000c1",
    partner_id: PARTNER_ID,
    method: "pix",
    pix: { key_type: "phone", key: "+5514999991111" },
    bank_account: null,
    holder: null,
    notes: null,
    primary: true,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aBankAccount(overrides: Partial<PaymentAccountData> = {}): PaymentAccountData {
  return {
    id: "01960000-0000-7000-8000-0000000000c2",
    partner_id: PARTNER_ID,
    method: "bank_account",
    pix: null,
    bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
    holder: { name: "Maria Souza", document: "11144477735" },
    notes: "Conta da esposa",
    primary: false,
    created_at: "2026-10-11T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aPlainAccount(
  method: "boleto" | "check" | "cash",
  overrides: Partial<PaymentAccountData> = {},
): PaymentAccountData {
  return {
    id: "01960000-0000-7000-8000-0000000000c3",
    partner_id: PARTNER_ID,
    method,
    pix: null,
    bank_account: null,
    holder: null,
    notes: null,
    primary: false,
    created_at: "2026-10-12T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function servePartner(partner: PartnerData = PARTNER) {
  server.use(
    http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })),
  );
}

export function serveAccounts(accounts: PaymentAccountData[] | (() => PaymentAccountData[])) {
  const reads: string[] = [];
  server.use(
    http.get("/partners/{id}/payment-accounts", ({ request, response }) => {
      reads.push(new URL(request.url).search);
      const data = typeof accounts === "function" ? accounts() : accounts;
      return response(200).json(pageOf(data));
    }),
  );
  return reads;
}

export function serveAccount(account: PaymentAccountData | (() => PaymentAccountData)) {
  let reads = 0;
  server.use(
    http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) => {
      reads += 1;
      return response(200).json({ data: typeof account === "function" ? account() : account });
    }),
  );
  return () => reads;
}

export function renderPartyPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
  }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {},
) {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), USER);
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company: COMPANY, queryClient, ...(membership ? { membership } : {}) },
  );
}
