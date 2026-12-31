import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { valueOf } from "@/lib/grain-value";
import { addDays } from "@/lib/period";
import { GRAMS_PER_SACA, formatQuantity } from "@/lib/units";

export const CONTRACT_KINDS = ["sale", "purchase"] as const;
export type ContractKind = (typeof CONTRACT_KINDS)[number];

export const PRICINGS = ["fixed", "to_be_fixed"] as const;
export type Pricing = (typeof PRICINGS)[number];
export type ContractPricing = Pricing | "board_price";

export const PAYMENT_MODALITIES = ["term", "on_fixation", "on_delivery"] as const;
export type PaymentModality = (typeof PAYMENT_MODALITIES)[number];

export const CONTRACT_STATUSES = ["open", "closed"] as const;
export type ContractStatus = (typeof CONTRACT_STATUSES)[number];

export const COMMERCIAL_STATUSES = ["pending", "priced", "canceled", "reverted"] as const;
export type CommercialStatus = (typeof COMMERCIAL_STATUSES)[number];

export function isContractKind(value: unknown): value is ContractKind {
  return value === "sale" || value === "purchase";
}

export function isPricing(value: unknown): value is Pricing {
  return value === "fixed" || value === "to_be_fixed";
}

export function isContractPricing(value: unknown): value is ContractPricing {
  return isPricing(value) || value === "board_price";
}

export function isPaymentModality(value: unknown): value is PaymentModality {
  return PAYMENT_MODALITIES.some((modality) => modality === value);
}

export function isCommercialStatus(value: unknown): value is CommercialStatus {
  return COMMERCIAL_STATUSES.some((status) => status === value);
}

export function kindOfContract(kind: string): ContractKind {
  return kind === "sale" ? "sale" : "purchase";
}

export function otherKind(kind: ContractKind): ContractKind {
  return kind === "sale" ? "purchase" : "sale";
}

export const CONTRACT_KIND_TEXTS: Readonly<
  Record<
    ContractKind,
    {
      badge: string;
      word: string;
      operation: string;
      operations: string;
      partner: string;
      partnerChoice: string;
      covered: string;
      uncovered: string;
      explanation: string;
    }
  >
> = {
  sale: {
    badge: "Venda",
    word: "venda",
    operation: "venda",
    operations: "vendas",
    partner: "Comprador",
    partnerChoice: "Escolha o comprador.",
    covered: "Coberto",
    uncovered: "Descoberto",
    explanation: "Você vende o grão a um comprador.",
  },
  purchase: {
    badge: "Compra",
    word: "compra",
    operation: "compra",
    operations: "compras",
    partner: "Produtor",
    partnerChoice: "Escolha o produtor.",
    covered: "Com destino",
    uncovered: "Sem destino",
    explanation: "Você compra o grão de um produtor.",
  },
};

export const CONTRACT_STATUS_TEXTS: Readonly<Record<ContractStatus, string>> = {
  open: "Aberto",
  closed: "Encerrado",
};

export const MODALITY_TEXTS: Readonly<Record<PaymentModality, { label: string; line: string }>> = {
  term: { label: "A prazo", line: "Paga depois da entrega, em dias ou numa data." },
  on_fixation: { label: "Por fixação", line: "Paga depois de cada fixação do preço." },
  on_delivery: { label: "Sobre rodas", line: "Paga no dia da entrega." },
};

export const PRICING_TEXTS: Readonly<Record<Pricing, { label: string; line: string }>> = {
  fixed: { label: "Preço fixo", line: "O contrato tem um preço por saca." },
  to_be_fixed: { label: "A fixar", line: "O preço será definido depois, em cada fixação." },
};

export const TO_BE_FIXED_LABEL = "A fixar";
export const NOT_BY_VALUE_TEXT = "não se aplica a contrato por valor";
export const CONTRACT_HAS_DELIVERIES = "Tem entregas ou fixações.";
export const FIXED_DATE_NOTE =
  "Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega.";

export type ContractTerms = {
  kind: ContractKind;
  pricing: ContractPricing;
  modality: PaymentModality;
  days: number | null;
  dueOn: string | null;
  premium: number | null;
  byValue?: boolean;
};

export function termsOf(contract: {
  kind: string;
  pricing: string;
  payment_modality: string;
  payment_term_days: number | null;
  payment_due_on: string | null;
  premium: number | null;
  agreed_value?: number | null;
}): ContractTerms | null {
  if (!isContractPricing(contract.pricing) || !isPaymentModality(contract.payment_modality)) return null;
  return {
    kind: kindOfContract(contract.kind),
    pricing: contract.pricing,
    modality: contract.payment_modality,
    days: contract.payment_term_days,
    dueOn: contract.payment_due_on,
    premium: contract.premium,
    byValue: contract.agreed_value != null,
  };
}

