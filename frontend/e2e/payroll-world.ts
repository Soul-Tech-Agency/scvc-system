import type { Page, Request } from "@playwright/test";

import {
  aChargeProfile,
  aDraftEmployee,
  aRubric,
  aRunData,
  aRunEmployee,
  aRunMeta,
  aRunSummary,
} from "@/test/payroll/factories";
import { aCompany, aUser, errorBody } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, signedIn, storeActiveCompany, type Handlers, type Reply } from "./support/mock-api";

export { aChargeProfile, aDraftEmployee, aRubric, aRunData, aRunEmployee, aRunMeta, aRunSummary, errorBody };

export const ownerCompany = aCompany({ id: "c1" });
export const readerCompany = aCompany({
  id: "c1",
  membership: { member_id: "m2", role: "restricted", permissions: ["payroll:read"], effective_permissions: ["payroll:read"] },
});
export const noPayrollCompany = aCompany({
  id: "c1",
  membership: { member_id: "m3", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

export const json = (body: unknown, status = 200): Reply => ({ status, body });
export const fail = (status: number, code: string, message: string, field?: string): Reply => ({
  status,
  body: errorBody(code, message, field),
});

export type Role = "owner" | "reader" | "none";
const companyOf = { owner: ownerCompany, reader: readerCompany, none: noPayrollCompany };

export const RUN_ID = "01960000-0000-7000-8000-00000000f010";

export async function openPayroll(
  page: Page,
  path: string,
  { role = "owner", handlers = {}, beforeGoto }: { role?: Role; handlers?: Handlers; beforeGoto?: (page: Page) => Promise<void> } = {},
) {
  const company = companyOf[role];
  await storeActiveCompany(page, company.id);
  const calls = await mockApi(page, {
    ...signedIn({ companies: [company], user: aUser() }),
    "GET /member-names": () => json({ data: [{ user_id: "01960000-0000-7000-8000-0000000000a1", name: "Beatriz Lima" }], meta: { page: 1, per_page: 100, total: 1 } }),
    ...handlers,
  });
  if (beforeGoto) await beforeGoto(page);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

export const readJson = async (request: Request) => JSON.parse(request.postData() ?? "{}") as Record<string, unknown>;
