import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { addDays } from "@/lib/period";
import { formatQuantity } from "@/lib/units";

import type { BillingBasis, ServiceContract, ServiceLine, ServicePricing, ServiceType, TicketSummary } from "../api/types";

export const SERVICE_CONTRACTS_PATH = "/comercial/contratos/servico";
export const NEW_SERVICE_CONTRACT_PATH = `${SERVICE_CONTRACTS_PATH}/novo`;
export const SALE_CONTRACTS_PATH = "/comercial/contratos";
export const SERVICE_CONTRACT_LABEL = "Contrato de serviço";
export const SERVICE_BADGE_LABEL = "Serviço";
export const REMOVED_PARTNER = "Parceiro removido";
export const DISCOUNT_CODES_PATH = "/balanca/codigos/descontos";
export const SCALE_CODES_PATH = "/balanca/codigos";

export function serviceContractPath(id: string): string {
  return `${SERVICE_CONTRACTS_PATH}/${id}`;
}

export function serviceContractEditPath(id: string): string {
  return `${serviceContractPath(id)}/editar`;
}

export function suggestionsPath(id: string): string {
  return `${serviceContractPath(id)}/sugerir-tickets`;
}

export function newStatementPath(id: string): string {
  return `${serviceContractPath(id)}/medicoes/nova`;
}

export function statementPath(contractId: string, statementId: string): string {
  return `${serviceContractPath(contractId)}/medicoes/${statementId}`;
}

export function ticketPath(id: string): string {
  return `/balanca/tickets/${id}`;
}

export function ticketFixPath(id: string): string {
  return `/balanca/tickets/${id}/corrigir`;
}

export function receivablePath(id: string): string {
  return `/financeiro/contas-a-receber/${id}`;
}

type Named = Pick<ServiceContract, "number" | "partner_name">;

export function clientOf(contract: Pick<ServiceContract, "partner_name">): string {
  return contract.partner_name ?? REMOVED_PARTNER;
}

export function fullName(contract: Named): string {
  return `${SERVICE_CONTRACT_LABEL} ${contract.number} · ${clientOf(contract)}`;
}

export function inSentence(contract: Named): string {
  return `o contrato de serviço ${contract.number} com ${clientOf(contract)}`;
}

export function productLine(contract: Pick<ServiceContract, "product_name" | "harvest_name">): string {
  return [contract.product_name, contract.harvest_name].filter(Boolean).join(" · ");
}

export function periodText(from: string, until: string): string {
  return `${formatCalendarDate(from)} a ${formatCalendarDate(until)}`;
}

export function shortPeriodText(from: string, until: string): string {
  if (from.slice(0, 4) !== until.slice(0, 4)) return periodText(from, until);
  return `${formatCalendarDate(from).slice(0, 5)} a ${formatCalendarDate(until)}`;
}

export function ticketsText(total: number): string {
  return total === 1 ? "1 ticket" : `${formatCount(total)} tickets`;
}

export function countText(total: number): string {
  if (total === 0) return "Nenhum contrato";
  return total === 1 ? "1 contrato" : `${formatCount(total)} contratos`;
}

export const SERVICE_TYPES: readonly ServiceType[] = ["cleaning", "drying"];

export const SERVICE_TYPE_LABELS: Record<ServiceType, string> = { cleaning: "Limpeza", drying: "Secagem" };

export const PRICING_LABELS: Record<ServicePricing, string> = {
  per_sack: "Por saca",
  per_ton: "Por tonelada",
  per_sack_per_moisture_point: "Por ponto de umidade",
};

export const PRICING_LINES: Record<ServicePricing, string> = {
  per_sack: "Um valor por saca de 60 kg do peso usado.",
  per_ton: "Um valor por tonelada do peso usado.",
  per_sack_per_moisture_point: "Um valor por saca, por cada ponto de umidade acima da umidade base.",
};

export const PRICING_ADDONS: Record<ServicePricing, string> = {
  per_sack: "por saca",
  per_ton: "por tonelada",
  per_sack_per_moisture_point: "por saca por ponto",
};

export const BILLING_BASIS_LABELS: Record<BillingBasis, string> = {
  net_before_discounts: "Peso líquido, antes dos descontos",
  final_after_discounts: "Peso final, depois dos descontos",
};

export const BILLING_BASIS_LINES: Record<BillingBasis, string> = {
  net_before_discounts: "O peso da balança, sem os descontos de umidade e impureza.",
  final_after_discounts: "O peso que fica no estoque do cliente, já com os descontos.",
};

export function isServiceType(value: string): value is ServiceType {
  return value === "cleaning" || value === "drying";
}