function daysText(days: number): string {
  if (days === 0) return "no mesmo dia";
  if (days === 1) return "1 dia depois dela";
  return `${formatCount(days)} dias depois dela`;
}

function shortDays(days: number): string {
  if (days === 0) return "no dia";
  if (days === 1) return "1 dia";
  return `${formatCount(days)} dias`;
}

function premiumText(premium: number | null): string {
  return formatMoney(premium ?? 0);
}

function purchaseSentence(terms: ContractTerms): string | null {
  const { pricing, modality, days, dueOn } = terms;
  const premium = premiumText(terms.premium);
  if (pricing === "fixed") {
    if (modality === "on_delivery") return "Cada compra é paga no dia dela.";
    if (modality !== "term") return null;
    if (dueOn) return `Cada compra é paga em ${formatCalendarDate(dueOn)}.`;
    return days === null ? null : `Cada compra é paga ${daysText(days)}.`;
  }
  if (modality === "on_fixation") {
    return days === null
      ? null
      : `Cada fixação é uma compra, ao preço da última lousa lançada mais ${premium} por saca, paga ${daysText(days)}.`;
  }
  if (modality === "on_delivery") {
    return `Cada compra é feita ao preço da última lousa lançada mais ${premium} por saca e paga no dia dela.`;
  }
  if (dueOn) {
    return `Cada compra é feita ao preço da última lousa lançada mais ${premium} por saca e paga em ${formatCalendarDate(dueOn)}.`;
  }
  return days === null
    ? null
    : `Cada compra é feita ao preço da última lousa lançada mais ${premium} por saca e paga ${daysText(days)}.`;
}

function saleSentence(terms: ContractTerms): string | null {
  const { pricing, modality, days, dueOn } = terms;
  if (pricing === "fixed") {
    if (modality === "on_delivery") return "Cada venda é cobrada no dia dela.";
    if (modality !== "term") return null;
    if (dueOn) return `Cada venda é cobrada em ${formatCalendarDate(dueOn)}.`;
    return days === null ? null : `Cada venda é cobrada ${daysText(days)}.`;
  }
  if (modality === "on_fixation") {
    return days === null ? null : `Cada fixação gera uma cobrança, ${daysText(days)}.`;
  }
  if (modality === "on_delivery") return "Cada fixação gera uma cobrança que vence no dia da fixação.";
  if (dueOn) {
    return `Cada fixação gera uma cobrança que vence em ${formatCalendarDate(dueOn)}, nunca antes da fixação.`;
  }
  return days === null ? null : `Cada fixação gera uma cobrança que vence ${daysText(days)}.`;
}

function paidWhen({ modality, days, dueOn }: Pick<ContractTerms, "modality" | "days" | "dueOn">): string | null {
  if (modality === "on_delivery") return "no dia dela";
  if (modality !== "term") return null;
  if (dueOn) return `em ${formatCalendarDate(dueOn)}`;
  return days === null ? null : daysText(days);
}

function boardPriceSentence(terms: ContractTerms): string | null {
  const when = paidWhen(terms);
  if (when === null) return null;
  const premium = terms.premium ? ` mais ${formatMoney(terms.premium)} por saca` : "";
  return terms.kind === "purchase"
    ? `Cada compra usa a lousa do dia${premium} e é paga ${when}.`
    : `Cada venda usa a lousa do dia${premium} e é cobrada ${when}.`;
}

export function paymentSentence(terms: ContractTerms): string | null {
  if (terms.byValue && terms.pricing !== "fixed") return boardPriceSentence(terms);
  return terms.kind === "purchase" ? purchaseSentence(terms) : saleSentence(terms);
}

export function paymentShort(terms: Pick<ContractTerms, "modality" | "days" | "dueOn">): string {
  const label = MODALITY_TEXTS[terms.modality].label;
  if (terms.modality === "on_delivery") return label;
  if (terms.modality === "term" && terms.dueOn) return `${label} · em ${formatCalendarDate(terms.dueOn)}`;
  return terms.days === null ? label : `${label} · ${shortDays(terms.days)}`;
}

export function contractPaymentShort(contract: Parameters<typeof termsOf>[0]): string | null {
  const terms = termsOf(contract);
  return terms ? paymentShort(terms) : null;
}

export function contractPaymentSentence(contract: Parameters<typeof termsOf>[0]): string | null {
  const terms = termsOf(contract);
  return terms ? paymentSentence(terms) : null;
}

