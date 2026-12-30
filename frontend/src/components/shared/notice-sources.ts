import { useCertificateNotices } from "@/components/shared/certificate-expiry-notice";
import { useContractNotices } from "@/components/shared/contract-notices";
import { useDuplicateNotices, useNegativeStockNotices, useSingleDiscountNotices } from "@/components/shared/count-notices";
import type { NoticeSource } from "@/components/shared/notice-source";
import { usePaymentAccountNotices } from "@/components/shared/payment-account-notices";
import { usePurchaseNotices } from "@/components/shared/purchase-notices";
import { useChangedMonthNotices } from "@/components/shared/changed-month-notices";
import { useReopenNotices } from "@/components/shared/reopen-notices";
import { useStockChangeNotices } from "@/components/shared/stock-change-notices";
import { useTaskNotices } from "@/components/shared/task-notices";
import { useTimeClockNotices } from "@/components/shared/time-clock-notices";
import { useWeighingNotices } from "@/components/shared/weighing-notices";
import { useWithholdingNotices } from "@/components/shared/withholding-notices";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";

export function useNoticeSources(kind: CompanyKind, membership: Membership): NoticeSource[] {
  return [
    useWeighingNotices(kind, membership),
    useDuplicateNotices(kind, membership),
    useSingleDiscountNotices(kind, membership),
    useNegativeStockNotices(membership),
    useCertificateNotices(membership.role === "owner"),
    usePurchaseNotices(membership),
    useWithholdingNotices(kind, membership),
    useReopenNotices(membership),
    useChangedMonthNotices(membership),
    useContractNotices(membership),
    useTimeClockNotices(membership),
    useStockChangeNotices(membership),
    usePaymentAccountNotices(membership),
    useTaskNotices(),
  ];
}
