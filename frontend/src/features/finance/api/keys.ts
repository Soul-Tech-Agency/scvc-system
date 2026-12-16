import type { operations } from "@/lib/api/schema";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";

import type { DocumentListParams } from "../documents/api/types";
import type { EncontroListParams, ReviewStatusFilter } from "./encontro-paths";

export { FINANCE_SCOPE, harvestClosingKeys } from "@/lib/records/finance-keys";

type ListParams<TOperation extends keyof operations> = NonNullable<
  operations[TOperation]["parameters"]["query"]
>;

export type AccountListParams = ListParams<"finance_account_list">;
export type TransactionListParams = ListParams<"finance_transaction_list">;
export type CategoryListParams = ListParams<"finance_category_list">;
export type CategoryReportParams = ListParams<"finance_category_report">;
export type TitleListParams = ListParams<"finance_title_list"> & DocumentListParams;
export type SettlementListParams = ListParams<"finance_settlement_list">;
export type BoardPriceListParams = ListParams<"finance_board_price_list">;
export type ContractListParams = ListParams<"finance_contract_list">;
export type ContractsTotalsParams = ListParams<"finance_contracts_totals">;
export type ContractLinkListParams = ListParams<"finance_contract_link_list">;
export type FixationListParams = ListParams<"finance_fixation_list">;
export type PurchaseListParams = ListParams<"finance_purchase_list">;
export type SaleListParams = ListParams<"finance_sale_list">;
export type WithdrawalListParams = ListParams<"finance_withdrawal_list">;
export type InputPurchaseListParams = ListParams<"finance_input_purchase_list">;
export type FreightListParams = ListParams<"finance_freight_list">;
export type WithholdingTaxListParams = ListParams<"finance_withholding_tax_list">;
export type PurchaseWithholdingListParams = ListParams<"finance_purchase_withholding_list">;
export type CommissionListParams = ListParams<"finance_commission_list">;
export type QualityStandardListParams = ListParams<"finance_quality_standard_list">;
export type EmployeePaymentListParams = ListParams<"finance_employee_payment_list">;
export type EmployeePaymentSummaryParams = ListParams<"finance_employee_payment_summary">;

function resourceKeys<TParams>(resource: string) {
  const all = [FINANCE_SCOPE, resource] as const;
  return {
    all,
    lists: () => [...all, "list"] as const,
    list: (params: TParams) => [...all, "list", params] as const,
    details: () => [...all, "detail"] as const,
    detail: (id: string) => [...all, "detail", id] as const,
  };
}

export const financeKeys = {
  all: [FINANCE_SCOPE] as const,
};

export const financeAccountKeys = resourceKeys<AccountListParams>("accounts");
export const transactionKeys = resourceKeys<TransactionListParams>("transactions");
export const categoryKeys = resourceKeys<CategoryListParams>("categories");
export const titleKeys = resourceKeys<TitleListParams>("titles");
export const settlementKeys = resourceKeys<SettlementListParams>("settlements");
export const boardPriceKeys = resourceKeys<BoardPriceListParams>("board-prices");
export const contractKeys = resourceKeys<ContractListParams>("contracts");
export const contractsTotalsKeys = {
  all: [FINANCE_SCOPE, "contracts", "totals"] as const,
  list: (params: ContractsTotalsParams) => [FINANCE_SCOPE, "contracts", "totals", params] as const,
};
export const contractLinkKeys = resourceKeys<ContractLinkListParams>("contract-links");
export const fixationKeys = resourceKeys<FixationListParams>("fixations");
export const purchaseKeys = resourceKeys<PurchaseListParams>("purchases");
export const saleKeys = resourceKeys<SaleListParams>("sales");
export const withdrawalKeys = resourceKeys<WithdrawalListParams>("withdrawals");
export const inputPurchaseKeys = resourceKeys<InputPurchaseListParams>("input-purchases");
export const freightKeys = resourceKeys<FreightListParams>("freights");
export const withholdingTaxKeys = resourceKeys<WithholdingTaxListParams>("withholding-taxes");
export const purchaseWithholdingKeys = resourceKeys<PurchaseWithholdingListParams>("purchase-withholdings");
export const commissionKeys = resourceKeys<CommissionListParams>("commissions");
export const qualityStandardKeys = resourceKeys<QualityStandardListParams>("quality-standards");
export const employeePaymentKeys = resourceKeys<EmployeePaymentListParams>("employee-payments");

export const employeePaymentSummaryKeys = {
  all: [FINANCE_SCOPE, "employee-payment-summary"] as const,
  summary: (params: EmployeePaymentSummaryParams) => [FINANCE_SCOPE, "employee-payment-summary", params] as const,
};

export const harvestPositionKeys = {
  all: [FINANCE_SCOPE, "harvest-position"] as const,
  detail: (harvestId: string) => [FINANCE_SCOPE, "harvest-position", harvestId] as const,
};

export const farmPositionKeys = {
  production: (harvestId: string) => [FINANCE_SCOPE, "farm-position", "production", harvestId] as const,
  contracts: (harvestId: string) => [FINANCE_SCOPE, "farm-position", "contracts", harvestId] as const,
};

export const receivingCapacityKeys = {
  all: [FINANCE_SCOPE, "receiving-capacity"] as const,
};

export const employmentKindKeys = {
  all: [FINANCE_SCOPE, "employment-kind"] as const,
  detail: (partnerId: string) => [FINANCE_SCOPE, "employment-kind", partnerId] as const,
};

export const contractNumberKeys = {
  all: [FINANCE_SCOPE, "contract-numbers"] as const,
  next: (kind: string) => [FINANCE_SCOPE, "contract-numbers", kind] as const,
};

export const producerWithholdingKeys = {
  all: [FINANCE_SCOPE, "producer-withholdings"] as const,
  detail: (producerId: string) => [FINANCE_SCOPE, "producer-withholdings", producerId] as const,
};

export const categoryReportKeys = {
  all: [FINANCE_SCOPE, "category-report"] as const,
  report: (params: CategoryReportParams) => [FINANCE_SCOPE, "category-report", params] as const,
};

export const financeSettingsKeys = {
  all: [FINANCE_SCOPE, "settings"] as const,
  detail: () => [FINANCE_SCOPE, "settings", "detail"] as const,
};

export const financeTicketKeys = {
  all: [FINANCE_SCOPE, "tickets"] as const,
  byCode: (code: string) => [FINANCE_SCOPE, "tickets", "code", code] as const,
  detail: (id: string) => [FINANCE_SCOPE, "tickets", "detail", id] as const,
};

export const encontroKeys = {
  all: [FINANCE_SCOPE, "encontros"] as const,
  lists: () => [FINANCE_SCOPE, "encontros", "list"] as const,
  list: (params: EncontroListParams) => [FINANCE_SCOPE, "encontros", "list", params] as const,
  authors: () => [FINANCE_SCOPE, "encontros", "authors"] as const,
  reviews: (status: ReviewStatusFilter) => [FINANCE_SCOPE, "encontros", "reviews", status] as const,
  candidates: (titleId: string) => [FINANCE_SCOPE, "encontros", "candidates", titleId] as const,
};
