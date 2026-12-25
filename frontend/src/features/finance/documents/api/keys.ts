import { FINANCE_SCOPE } from "@/features/finance/api/keys";

export const documentKeys = {
  all: [FINANCE_SCOPE, "documents"] as const,
  ofTitle: (titleId: string) => [FINANCE_SCOPE, "documents", "title", titleId] as const,
  ofCardBillPayment: (paymentId: string) => [FINANCE_SCOPE, "documents", "card-bill-payment", paymentId] as const,
  targets: (search: string) => [FINANCE_SCOPE, "documents", "targets", search] as const,
};
