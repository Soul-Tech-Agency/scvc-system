import type { operations } from "@/lib/api/schema";
import { FINANCE_SCOPE, defaultDueKey } from "@/lib/records/finance-keys";

import type { DocumentListParams } from "../documents/api/types";

export { FINANCE_SCOPE, harvestClosingKeys } from "@/lib/records/finance-keys";

type ListParams<TOperation extends keyof operations> = NonNullable<
  operations[TOperation]["parameters"]["query"]
>;

export type AccountListParams = ListParams<"finance_account_list">;
export type RemovedAccountListParams = ListParams<"finance_account_removed_list">;
export type CardListParams = ListParams<"finance_card_list">;
export type CardLabelListParams = ListParams<"finance_card_label_list">;
export type CardBillListParams = ListParams<"finance_card_bill_list">;
export type TransactionListParams = ListParams<"finance_transaction_list">;
export type CategoryListParams = ListParams<"finance_category_list">;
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
export type CompanyWithdrawalListParams = ListParams<"finance_company_withdrawal_list">;
export type InputPurchaseListParams = ListParams<"finance_input_purchase_list">;
export type FreightListParams = ListParams<"finance_freight_list">;
export type WithholdingTaxListParams = ListParams<"finance_withholding_tax_list">;
export type PurchaseWithholdingListParams = ListParams<"finance_purchase_withholding_list">;
export type GuidesWaitingForNoteParams = ListParams<"finance_guide_waiting_for_note_list">;
export type WithholdingGuideListParams = ListParams<"finance_guide_list">;
export type CommissionListParams = ListParams<"finance_commission_list">;
export type BrokerDebitListParams = ListParams<"finance_broker_debit_list">;
export type EncontroListParams = ListParams<"finance_offset_list">;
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

export function inCompany<TKey extends readonly unknown[]>(key: TKey, companyId: string | undefined) {
  return companyId ? ([...key, { company: companyId }] as const) : key;
}

export const financeKeys = {
  all: [FINANCE_SCOPE] as const,
};

export const financeAccountKeys = resourceKeys<AccountListParams>("accounts");
export const removedAccountKeys = {
  all: [FINANCE_SCOPE, "accounts", "removed"] as const,
  list: (companyId: string | undefined, params: RemovedAccountListParams) =>
    [FINANCE_SCOPE, "accounts", "removed", companyId ?? null, params] as const,
};
export const cardLabelKeys = resourceKeys<CardLabelListParams>("card-labels");
export const cardAccountKeys = {
  preview: (companyId: string | undefined) => [FINANCE_SCOPE, "card-accounts", "preview", companyId ?? null] as const,
};
export const cardKeys = resourceKeys<CardListParams>("cards");
export type CardPurchaseParams = { amount: number; settled_on: string; installments: number };

