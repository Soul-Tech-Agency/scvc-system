import type { components } from "@/lib/api/schema";

export type PaymentMethod = components["schemas"]["PartnerPaymentMethod"];
export type PixKeyType = components["schemas"]["PartnerPixKeyType"];
export type BankAccountKind = components["schemas"]["PartnerBankAccountKind"];

export const PAYMENT_METHODS: readonly PaymentMethod[] = [
  "pix",
  "bank_account",
  "boleto",
  "check",
  "cash",
];

export const PAYMENT_METHOD_LABELS: Readonly<Record<PaymentMethod, string>> = {
  pix: "PIX",
  bank_account: "Conta bancária (TED)",
  boleto: "Boleto",
  check: "Cheque",
  cash: "Dinheiro",
};

export const PIX_KEY_TYPES: readonly PixKeyType[] = ["document", "phone", "email", "random"];

export const PIX_KEY_TYPE_LABELS: Readonly<Record<PixKeyType, string>> = {
  document: "CPF ou CNPJ",
  phone: "Celular",
  email: "E-mail",
  random: "Aleatória",
};

export const BANK_ACCOUNT_KINDS: readonly BankAccountKind[] = ["checking", "savings"];

export const BANK_ACCOUNT_KIND_LABELS: Readonly<Record<BankAccountKind, string>> = {
  checking: "Corrente",
  savings: "Poupança",
};

function labelOf<T extends string>(labels: Readonly<Record<T, string>>, value: string): string {
  return Object.hasOwn(labels, value) ? labels[value as T] : value;
}

export function paymentMethodLabel(method: string): string {
  return labelOf(PAYMENT_METHOD_LABELS, method);
}

export function pixKeyTypeLabel(keyType: string): string {
  return labelOf(PIX_KEY_TYPE_LABELS, keyType);
}

export function bankAccountKindLabel(kind: string): string {
  return labelOf(BANK_ACCOUNT_KIND_LABELS, kind);
}
