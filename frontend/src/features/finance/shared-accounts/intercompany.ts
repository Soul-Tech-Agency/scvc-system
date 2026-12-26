import type { components } from "@/lib/api/schema";

type SettlementData = components["schemas"]["SettlementData"];
type TransactionData = components["schemas"]["TransactionData"];

export type IntercompanySettlementLabel = NonNullable<SettlementData["intercompany"]>;
export type IntercompanyTransactionLabel = NonNullable<TransactionData["intercompany"]>;

export function intercompanySettlementOf(row: Pick<SettlementData, "intercompany">): IntercompanySettlementLabel | null {
  return row.intercompany;
}

export function intercompanyTransactionOf(row: Pick<TransactionData, "intercompany">): IntercompanyTransactionLabel | null {
  return row.intercompany;
}

export function paidWithLabel(label: IntercompanySettlementLabel): string {
  return `Paga com a conta ${label.account_name} da ${label.company_name}`;
}

export function transactionDescription(
  description: string,
  label: IntercompanyTransactionLabel | null,
  direction = "out",
): string {
  return label && direction === "out" ? `Pagamento da ${label.company_name}: ${description}` : description;
}

export const REFUND_SETTLEMENT = "intercompany_refund";

export type RefundRef = { id: string; paymentId: string; date: string; amount: number; company: string };

export function refundTitleHref(refundId: string, receivable: boolean): string {
  return receivable
    ? `/financeiro/contas-a-receber?origem=intercompany_refund_receivable&origem_id=${refundId}`
    : `/financeiro/contas-a-pagar?origem=intercompany_refund_payable&origem_id=${refundId}`;
}

export function payableSettlementHref(paymentId: string): string {
  return `/financeiro/contas-a-pagar?origem=intercompany_payable&origem_id=${paymentId}`;
}

export function receivableSettlementHref(paymentId: string): string {
  return `/financeiro/contas-a-receber?origem=intercompany_receivable&origem_id=${paymentId}`;
}

export function counterpartCompanyOf(row: { counterpart_company_name: string | null }): string | null {
  return row.counterpart_company_name;
}
