import { z } from "zod";

const settlementLabel = z.object({
  payment_id: z.string(),
  account_name: z.string(),
  company_name: z.string(),
});

const transactionLabel = z.object({
  payment_id: z.string(),
  company_name: z.string(),
});

export type IntercompanySettlementLabel = z.infer<typeof settlementLabel>;
export type IntercompanyTransactionLabel = z.infer<typeof transactionLabel>;

function labelOf<T>(row: object, schema: z.ZodType<T>): T | null {
  if (!("intercompany" in row)) return null;
  const parsed = schema.safeParse(row.intercompany);
  return parsed.success ? parsed.data : null;
}

export function intercompanySettlementOf(row: object): IntercompanySettlementLabel | null {
  return labelOf(row, settlementLabel);
}

export function intercompanyTransactionOf(row: object): IntercompanyTransactionLabel | null {
  return labelOf(row, transactionLabel);
}

export function paidWithLabel(label: IntercompanySettlementLabel): string {
  return `Paga com a conta ${label.account_name} da ${label.company_name}`;
}

export function transactionDescription(description: string, label: IntercompanyTransactionLabel | null): string {
  return label ? `Pagamento da ${label.company_name}: ${description}` : description;
}

export function payableSettlementHref(paymentId: string): string {
  return `/financeiro/contas-a-pagar?origem=intercompany_payable&origem_id=${paymentId}`;
}

export function receivableSettlementHref(paymentId: string): string {
  return `/financeiro/contas-a-receber?origem=intercompany_receivable&origem_id=${paymentId}`;
}

export function counterpartCompanyOf(row: object): string | null {
  if (!("counterpart_company_name" in row)) return null;
  return typeof row.counterpart_company_name === "string" ? row.counterpart_company_name : null;
}
