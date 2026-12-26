import type { components } from "@/lib/api/schema";

type Payment = components["schemas"]["IntercompanyPaymentData"];

export const PAYMENT_ID = "1c000000-0000-4000-8000-000000000001";

export function aCardPayment(overrides: Partial<Payment> = {}): Payment {
  return {
    id: PAYMENT_ID,
    side: "expense",
    other_company_name: "Fazenda Modelo",
    account_name: "Cartão Exemplo",
    description: "Peças do secador",
    amount: 120_000,
    interest: 0,
    discount: 0,
    net: 120_000,
    settled_on: "2026-10-20",
    other_company_purged: false,
    credit_card: true,
    refunds: [],
    reversed: false,
    created_at: "2026-10-20T12:00:00Z",
    expense: { settlement_id: "s1", title_id: "t-exp", installment_number: 1, payable_title_id: "t-pay" },
    account: null,
    ...overrides,
  };
}