export const cardBillKeys = {
  all: [FINANCE_SCOPE, "card-bills"] as const,
  ofCard: (cardId: string, params: CardBillListParams) =>
    [FINANCE_SCOPE, "card-bills", "list", cardId, params] as const,
  detail: (id: string) => [FINANCE_SCOPE, "card-bills", "detail", id] as const,
  ofPurchase: (cardId: string, params: CardPurchaseParams) =>
    [FINANCE_SCOPE, "card-bills", "purchase", cardId, params] as const,
};
export const transactionKeys = resourceKeys<TransactionListParams>("transactions");
export const categoryKeys = resourceKeys<CategoryListParams>("categories");
export const titleKeys = resourceKeys<TitleListParams>("titles");
export const settlementKeys = resourceKeys<SettlementListParams>("settlements");
export const boardPriceKeys = resourceKeys<BoardPriceListParams>("board-prices");
export const contractKeys = resourceKeys<ContractListParams>("contracts");
export const linkableTransactionKeys = {
  of: (contractId: string, search: string) => [FINANCE_SCOPE, "linkable-transactions", contractId, search] as const,
};
export const serverClockKeys = {
  offset: [FINANCE_SCOPE, "server-clock"] as const,
};
export const contractsTotalsKeys = {
  all: [FINANCE_SCOPE, "contracts", "totals"] as const,
  list: (params: ContractsTotalsParams) => [FINANCE_SCOPE, "contracts", "totals", params] as const,
};
export const contractLinkKeys = resourceKeys<ContractLinkListParams>("contract-links");
export const fixationKeys = resourceKeys<FixationListParams>("fixations");
export const purchaseKeys = resourceKeys<PurchaseListParams>("purchases");
export const saleKeys = resourceKeys<SaleListParams>("sales");
export const withdrawalKeys = resourceKeys<WithdrawalListParams>("withdrawals");
export const companyWithdrawalKeys = resourceKeys<CompanyWithdrawalListParams>("company-withdrawals");
export const inputPurchaseKeys = resourceKeys<InputPurchaseListParams>("input-purchases");
export const freightKeys = resourceKeys<FreightListParams>("freights");
export const withholdingTaxKeys = resourceKeys<WithholdingTaxListParams>("withholding-taxes");
export const purchaseWithholdingKeys = resourceKeys<PurchaseWithholdingListParams>("purchase-withholdings");
export const withholdingGuideKeys = {
  list: (params: WithholdingGuideListParams) => [...purchaseWithholdingKeys.all, "guides", params] as const,
};
export const waitingForNoteKeys = {
  guides: (params: GuidesWaitingForNoteParams) =>
    [...purchaseWithholdingKeys.all, "waiting-for-note", params] as const,
  purchases: (titleId: string) =>
    [...purchaseWithholdingKeys.all, "waiting-for-note", "purchases", titleId] as const,
};
export const commissionKeys = resourceKeys<CommissionListParams>("commissions");
export const brokerDebitKeys = {
  all: [...commissionKeys.all, "broker-debits"] as const,
  list: (params: BrokerDebitListParams) => [...commissionKeys.all, "broker-debits", "list", params] as const,
  detail: (id: string) => [...commissionKeys.all, "broker-debits", "detail", id] as const,
};
export const encontroKeys = resourceKeys<EncontroListParams>("encontros");
export const employeePaymentKeys = resourceKeys<EmployeePaymentListParams>("employee-payments");

export const advanceSplitKeys = {
  split: (employeeId: string | null, month: string | null, amount: number | null) =>
    [FINANCE_SCOPE, "advance-split", employeeId, month, amount] as const,
};

export const carriedAdvancesKeys = {
  until: (employeeId: string | null, month: string | null) =>
    [FINANCE_SCOPE, "carried-advances", employeeId, month] as const,
};

export const employeePaymentSummaryKeys = {
  all: [FINANCE_SCOPE, "employee-payment-summary"] as const,
  summary: (params: EmployeePaymentSummaryParams) => [FINANCE_SCOPE, "employee-payment-summary", params] as const,
};

export const farmPositionKeys = {
  production: (harvestId: string) => [FINANCE_SCOPE, "farm-position", "production", harvestId] as const,
  merchantBalances: (harvestId: string) => [FINANCE_SCOPE, "farm-position", "merchant-balances", harvestId] as const,
  contracts: (harvestId: string) => [...contractKeys.lists(), "farm-position", harvestId] as const,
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

export const financeSettingsKeys = {
  all: [FINANCE_SCOPE, "settings"] as const,
  detail: () => [FINANCE_SCOPE, "settings", "detail"] as const,
  defaultDue: () => defaultDueKey,
};

export const financeTicketKeys = {
  all: [FINANCE_SCOPE, "tickets"] as const,
  byCode: (code: string) => [FINANCE_SCOPE, "tickets", "code", code] as const,
  detail: (id: string) => [FINANCE_SCOPE, "tickets", "detail", id] as const,
};
