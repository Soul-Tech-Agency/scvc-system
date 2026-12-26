import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { hasReimbursement } from "../lib/paid-by-other";
import { commissionKeys, contractKeys, settlementKeys } from "./keys";
import type { Settlement } from "./settlements";
import { refreshTitleQueries, type Installment, type Title, type TitleDetail } from "./titles";

type Schemas = components["schemas"];

export type NotChargedBody = Schemas["NotChargedBody"];
export type RegisterNotChargedBody = Schemas["RegisterNotChargedBody"];
export type ReverseOffsetBody = Schemas["ReverseOffsetBody"];
export type NotChargedPreview = Schemas["NotChargedPreviewData"];
export type NotChargedEntry = Schemas["NotChargedData"];
export type NotChargedTitle = TitleDetail;

export async function previewNotCharged(titleId: string, body: NotChargedBody): Promise<NotChargedPreview> {
  return dataOf(await api.POST("/titles/{id}/not-charged/preview", { params: { path: { id: titleId } }, body })).data;
}

export async function registerNotCharged(titleId: string, body: RegisterNotChargedBody): Promise<TitleDetail> {
  return dataOf(await api.POST("/titles/{id}/not-charged", { params: { path: { id: titleId } }, body })).data;
}

export async function reverseNotCharged(offsetId: string, body: ReverseOffsetBody): Promise<TitleDetail> {
  return dataOf(await api.POST("/offsets/{id}/reverse", { params: { path: { id: offsetId } }, body })).data;
}

export const CHANGE_RECORDS_KEY = ["change-records"] as const;

export function refreshAfterNotCharged(queryClient: QueryClient) {
  return Promise.all([
    refreshTitleQueries(queryClient),
    queryClient.invalidateQueries({ queryKey: settlementKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: CHANGE_RECORDS_KEY }),
  ]);
}

export function usePreviewNotCharged(titleId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: NotChargedBody) => previewNotCharged(titleId, body),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterNotCharged(titleId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: RegisterNotChargedBody) => registerNotCharged(titleId, body),
    onSuccess: () => refreshAfterNotCharged(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReverseNotCharged() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ offsetId, ...body }: ReverseOffsetBody & { offsetId: string }) => reverseNotCharged(offsetId, body),
    onSuccess: () => refreshAfterNotCharged(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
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
  } & { can_not_charge?: boolean | null; installments?: readonly Pick<Installment, "reimbursement">[] },
  isOwner: boolean,
): boolean {
  if (!isOwner || hasReimbursement({ installments: title.installments ?? [] })) return false;
  if (typeof title.can_not_charge === "boolean") return title.can_not_charge;
  return (
    title.open_amount > 0 &&
    title.payroll !== true &&
    title.category_system_key !== WITHHELD_TAX_KEY &&
    !EXCLUDED_ORIGINS.includes(title.origin) &&
    title.origin_status !== "reverted"
  );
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