export function isPricing(value: string): value is ServicePricing {
  return value === "per_sack" || value === "per_ton" || value === "per_sack_per_moisture_point";
}

export function isBillingBasis(value: string): value is BillingBasis {
  return value === "net_before_discounts" || value === "final_after_discounts";
}

export function serviceLabel(type: string): string {
  return isServiceType(type) ? SERVICE_TYPE_LABELS[type] : type;
}

export function basisLabel(basis: string): string {
  return isBillingBasis(basis) ? BILLING_BASIS_LABELS[basis] : basis;
}

export function decimalText(value: string): string {
  const [whole = "0", fraction = ""] = value.trim().split(".");
  const trimmed = fraction.replace(/0+$/, "");
  return trimmed ? `${whole},${trimmed}` : whole;
}

export function moistureText(value: string): string {
  const [whole = "0", fraction = ""] = value.trim().split(".");
  return `${whole},${(fraction || "0").slice(0, 3)}%`;
}

export function lineShortText(line: Pick<ServiceLine, "service_type" | "pricing" | "price" | "base_moisture">): string {
  const label = serviceLabel(line.service_type);
  const money = formatMoney(line.price);
  if (line.pricing === "per_ton") return `${label} · ${money} / t`;
  if (line.pricing === "per_sack_per_moisture_point") {
    return `${label} · ${money} / sc por ponto acima de ${decimalText(line.base_moisture ?? "0")}%`;
  }
  return `${label} · ${money} / sc`;
}

export function lineText(line: Pick<ServiceLine, "service_type" | "pricing" | "price" | "base_moisture">): string {
  const label = serviceLabel(line.service_type);
  return `${label} · ${linePriceText(line)}`;
}

export function linePriceText(line: Pick<ServiceLine, "pricing" | "price" | "base_moisture">): string {
  const money = formatMoney(line.price);
  if (line.pricing === "per_ton") return `${money} por tonelada`;
  if (line.pricing === "per_sack_per_moisture_point") {
    return `${money} por saca por ponto acima de ${decimalText(line.base_moisture ?? "0")}%`;
  }
  return `${money} por saca`;
}

export function hasDrying(contract: Pick<ServiceContract, "lines">): boolean {
  return contract.lines.some((line) => line.service_type === "drying");
}

export function hasPointLine(contract: Pick<ServiceContract, "lines">): boolean {
  return contract.lines.some((line) => line.pricing === "per_sack_per_moisture_point");
}

export type PaymentTerms = {
  modality: string | null;
  days: number | null;
  dueOn: string | null;
};

export function paymentTermsOf(contract: Pick<ServiceContract, "payment_modality" | "payment_term_days" | "payment_due_on">): PaymentTerms {
  return { modality: contract.payment_modality, days: contract.payment_term_days, dueOn: contract.payment_due_on };
}

export function paymentSentence(terms: PaymentTerms): string | null {
  if (terms.modality === "on_delivery") return "Cada medição é cobrada no dia dela.";
  if (terms.modality !== "term") return null;
  if (terms.dueOn) return `Cada medição é cobrada em ${formatCalendarDate(terms.dueOn)}.`;
  if (terms.days === null) return null;
  if (terms.days === 0) return "Cada medição é cobrada no mesmo dia.";
  if (terms.days === 1) return "Cada medição é cobrada 1 dia depois dela.";
  return `Cada medição é cobrada ${formatCount(terms.days)} dias depois dela.`;
}

export const FIXED_DATE_NOTE = "Se a data já tiver passado quando a medição for emitida, a conta vence no dia da emissão.";

export function dueDateOf(terms: PaymentTerms, issuedOn: string): string {
  if (terms.modality === "term" && terms.dueOn) return terms.dueOn < issuedOn ? issuedOn : terms.dueOn;
  if (terms.modality === "term" && terms.days !== null) return addDays(issuedOn, terms.days);
  return issuedOn;
}

export function waiverConsequence(product: string | null, from: string | null, until: string | null): string {
  const of = product ? `de ${product}` : "do produto";
  const start = from ? formatCalendarDate(from) : "o início do período";
  const range = until ? `entre ${start} e ${formatCalendarDate(until)}` : `de ${start} até a data que você informar`;
  return `O cliente não paga a taxa de secagem e limpeza nas retiradas ${of} com data ${range}, mesmo depois de o contrato ser encerrado. Vale só para as retiradas registradas daqui em diante: as que já existem não mudam.`;
}

export function waiverLimit(deliveryUntil: string): string {
  const [year = "0", month = "01", day = "01"] = deliveryUntil.split("-");
  const next = `${String(Number(year) + 1).padStart(4, "0")}-${month}-${day}`;
  if (month === "02" && day === "29") return `${String(Number(year) + 1).padStart(4, "0")}-02-28`;
  return next;
}

