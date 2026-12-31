import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { hasReimbursement } from "../lib/paid-by-other";
import { takesNothingMore, type UndoneBill } from "../lib/no-longer-owed";
import { isPairOrigin } from "../lib/not-charged-texts";
import { commissionKeys, contractKeys, financeKeys, settlementKeys } from "./keys";
import type { Settlement } from "./settlements";
import { refreshTitleQueries, type Installment, type Title, type TitleDetail, type TitleWithPaymentAccount } from "./titles";

type Schemas = components["schemas"];

export type NotChargedBody = Schemas["NotChargedBody"];
export type RegisterNotChargedBody = Schemas["RegisterNotChargedBody"];
export type ReverseOffsetBody = Schemas["ReverseOffsetBody"];
export type NotChargedPreview = Schemas["NotChargedPreviewData"];
export type PairPreview = Schemas["IntercompanySettlementPreviewData"];
export type NotChargedEntry = Schemas["NotChargedData"];
export type NotChargedTitle = TitleDetail & Pick<TitleWithPaymentAccount, "payment_loads">;

export async function previewNotCharged(
  titleId: string,
  body: NotChargedBody,
  companyId?: string,
): Promise<NotChargedPreview> {
  return dataOf(
    await api.POST("/titles/{id}/not-charged/preview", {
      params: { path: { id: titleId } },
      body,
      headers: companyHeaders(companyId),
    }),
  ).data;
}

async function previewPair(titleId: string, body: NotChargedBody, companyId?: string): Promise<PairPreview> {
  return dataOf(
    await api.POST("/intercompany-settlements/preview", {
      body: { ...body, kind: "not_charged", title_id: titleId },
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export const REGISTER_NOT_CHARGED_PATH = "/titles/{id}/not-charged";

export async function registerNotCharged(
  titleId: string,
  body: RegisterNotChargedBody,
  key: string,
  companyId?: string,
): Promise<{ title: TitleDetail; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_NOT_CHARGED_PATH, {
    params: { path: { id: titleId }, header: { "Idempotency-Key": key } },
    body,
    headers: companyHeaders(companyId),
  });
  return { title: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export const REGISTER_PAIR_PATH = "/intercompany-settlements";

async function registerPair(
  titleId: string,
  body: RegisterNotChargedBody,
  key: string,
  companyId?: string,
): Promise<{ alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_PAIR_PATH, {
    params: { header: { "Idempotency-Key": key } },
    body: { ...body, kind: "not_charged", title_id: titleId },
    headers: companyHeaders(companyId),
  });
  dataOf(result);
  return { alreadySaved: result.response.status === 200 };
}

async function reversePair(pairId: string, body: ReverseOffsetBody, companyId?: string): Promise<void> {
  dataOf(
    await api.POST("/intercompany-settlements/{id}/reverse", {
      params: { path: { id: pairId } },
      body,
      headers: companyHeaders(companyId),
    }),
  );
}

export async function reverseNotCharged(
  offsetId: string,
  body: ReverseOffsetBody,
  companyId?: string,
): Promise<TitleDetail> {
  return dataOf(
    await api.POST("/offsets/{id}/reverse", {
      params: { path: { id: offsetId } },
      body,
      headers: companyHeaders(companyId),
    }),
  ).data;
}

export const CHANGE_RECORDS_KEY = ["change-records"] as const;

const DASHBOARD_KEY = ["dashboard"] as const;

export function refreshAfterPair(queryClient: QueryClient) {
  return Promise.all(
    [financeKeys.all, CHANGE_RECORDS_KEY, DASHBOARD_KEY].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
  );
}

export function refreshAfterNotCharged(queryClient: QueryClient) {
  return Promise.all([
    refreshTitleQueries(queryClient),
    queryClient.invalidateQueries({ queryKey: settlementKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: CHANGE_RECORDS_KEY }),
  ]);
}

export function usePreviewNotCharged(titleId: string, pair = false, companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: NotChargedBody): Promise<NotChargedPreview | PairPreview> =>
      pair ? previewPair(titleId, body, companyId) : previewNotCharged(titleId, body, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterNotCharged(titleId: string, pair = false, openCompanyId?: string) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(pair ? REGISTER_PAIR_PATH : REGISTER_NOT_CHARGED_PATH);
  const register = pair ? registerPair : registerNotCharged;
  const refresh = pair ? refreshAfterPair : refreshAfterNotCharged;
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterNotChargedBody & { answerLost?: boolean }) => {
      const { companyId, send } = keyOf(titleId, openCompanyId);
      return send(async (key) =>
        refuseUnexpectedRepeat(await register(titleId, body, key, companyId), answerLost),
      );
    },
    onSuccess: () => refresh(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useReverseNotCharged(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({
      offsetId,
      pairId,
      ...body
    }: ReverseOffsetBody & { offsetId: string; pairId?: string | null }): Promise<void> => {
      if (pairId) await reversePair(pairId, body, companyId);
      else await reverseNotCharged(offsetId, body, companyId);
    },
    onSuccess: (_, { pairId }) => (pairId ? refreshAfterPair(queryClient) : refreshAfterNotCharged(queryClient)),
    onError: (error, { pairId }) => {
      if (pairId && isLostAnswer(error)) void refreshAfterPair(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

const WITHHELD_TAX_KEY = "withheld_tax";

const EXCLUDED_ORIGINS = [
  "employee_payment",
  "monthly_withholding",
  "intercompany_receivable",
  "intercompany_payable",
  "intercompany_refund_receivable",
  "intercompany_refund_payable",
];

export function canOfferNotCharged(
  title: Pick<TitleDetail, "open_amount" | "origin" | "origin_status"> & {
    payroll?: boolean;
    category_system_key?: string | null;
  } & UndoneBill & { can_not_charge?: boolean | null; installments?: readonly Pick<Installment, "reimbursement">[] },
  isOwner: boolean,
): boolean {
  if (!isOwner || takesNothingMore(title) || hasReimbursement({ installments: title.installments ?? [] })) return false;
  if (typeof title.can_not_charge === "boolean") return title.can_not_charge;
  return (
    title.open_amount > 0 &&
    title.payroll !== true &&
    title.category_system_key !== WITHHELD_TAX_KEY &&
    !EXCLUDED_ORIGINS.includes(title.origin) &&
    title.origin_status !== "reverted"
  );
}

export function isPairTitle(title: Pick<TitleDetail, "origin">): boolean {
  return isPairOrigin(title.origin);
}

export function notChargedEntriesOf(title: NotChargedTitle): NotChargedEntry[] {
  return [...title.not_charged].reverse();
}

type SplitInstallment = Pick<Installment, "settled" | "status" | "settled_money" | "not_charged">;

export function installmentMoney(installment: SplitInstallment): number {
  return installment.settled_money;
}

export function installmentNotCharged(installment: SplitInstallment): number {
  return installment.not_charged;
}

export function installmentStatusOf(installment: SplitInstallment): string {
  if (installment.status === "settled" && installmentMoney(installment) === 0 && installmentNotCharged(installment) > 0) {
    return "not_charged";
  }
  return installment.status;
}

export function listNotChargedAmount(title: Pick<Title, "not_charged_amount">): number {
  return title.not_charged_amount;
}

export function liveNotChargedAmount(title: Pick<Title, "not_charged_amount">): number {
  return title.not_charged_amount;
}

export function isNotChargedSettlement(settlement: Pick<Settlement, "not_charged">): boolean {
  return settlement.not_charged;
}
