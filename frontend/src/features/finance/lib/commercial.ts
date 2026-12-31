import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { addDays } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import type { Purchase } from "../api/purchases";
import type { Sale, SaleItem } from "../api/sales";
import type { DefaultTerm } from "../api/settings";
import type { Withdrawal } from "../api/withdrawals";
import type { ContractTerms } from "./contracts";
import { brasiliaParts } from "./moment";

export const REMOVED_PRODUCER_LABEL = "Produtor removido";
export const NO_BUYER_LABEL = "Sem comprador";
export const WITHOUT_HARVEST_TEXT = "Sem safra";

export const REJECTION_TEXTS: Readonly<Record<string, string>> = {
  invalid: "A quantidade da compra é inválida.",
  insufficient_stock: "O produtor não tinha mais essa quantidade no estoque.",
  product_not_found: "O produto não existe mais no estoque.",
  owner_not_found: "O produtor não existe mais no sistema.",
  harvest_not_found: "A safra não existe mais, ou não é a do produto.",
};

export const UNKNOWN_REJECTION_TEXT = "O estoque recusou a compra.";

export type RejectionCause = { text: string; code: string | null };

export function rejectionCause(code: string): RejectionCause {
  const known = REJECTION_TEXTS[code];
  return known ? { text: known, code: null } : { text: UNKNOWN_REJECTION_TEXT, code };
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function purchaseCountText(count: number): string {
  return plural(count, "compra", "compras");
}

export function saleCountText(count: number): string {
  return plural(count, "venda", "vendas");
}

export function sacksText(grams: number | null): string {
  return formatQuantity(grams, "sc");
}

export function producerName(record: Pick<Purchase | Withdrawal, "producer_name">): string {
  return record.producer_name ?? REMOVED_PRODUCER_LABEL;
}

export function buyerName(sale: Pick<Sale, "buyer_id" | "buyer_name">): string {
  if (sale.buyer_id === null) return NO_BUYER_LABEL;
  return sale.buyer_name ?? "Parceiro removido";
}

export function productAndHarvest(record: {
  product_name: string | null;
  harvest_id: string | null;
  harvest_name: string | null;
}): string {
  const product = record.product_name ?? "Produto removido";
  const harvest = record.harvest_id === null ? WITHOUT_HARVEST_TEXT : (record.harvest_name ?? "Safra removida");
  return `${product} · ${harvest}`;
}

export function operationTitle(word: "Compra" | "Venda" | "Retirada", productName: string | null): string {
  return productName ? `${word} de ${productName}` : word;
}

function momentText(at: string | null): string | null {
  if (!at) return null;
  const { date, time } = brasiliaParts(at);
  return `${time} de ${formatCalendarDate(date)}`;
}

export function purchaseMomentText(purchase: Pick<Purchase, "purchased_on" | "purchased_at">): string {
  const day = formatCalendarDate(purchase.purchased_on);
  return purchase.purchased_at ? `${day} às ${brasiliaParts(purchase.purchased_at).time}` : day;
}

export function purchasePrice(purchase: Pick<Purchase, "items">): number | null {
  return purchase.items[0]?.price_per_sack ?? null;
}

export type PurchasePart = { quantity: number; price: number; value: number; above: boolean };

export function purchaseParts(
  purchase: Pick<Purchase, "quantity" | "value" | "over_contract">,
): PurchasePart[] | null {
  const over = purchase.over_contract;
  if (!over || over.quantity === null || over.value === null || purchase.value === null) return null;
  return [
    {
      quantity: purchase.quantity - over.quantity,
      price: over.contract_price_per_sack,
      value: purchase.value - over.value,
      above: false,
    },
    { quantity: over.quantity, price: over.price_per_sack, value: over.value, above: true },
  ].filter((part) => part.quantity > 0);
}

function partText({ quantity, price }: PurchasePart): string {
  return `${sacksText(quantity)} a ${formatMoney(price)}`;
}

export function partOrigin({ above }: PurchasePart): string {
  return above ? "Acima do contrato" : "Preço do contrato";
}

export function partsText(parts: readonly PurchasePart[]): string {
  return parts.map((part) => `${partText(part)} (${partOrigin(part).toLowerCase()})`).join(" e ");
}

const AVERAGE_PRICE = "Preço médio";

export function purchasePriceSource(purchase: Purchase): string | null {
  if (purchasePrice(purchase) === null) return null;
  if (purchase.over_contract && !purchaseParts(purchase)) return AVERAGE_PRICE;
  if (purchase.spot_price && purchase.contract_id) {
    return `Preço digitado (lousa ${formatMoney(purchase.spot_price.board_price)})`;
  }
  if (purchase.spot_price) {
    return `Lousa ${formatMoney(purchase.spot_price.board_price)} ${purchase.spot_price.premium < 0 ? "-" : "+"} ${formatMoney(Math.abs(purchase.spot_price.premium))}`;
  }
  if (purchase.contract_pricing === "fixed") {
    return purchase.contract_number
      ? `Contrato ${purchase.contract_number}`
      : `Contrato de ${purchase.contract_partner_name ?? "Parceiro removido"}`;
  }
  const board = purchase.items[0]?.board_price ?? null;
  if (purchase.contract_id && board !== null) {
    return `Lousa ${formatMoney(board)} + ${formatMoney(purchase.contract_premium ?? 0)} (contrato)`;
  }
  return board === null ? "Preço digitado" : null;
}

export function purchasePriceOrigin(purchase: Purchase): string | null {
  if (purchasePrice(purchase) === null) return null;
  if (purchase.over_contract) return AVERAGE_PRICE;
  if (purchase.spot_price && purchase.contract_id) {
    const since = momentText(purchase.spot_price.board_price_effective_at);
    return `Preço digitado (lousa de ${formatMoney(purchase.spot_price.board_price)}${since ? `, desde ${since}` : ""})`;
  }
  if (purchase.spot_price) {
    const since = momentText(purchase.spot_price.board_price_effective_at);
    return `Lousa de ${formatMoney(purchase.spot_price.board_price)}${since ? ` (desde ${since})` : ""} ${purchase.spot_price.premium < 0 ? "menos desconto" : "mais adicional"} de ${formatMoney(Math.abs(purchase.spot_price.premium))}`;
  }
  if (purchase.contract_pricing === "fixed") return "Preço do contrato";
  const item = purchase.items[0];
  if (purchase.contract_id && item && item.board_price !== null) {
    const since = momentText(item.board_price_effective_at);
    return `Lousa de ${formatMoney(item.board_price)}${since ? ` (desde ${since})` : ""} mais adicional do contrato de ${formatMoney(purchase.contract_premium ?? 0)}`;
  }
  return item && item.board_price === null ? "Preço digitado" : null;
}

export function purchaseUsedBoardPrice(purchase: Purchase): boolean {
  return purchase.spot_price !== null || (purchase.items[0]?.board_price ?? null) !== null;
}

export type SalePriceSummary =
  | { kind: "single"; price: number }
  | { kind: "various" }
  | { kind: "fixation"; unpriced: number }
  | { kind: "none" };

export function pricedItems(sale: Pick<Sale, "items">): SaleItem[] {
  return sale.items.filter((item) => item.price_per_sack !== null);
}

export function salePriceSummary(sale: Pick<Sale, "items" | "price_per_sack" | "unpriced_quantity">): SalePriceSummary {
  const priced = pricedItems(sale);
  if (priced.length === 0) {
    return sale.price_per_sack !== null && sale.unpriced_quantity <= 0
      ? { kind: "single", price: sale.price_per_sack }
      : { kind: "none" };
  }
  if (sale.unpriced_quantity > 0) return { kind: "fixation", unpriced: sale.unpriced_quantity };
  const prices = new Set(priced.map((item) => item.price_per_sack));
  const [first] = priced;
  if (prices.size > 1 || !first || first.price_per_sack === null) return { kind: "various" };
  return { kind: "single", price: first.price_per_sack };
}

export function pricedValue(sale: Pick<Sale, "items" | "value">): number | null {
  if (sale.value !== null) return sale.value;
  const values = sale.items.map((item) => item.value).filter((value): value is number => value !== null);
  return values.length === 0 ? null : values.reduce((sum, value) => sum + value, 0);
}

export function unpricedText(grams: number): string {
  return `${sacksText(grams)} sem preço`;
}

export type SaleOrigin = "ticket" | "transfer" | "manual";

export function saleOrigin(sale: Pick<Sale, "ticket_id" | "movement_kind">): SaleOrigin {
  if (sale.ticket_id) return "ticket";
  return sale.movement_kind === "transfer" ? "transfer" : "manual";
}

export function ticketText(code: string | null): string {
  return `Ticket ${code ?? ""}`.trim();
}

export function saleItemOrigin(sale: Sale, item: SaleItem): string {
  if (item.fixation_id) return `Fixação de ${formatCalendarDate(item.fixation_fixed_on)}`;
  if (item.board_price_id && item.board_price !== null) {
    const since = momentText(item.board_price_effective_at);
    const markup = item.price_per_sack === null ? null : item.price_per_sack - item.board_price;
    const base = `Lousa de ${formatMoney(item.board_price)}${since ? ` (desde ${since})` : ""}`;
    if (markup === null) return base;
    const extra = sale.contract_pricing === "board_price" ? "adicional do contrato" : "acréscimo da retirada";
    return `${base} mais ${extra} de ${formatMoney(markup)}`;
  }
  if (item.price_per_sack === null) {
    if (sale.contract_pricing === "board_price") return "Sem preço: falta a lousa do dia da saída ou o mês está fechado";
    return sale.contract_pricing === "to_be_fixed" ? "Sem preço: espera uma fixação" : "Sem preço";
  }
  if (sale.price_per_sack !== null) return "Preço digitado";
  if (sale.contract_pricing === "fixed") return "Preço do contrato";
  return "Preço digitado";
}

export function saleUsedBoardPrice(sale: Pick<Sale, "items">): boolean {
  return sale.items.some((item) => item.board_price_id !== null);
}

export function saleMissingPrice(sale: Pick<Sale, "items" | "price_per_sack" | "unpriced_quantity">): boolean {
  if (sale.unpriced_quantity > 0) return true;
  return pricedItems(sale).length === 0 && sale.price_per_sack === null;
}

export type FixationReceivable = { id: string; amount: number | null; status: string | null; offsetOnly?: boolean; offsetAmount?: number; fixedOn: string | null };

export function fixationReceivables(sale: Pick<Sale, "items">): FixationReceivable[] {
  const seen = new Map<string, FixationReceivable>();
  for (const item of sale.items) {
    if (!item.fixation_receivable_id || seen.has(item.fixation_receivable_id)) continue;
    seen.set(item.fixation_receivable_id, {
      id: item.fixation_receivable_id,
      amount: item.fixation_receivable_amount,
      status: item.fixation_receivable_status,
      offsetOnly: item.fixation_receivable_offset_only,
      offsetAmount: item.fixation_receivable_encontro_amount,
      fixedOn: item.fixation_fixed_on,
    });
  }
  return [...seen.values()];
}

export type TitleWord = "pagar" | "receber";

function daysAfter(days: number, operation: string): string {
  return days === 1 ? `1 dia depois da ${operation}` : `${formatCount(days)} dias depois da ${operation}`;
}

export function contractDueSentence(
  terms: Pick<ContractTerms, "modality" | "days" | "dueOn">,
  date: string,
  word: TitleWord,
): string {
  const start = `A conta a ${word} vence em`;
  const operation = word === "pagar" ? "compra" : "venda";
  if (terms.modality === "on_delivery") return `${start} ${formatCalendarDate(date)}.`;
  if (terms.modality === "term" && terms.dueOn) {
    return terms.dueOn < date
      ? `${start} ${formatCalendarDate(date)}: a data do contrato já passou.`
      : `${start} ${formatCalendarDate(terms.dueOn)}.`;
  }
  const days = terms.days ?? 0;
  if (days === 0) return `${start} ${formatCalendarDate(date)}.`;
  const dueOn = addDays(date, days);
  if (!isCalendarDate(dueOn)) return "";
  const due = formatCalendarDate(dueOn);
  return terms.modality === "term" ? `${start} ${due}, ${daysAfter(days, operation)}.` : `${start} ${due}.`;
}

export function contractDueDate(terms: Pick<ContractTerms, "modality" | "days" | "dueOn">, date: string): string {
  if (terms.modality === "on_delivery") return date;
  if (terms.modality === "term" && terms.dueOn) return terms.dueOn < date ? date : terms.dueOn;
  return addDays(date, terms.days ?? 0);
}

export function spotDueSentence(date: string, word: TitleWord): string {
  return `A conta a ${word} vence em ${formatCalendarDate(date)}.`;
}

export function defaultDueSentence(term: DefaultTerm, word: TitleWord, fromToday = false): string {
  const days = plural(term.business_days, "dia útil", "dias úteis");
  const start = fromToday ? "de hoje" : word === "pagar" ? "da compra" : "da venda";
  return `A conta a ${word} vence em ${formatCalendarDate(term.due_on)}: ${days} depois ${start}, o prazo padrão da companhia.`;
}

export function keptDueSentence(date: string, word: TitleWord): string {
  return `A conta a ${word} vence em ${formatCalendarDate(date)}, como já estava.`;
}

export function typedDueSentence(due: string, standard: string | null, word: TitleWord, kept = false): string {
  const sentence = spotDueSentence(due, word);
  if (standard === null) return sentence;
  return `${sentence} ${kept ? "Antes, vencia em" : "O padrão seria"} ${formatCalendarDate(standard)}.`;
}

export function installmentsDueSentence(dates: readonly string[]): string | null {
  const sorted = [...dates].filter(Boolean).sort();
  const first = sorted[0];
  const last = sorted.at(-1);
  if (!first || !last) return null;
  if (sorted.length === 1) return spotDueSentence(first, "pagar");
  return `A conta a pagar vence em ${formatCount(sorted.length)} parcelas, de ${formatCalendarDate(first)} a ${formatCalendarDate(last)}.`;
}

export const LATER_DUE_SENTENCE = "A conta a pagar nasce quando o preço for definido.";
