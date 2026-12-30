import { formatCount } from "@/lib/formatters";
import type { InvoiceOperation } from "@/lib/records/invoices";

export type InvoiceKind = "nfe" | "cte" | "other";
export type InvoiceDirection = "issued" | "received";
export type Destination = "in_state" | "out_of_state";
export type TaxRegime = "simples" | "simples_excess" | "normal" | "mei";
export type PaymentMeans = "01" | "02" | "15" | "16" | "17" | "18" | "20" | "90";
export type SystemTaxProfile = "rural_producer" | "taxpayer" | "non_taxpayer";
export type SefazStep = "transmission" | "query" | "cancellation";

export const INVOICE_KINDS: readonly InvoiceKind[] = ["nfe", "cte", "other"];
export const INVOICE_DIRECTIONS: readonly InvoiceDirection[] = ["issued", "received"];
export const INVOICE_OPERATIONS: readonly InvoiceOperation[] = [
  "purchase",
  "input_purchase",
  "freight",
  "sale",
];
export const DESTINATIONS: readonly Destination[] = ["in_state", "out_of_state"];
export const TAX_REGIMES: readonly TaxRegime[] = ["simples", "simples_excess", "normal", "mei"];
export const PAYMENT_MEANS: readonly PaymentMeans[] = ["01", "02", "15", "16", "17", "18", "20", "90"];

export const INVOICE_KIND_LABELS: Readonly<Record<InvoiceKind, string>> = {
  nfe: "NF-e",
  cte: "CT-e",
  other: "Outra",
};

export const INVOICE_KIND_LONG_LABELS: Readonly<Record<InvoiceKind, string>> = {
  nfe: "NF-e (modelo 55)",
  cte: "CT-e",
  other: "Outra",
};

export const INVOICE_DIRECTION_LABELS: Readonly<Record<InvoiceDirection, string>> = {
  issued: "Emitida",
  received: "Recebida",
};

export const INVOICE_DIRECTION_FILTER_LABELS: Readonly<Record<InvoiceDirection, string>> = {
  issued: "Emitidas",
  received: "Recebidas",
};

export const OPERATION_LABELS: Readonly<Record<InvoiceOperation, string>> = {
  sale: "Venda",
  purchase: "Compra de grão",
  input_purchase: "Compra de insumos",
  freight: "Frete",
};

export const OPERATION_CHIP_LABELS: Readonly<Record<InvoiceOperation, string>> = {
  sale: "Só desta venda",
  purchase: "Só desta compra",
  input_purchase: "Só desta compra de insumos",
  freight: "Só deste frete",
};

export const OPERATION_SEE_LABELS: Readonly<Record<InvoiceOperation, string>> = {
  sale: "Ver a venda",
  purchase: "Ver a compra",
  input_purchase: "Ver a compra de insumos",
  freight: "Ver o frete",
};

export const OPERATION_LIST_NAMES: Readonly<Record<InvoiceOperation, string>> = {
  sale: "as vendas",
  purchase: "as compras",
  input_purchase: "as compras de insumos",
  freight: "os fretes",
};

const OPERATION_PATHS: Readonly<Record<InvoiceOperation, string>> = {
  sale: "/comercial/vendas",
  purchase: "/comercial/compras",
  input_purchase: "/financeiro/compras-de-insumos",
  freight: "/financeiro/fretes",
};

export const OPERATION_READ_PERMISSIONS: Readonly<Record<InvoiceOperation, string>> = {
  sale: "sale:read",
  purchase: "purchase:read",
  input_purchase: "input_purchase:read",
  freight: "freight:read",
};

export const DESTINATION_LABELS: Readonly<Record<Destination, string>> = {
  in_state: "Dentro do estado",
  out_of_state: "Fora do estado",
};

export const TAX_REGIME_LABELS: Readonly<Record<TaxRegime, string>> = {
  simples: "Simples Nacional",
  simples_excess: "Simples Nacional, excesso de sublimite",
  normal: "Regime normal",
  mei: "MEI",
};

export const PAYMENT_MEANS_LABELS: Readonly<Record<PaymentMeans, string>> = {
  "01": "Dinheiro",
  "02": "Cheque",
  "15": "Boleto",
  "16": "Depósito",
  "17": "PIX dinâmico",
  "18": "Transferência bancária",
  "20": "PIX estático",
  "90": "Sem pagamento",
};

export const SYSTEM_PROFILE_RULES: Readonly<Record<SystemTaxProfile, string>> = {
  rural_producer: "CPF com inscrição estadual numérica.",
  taxpayer: "CNPJ com inscrição estadual numérica.",
  non_taxpayer: "Sem inscrição estadual, ou ISENTO.",
};

export const CHOSEN_PROFILE_RULE = "Só nos parceiros em que você escolher este perfil.";

export const SEFAZ_STEP_LABELS: Readonly<Record<SefazStep, string>> = {
  transmission: "Envio",
  query: "Consulta",
  cancellation: "Cancelamento",
};

export const SYSTEM_BADGE_LABEL = "Do sistema";
export const REMOVED_PROFILE_LABEL = "Perfil removido";
export const REMOVED_RULE_LABEL = "Regra removida";
export const REMOVED_CUSTOMER_LABEL = "Cliente removido";
export const REMOVED_PARTNER_LABEL = "Parceiro removido";
export const REMOVED_PRODUCT_LABEL = "Produto removido";

function isOneOf<T extends string>(values: readonly T[], value: unknown): value is T {
  return typeof value === "string" && (values as readonly string[]).includes(value);
}

export function asInvoiceKind(value: unknown): InvoiceKind | null {
  return isOneOf(INVOICE_KINDS, value) ? value : null;
}

export function asInvoiceDirection(value: unknown): InvoiceDirection | null {
  return isOneOf(INVOICE_DIRECTIONS, value) ? value : null;
}

export function asInvoiceOperation(value: unknown): InvoiceOperation | null {
  return isOneOf(INVOICE_OPERATIONS, value) ? value : null;
}

export function asDestination(value: unknown): Destination | null {
  return isOneOf(DESTINATIONS, value) ? value : null;
}

export function asTaxRegime(value: unknown): TaxRegime | null {
  return isOneOf(TAX_REGIMES, value) ? value : null;
}

export function asPaymentMeans(value: unknown): PaymentMeans | null {
  return isOneOf(PAYMENT_MEANS, value) ? value : null;
}

export function asSystemTaxProfile(value: unknown): SystemTaxProfile | null {
  return isOneOf<SystemTaxProfile>(["rural_producer", "taxpayer", "non_taxpayer"], value)
    ? value
    : null;
}

export function asSefazStep(value: unknown): SefazStep | null {
  return isOneOf<SefazStep>(["transmission", "query", "cancellation"], value) ? value : null;
}

export function operationHref(operation: InvoiceOperation, id: string): string {
  return `${OPERATION_PATHS[operation]}/${id}`;
}

export function profileRuleText(systemKey: string | null): string {
  const key = asSystemTaxProfile(systemKey);
  return key ? SYSTEM_PROFILE_RULES[key] : CHOSEN_PROFILE_RULE;
}

function countText(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function invoiceCountText(count: number): string {
  return countText(count, "nota", "notas");
}

export function voidingCountText(count: number): string {
  return countText(count, "inutilização", "inutilizações");
}

export function profileCountText(count: number): string {
  return countText(count, "perfil", "perfis");
}

export function productCountText(count: number): string {
  return countText(count, "produto", "produtos");
}

export function definedPartnersText(count: number): string {
  return count === 1
    ? "1 parceiro com perfil definido"
    : `${formatCount(count)} parceiros com perfil definido`;
}
