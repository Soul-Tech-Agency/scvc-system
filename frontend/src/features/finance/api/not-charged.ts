import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { commissionKeys, contractKeys, settlementKeys } from "./keys";
import type {
  NotChargedBody,
  NotChargedPaths,
  NotChargedPreview,
  RegisterNotChargedBody,
  ReverseOffsetBody,
} from "./not-charged-paths";
import type { Settlement } from "./settlements";
import { refreshTitleQueries, type TitleDetail } from "./titles";

export type { NotChargedBody, NotChargedPreview, RegisterNotChargedBody, ReverseOffsetBody };

export type NotChargedPurpose = "not_charged" | "creditor_forgave" | "intercompany_not_charged";

export type NotChargedEntry = {
  offset_id: string;
  purpose: NotChargedPurpose;
  intercompany_settlement_id: string | null;
  amount: number;
  settled_on: string;
  reason: string | null;
  created_by_name: string | null;
  created_at: string;
  reversed: { by_name: string | null; at: string; reason: string | null } | null;
};

export type InstallmentNotChargedFields = {
  settled_money?: number;
  not_charged?: number;
};

export type TitleNotChargedFields = {
  not_charged?: NotChargedEntry[];
  not_charged_amount?: number;
  can_not_charge?: boolean;
};

export type NotChargedTitle = TitleDetail & TitleNotChargedFields;

const notChargedApi = createApiClient<NotChargedPaths>(API_BASE_URL);

export async function previewNotCharged(titleId: string, body: NotChargedBody): Promise<NotChargedPreview> {
  return dataOf(
    await notChargedApi.POST("/titles/{id}/not-charged/preview", { params: { path: { id: titleId } }, body }),
  ).data;
}

export async function registerNotCharged(titleId: string, body: RegisterNotChargedBody): Promise<TitleDetail> {
  return dataOf(await notChargedApi.POST("/titles/{id}/not-charged", { params: { path: { id: titleId } }, body }))
    .data;
}

export async function reverseNotCharged(offsetId: string, body: ReverseOffsetBody): Promise<TitleDetail> {
  return dataOf(await notChargedApi.POST("/offsets/{id}/reverse", { params: { path: { id: offsetId } }, body }))
    .data;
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

const EXCLUDED_ORIGINS = ["employee_payment", "monthly_withholding", "intercompany_receivable", "intercompany_payable"];

export function canOfferNotCharged(
  title: Pick<TitleDetail, "open_amount" | "origin" | "origin_status"> & {
    payroll?: boolean;
    category_system_key?: string | null;
  } & Pick<TitleNotChargedFields, "can_not_charge">,
  isOwner: boolean,
): boolean {
  if (!isOwner) return false;
  if (title.can_not_charge !== undefined) return title.can_not_charge;
  return (
    title.open_amount > 0 &&
    title.payroll !== true &&
    title.category_system_key !== WITHHELD_TAX_KEY &&
    !EXCLUDED_ORIGINS.includes(title.origin) &&
    title.origin_status !== "reverted"
  );
}

export function notChargedEntriesOf(title: NotChargedTitle): NotChargedEntry[] {
  return [...(title.not_charged ?? [])].reverse();
}

type SplitInstallment = { settled: number; status: string } & InstallmentNotChargedFields;

export function installmentMoney(installment: SplitInstallment): number {
  return installment.settled_money ?? installment.settled;
}

export function installmentNotCharged(installment: SplitInstallment): number {
  return installment.not_charged ?? 0;
}

export function installmentStatusOf(installment: SplitInstallment): string {
  if (installment.status === "settled" && installmentMoney(installment) === 0 && installmentNotCharged(installment) > 0) {
    return "not_charged";
  }
  return installment.status;
}

export function listNotChargedAmount(title: Pick<TitleDetail, "id"> & TitleNotChargedFields): number {
  return title.not_charged_amount ?? 0;
}

export function liveNotChargedAmount(title: NotChargedTitle): number {
  if (title.not_charged_amount !== undefined) return title.not_charged_amount;
  return (title.not_charged ?? []).reduce((sum, entry) => (entry.reversed ? sum : sum + entry.amount), 0);
}

type FlaggedSettlement = Settlement & { not_charged?: boolean };

export function isNotChargedSettlement(settlement: FlaggedSettlement): boolean {
  if (settlement.not_charged !== undefined) return settlement.not_charged;
  return settlement.kind === "offset" && settlement.offset === null;
}