export type MoistureState =
  | { kind: "ok"; value: string }
  | { kind: "none" }
  | { kind: "many"; value: string | null }
  | { kind: "out-of-range"; value: string };

function outOfRange(value: string): boolean {
  const text = value.trim();
  if (text.startsWith("-")) return /[1-9]/.test(text);
  const [whole = "0", fraction = ""] = text.split(".");
  const integer = Number(whole);
  return integer > 100 || (integer === 100 && /[1-9]/.test(fraction));
}

export function moistureOf(ticket: Pick<TicketSummary, "moisture_values">): MoistureState {
  const values = ticket.moisture_values;
  if (values.length === 0) return { kind: "none" };
  if (values.length > 1) return { kind: "many", value: values[0] ?? null };
  const value = values[0] ?? "";
  if (outOfRange(value)) return { kind: "out-of-range", value };
  return { kind: "ok", value };
}

export const MOISTURE_TEXTS = {
  none: "Sem umidade",
  noneHidden: "sem umidade",
  many: "Há mais de um desconto marcado como umidade.",
  outOfRange: "A umidade está fora de 0 a 100%.",
  notBillable: "Não cobrável",
  notBillableTitle: "Corrija na balança para cobrar a secagem.",
  fixFirst: "Este ticket só poderá ser cobrado depois de corrigido na balança.",
} as const;

export function isNotBillable(state: MoistureState): boolean {
  return state.kind === "many" || state.kind === "out-of-range";
}

export function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

export function kilos(grams: number): string {
  return formatQuantity(grams, "kg");
}

export function ticketBasisGrams(ticket: Pick<TicketSummary, "net_weight_kg" | "final_weight_grams">, basis: string): number {
  if (basis === "final_after_discounts") return ticket.final_weight_grams ?? 0;
  return ticket.net_weight_kg * 1000;
}

function halfUp(numerator: bigint, denominator: bigint): bigint {
  return (numerator * BigInt(2) + denominator) / (denominator * BigInt(2));
}

export const EXAMPLE_GRAMS = 30_000_000;
export const EXAMPLE_MOISTURE_THOUSANDTHS = 18_000;

export function thousandthsOf(text: string): number | null {
  const match = /^(\d{1,3})(?:[.,](\d{1,3}))?$/.exec(text.trim());
  if (!match) return null;
  return Number(match[1]) * 1000 + Number((match[2] ?? "").padEnd(3, "0"));
}

function thousandthsText(value: number): string {
  const whole = Math.floor(value / 1000);
  const fraction = String(value % 1000).padStart(3, "0").replace(/0+$/, "");
  return fraction ? `${whole},${fraction}` : String(whole);
}

export function exampleLine(pricing: ServicePricing, price: number, baseThousandths: number | null): string | null {
  const grams = BigInt(EXAMPLE_GRAMS);
  const cents = BigInt(price);
  if (pricing === "per_sack") {
    return `Exemplo: um ticket de 30.000 kg (500,00 sc) paga ${formatMoney(Number(halfUp(grams * cents, BigInt(60_000))))}.`;
  }
  if (pricing === "per_ton") {
    return `Exemplo: um ticket de 30.000 kg (30 t) paga ${formatMoney(Number(halfUp(grams * cents, BigInt(1_000_000))))}.`;
  }
  if (baseThousandths === null) return null;
  const base = thousandthsText(baseThousandths);
  const points = EXAMPLE_MOISTURE_THOUSANDTHS - baseThousandths;
  if (points <= 0) {
    return `Exemplo: um ticket de 30.000 kg com 18% de umidade, base ${base}%, não paga secagem, porque a umidade não passa da base.`;
  }
  const value = halfUp(grams * cents * BigInt(points), BigInt(60_000) * BigInt(1000));
  return `Exemplo: um ticket de 30.000 kg com 18% de umidade, base ${base}%, paga ${thousandthsText(points)} pontos × 500,00 sc × ${formatMoney(price)} = ${formatMoney(Number(value))}.`;
}

export function hundredthsText(hundredths: bigint): string {
  const negative = hundredths < BigInt(0);
  const absolute = negative ? -hundredths : hundredths;
  const whole = (absolute / BigInt(100)).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  const fraction = (absolute % BigInt(100)).toString().padStart(2, "0");
  return `${negative ? "-" : ""}${whole},${fraction}`;
}

export function tonsText(grams: number): string {
  return `${hundredthsText(halfUp(BigInt(grams) * BigInt(100), BigInt(1_000_000)))} t`;
}

export function pointsText(points: string): string {
  return `${decimalText(points)} pontos`;
}
