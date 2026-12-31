import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { formatPercent } from "@/lib/percent";

import { CONTRACT_KIND_TEXTS, kindOfContract } from "./contracts";

export const RATE_KINDS = ["per_sack", "percentage", "fixed"] as const;
export type RateKind = (typeof RATE_KINDS)[number];

export const LEFTOVER_BY_RATE_OFFERED: boolean = false;

export const FIXED_PAID =
  "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda.";
export const FIXED_PAID_UNKNOWN =
  "Você não vê os pagamentos do corretor. Se a comissão dele já tem pagamento, mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago, e a data não muda.";

export function isRateKind(value: unknown): value is RateKind {
  return RATE_KINDS.some((kind) => kind === value);
}

export const RATE_KIND_TEXTS: Readonly<Record<RateKind, { label: string; line: string; shown: string }>> = {
  per_sack: {
    label: "Por saca",
    line: "Um valor em reais por saca entregue.",
    shown: "Campos da comissão por saca mostrados",
  },
  percentage: {
    label: "Percentual",
    line: "Uma parte do valor de cada entrega.",
    shown: "Campos do percentual mostrados",
  },
  fixed: {
    label: "Valor fixo",
    line: "Um valor só, para o contrato todo.",
    shown: "Campos do valor fixo mostrados",
  },
};

export type Rate = { kind: string; value: number | string };

export type RateTerms =
  | { kind: "per_sack"; cents: number }
  | { kind: "percentage"; percent: string }
  | { kind: "fixed"; cents: number };

function centsOf(value: number | string): number | null {
  if (typeof value === "number") return Number.isSafeInteger(value) ? value : null;
  return /^-?\d+$/.test(value.trim()) ? Number(value.trim()) : null;
}

export function rateTerms(rate: Rate): RateTerms | null {
  if (rate.kind === "percentage") return { kind: "percentage", percent: String(rate.value) };
  if (rate.kind !== "per_sack" && rate.kind !== "fixed") return null;
  const cents = centsOf(rate.value);
  return cents === null ? null : { kind: rate.kind, cents };
}

function deliveryWord(contractKind: string): string {
  return CONTRACT_KIND_TEXTS[kindOfContract(contractKind)].word;
}

export function rateInWords(terms: RateTerms, contractKind: string, onNet?: boolean): string {
  if (terms.kind === "per_sack") return `${formatMoney(terms.cents)} por saca de cada ${deliveryWord(contractKind)}`;
  if (terms.kind === "percentage") {
    const basis = contractKind === "purchase" && onNet !== undefined ? (onNet ? " líquido" : " bruto") : "";
    return `${formatPercent(terms.percent)} do valor${basis} de cada ${deliveryWord(contractKind)}`;
  }
  return `${formatMoney(terms.cents)} por este contrato`;
}

export function rateText(rate: Rate, contractKind: string, onNet?: boolean): string {
  const terms = rateTerms(rate);
  return terms ? rateInWords(terms, contractKind, onNet) : "";
}

export function rateShort(rate: Rate): string {
  const terms = rateTerms(rate);
  if (!terms) return "";
  if (terms.kind === "per_sack") return `${formatMoney(terms.cents)} / sc`;
  if (terms.kind === "percentage") return formatPercent(terms.percent);
  return RATE_KIND_TEXTS.fixed.label;
}

export function commissionSentence({
  broker,
  terms,
  contractKind,
  dueOn,
  onNet,
}: {
  broker: string;
  terms: RateTerms;
  contractKind: string;
  dueOn: string | null;
  onNet?: boolean;
}): string {
  const earns = `O corretor ${broker} ganha ${rateInWords(terms, contractKind, onNet)}.`;
  if (dueOn) return `${earns} A companhia paga em ${formatCalendarDate(dueOn)}.`;
  const waits =
    terms.kind === "fixed" ? "a comissão fica a pagar, sem data." : "as comissões ficam a pagar, sem data.";
  return `${earns} Ainda não há data de pagamento: ${waits}`;
}

export const COMMISSION_STATUSES = ["pending", "earned", "canceled", "reverted", "reversed"] as const;
export type CommissionStatus = (typeof COMMISSION_STATUSES)[number];

export function isCommissionStatus(value: unknown): value is CommissionStatus {
  return COMMISSION_STATUSES.some((status) => status === value);
}

export const COMMISSION_STATUS_TEXTS: Readonly<Record<CommissionStatus, { badge: string; filter: string }>> = {
  pending: { badge: "Aguardando preço", filter: "Aguardando preço" },
  earned: { badge: "Ganha", filter: "Ganhas" },
  canceled: { badge: "Cancelada", filter: "Canceladas" },
  reverted: { badge: "Revertida", filter: "Revertidas" },
  reversed: { badge: "Estornada", filter: "Estornadas" },
};

export const WITHOUT_DUE_DATE = "a pagar, sem data";
export const WITHOUT_DUE_DATE_LABEL = "A pagar, sem data";
export const NO_DATE_BADGE = "Sem data";
export const COMMISSIONS_NO_PERMISSION = "Você não tem permissão para ver as comissões do corretor.";

export function commissionCountText(count: number): string {
  return count === 1 ? "1 comissão" : `${formatCount(count)} comissões`;
}

export function deliveryCommissionText(commission: { value: number | null; status: string }): string {
  if (commission.value === null) return "Aguardando o preço";
  const status = isCommissionStatus(commission.status)
    ? COMMISSION_STATUS_TEXTS[commission.status].badge
    : commission.status;
  return `${formatMoney(commission.value)} · ${status}`;
}
