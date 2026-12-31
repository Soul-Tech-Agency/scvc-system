import { useCertificateNotices } from "@/components/shared/certificate-expiry-notice";
import { useContractNotices } from "@/components/shared/contract-notices";
import { useNegativeStockNotices } from "@/components/shared/count-notices";
import { useFarmExitNotices } from "@/components/shared/farm-exit-notices";
import type { NoticeSource } from "@/components/shared/notice-source";
import { usePaymentAccountNotices } from "@/components/shared/payment-account-notices";
import { usePurchaseApprovalNotices } from "@/components/shared/purchase-approval-notices";
import { usePurchaseNotices } from "@/components/shared/purchase-notices";
import { useChangedMonthNotices } from "@/components/shared/changed-month-notices";
import { useReopenNotices } from "@/components/shared/reopen-notices";
import { useStockChangeNotices } from "@/components/shared/stock-change-notices";
import { useTaskNotices } from "@/components/shared/task-notices";
import { useTimeClockNotices } from "@/components/shared/time-clock-notices";
import { useWaitingLoadNotices } from "@/components/shared/waiting-load-notices";
import { useWeighingNotices } from "@/components/shared/weighing-notices";
import { useWithholdingNotices } from "@/components/shared/withholding-notices";
import { useWrongDataNotices } from "@/components/shared/wrong-data-notices";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";

export function useNoticeSources(kind: CompanyKind, membership: Membership): NoticeSource[] {
  return [
    useWeighingNotices(kind, membership),
    useNegativeStockNotices(membership),
    useCertificateNotices(membership.role === "owner"),
    usePurchaseApprovalNotices(membership),
    usePurchaseNotices(membership),
    useWithholdingNotices(kind, membership),
    useReopenNotices(membership),
    useChangedMonthNotices(membership),
    useWaitingLoadNotices(membership),
    useContractNotices(membership),
    useTimeClockNotices(membership),
    useStockChangeNotices(membership),
    useFarmExitNotices(kind, membership),
    usePaymentAccountNotices(membership),
    useWrongDataNotices(membership),
    useTaskNotices(),
  ];
}