export type FixationDue =
  | { kind: "days"; days: number; on: string }
  | { kind: "same-day"; on: string }
  | { kind: "date"; on: string };

export function fixationDue(terms: Pick<ContractTerms, "modality" | "days" | "dueOn">, fixedOn: string): FixationDue {
  if (terms.modality === "on_delivery") return { kind: "same-day", on: fixedOn };
  if (terms.modality === "term" && terms.dueOn) {
    return terms.dueOn < fixedOn ? { kind: "same-day", on: fixedOn } : { kind: "date", on: terms.dueOn };
  }
  const days = terms.days ?? 0;
  return days === 0 ? { kind: "same-day", on: fixedOn } : { kind: "days", days, on: addDays(fixedOn, days) };
}

export function fixationDueText(due: FixationDue): string {
  const date = formatCalendarDate(due.on);
  if (due.kind === "date") return `que vence em ${date}`;
  if (due.kind === "same-day") return `que vence no dia da fixação (${date})`;
  const days = due.days === 1 ? "1 dia" : `${formatCount(due.days)} dias`;
  return `que vence ${days} depois da fixação (${date})`;
}

export function deliveryEndOf(harvest: { ends_on: string }, from: string): string {
  return harvest.ends_on < from ? "" : harvest.ends_on;
}

export function toDeliverOf(contract: { quantity: number | null; delivered: number }): number | null {
  return contract.quantity === null ? null : Math.max(0, contract.quantity - contract.delivered);
}

export function shortfallSuggestion(
  missing: number,
  contractPrice: number | null | undefined,
  boardPrice: number | null | undefined,
): number | null {
  if (contractPrice == null || boardPrice == null) return null;
  const amount = valueOf(missing, boardPrice - contractPrice);
  return amount > 0 ? amount : null;
}

export function contractCountText(count: number): string {
  return count === 1 ? "1 contrato" : `${formatCount(count)} contratos`;
}

export const NO_NUMBER_TEXT = "sem número";

export type NamedContract = { kind: string; number: string | null; partner_name: string | null };

function partnerOfContract(contract: Pick<NamedContract, "partner_name">): string {
  return contract.partner_name ?? "Parceiro removido";
}

function kindWithNumber(contract: Pick<NamedContract, "kind" | "number">): string {
  const word = CONTRACT_KIND_TEXTS[kindOfContract(contract.kind)].word;
  return contract.number ? `${word} ${contract.number}` : word;
}

export function contractTitle(contract: NamedContract): string {
  return `Contrato de ${kindWithNumber(contract)} · ${partnerOfContract(contract)}`;
}

export function contractInSentence(contract: NamedContract): string {
  return `o contrato de ${kindWithNumber(contract)} com ${partnerOfContract(contract)}`;
}

export function contractWithPartner(contract: NamedContract): string {
  return `Contrato de ${kindWithNumber(contract)} com ${partnerOfContract(contract)}`;
}

export function contractShortName(contract: Pick<NamedContract, "number" | "partner_name">): string {
  return contract.number ?? partnerOfContract(contract);
}

export function barterQuantity(totalCents: number, pricePerSack: number): number {
  const hundredths = Math.floor((totalCents * 200 + pricePerSack) / (pricePerSack * 2));
  return hundredths * (GRAMS_PER_SACA / 100);
}

function lowerFirst(text: string): string {
  return text.charAt(0).toLowerCase() + text.slice(1);
}

export function barterSentence(barter: number, cash: number, sentence: string | null): string | null {
  if (sentence === null || barter <= 0) return sentence;
  if (cash <= 0) {
    return `Todas as sacas pagam a troca, sem movimentar conta. Se entregar mais que o contrato, o excedente segue: ${lowerFirst(sentence)}`;
  }
  return `As primeiras ${formatQuantity(barter, "sc")} pagam a troca, sem movimentar conta. As outras ${formatQuantity(cash, "sc")}: ${lowerFirst(sentence)}`;
}

export function contractBarterSentence(
  contract: Parameters<typeof termsOf>[0] & { quantity: number | null; barter: { quantity: number } | null },
): string | null {
  const sentence = contractPaymentSentence(contract);
  if (!contract.barter || contract.quantity === null) return sentence;
  return barterSentence(contract.barter.quantity, contract.quantity - contract.barter.quantity, sentence);
}

export function additionalBuyerIdsOf(contract: { buyers?: readonly { partner_id: string; principal: boolean }[] | null }): string[] {
  return (contract.buyers ?? []).filter((buyer) => !buyer.principal).map((buyer) => buyer.partner_id);
}
