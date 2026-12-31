import { formatMoney } from "@/lib/formatters";
import { formatDecimalQuantity } from "@/lib/units";

import type { Choice, PurchaseRequest, Quote } from "../api/purchase-requests";

export const TEXT_MAX = 200;
export const LONG_TEXT_MAX = 10_000;

export const PURCHASE_UNITS = [
  { value: "unit", label: "Unidade", plural: "unidades" },
  { value: "piece", label: "Peça", plural: "peças" },
  { value: "pair", label: "Par", plural: "pares" },
  { value: "set", label: "Jogo", plural: "jogos" },
  { value: "box", label: "Caixa", plural: "caixas" },
  { value: "pack", label: "Pacote", plural: "pacotes" },
  { value: "bale", label: "Fardo", plural: "fardos" },
  { value: "bag", label: "Saco", plural: "sacos" },
  { value: "roll", label: "Rolo", plural: "rolos" },
  { value: "bar", label: "Barra", plural: "barras" },
  { value: "can", label: "Lata", plural: "latas" },
  { value: "gallon", label: "Galão", plural: "galões" },
  { value: "bucket", label: "Balde", plural: "baldes" },
  { value: "meter", label: "Metro linear", plural: "metros lineares" },
  { value: "square_meter", label: "m²", plural: "m²" },
  { value: "cubic_meter", label: "m³", plural: "m³" },
  { value: "liter", label: "Litro", plural: "litros" },
  { value: "kilogram", label: "Quilo", plural: "quilos" },
  { value: "ton", label: "Tonelada", plural: "toneladas" },
  { value: "hour", label: "Hora", plural: "horas" },
  { value: "day", label: "Diária", plural: "diárias" },
  { value: "service", label: "Serviço", plural: "serviços" },
] as const;

export type RequestStatus =
  | "waiting"
  | "quoting"
  | "awaiting_approval"
  | "approved"
  | "rejected"
  | "bought"
  | "canceled";

export const STATUS_LABELS: Record<RequestStatus, string> = {
  waiting: "Aguardando",
  quoting: "Em cotação",
  awaiting_approval: "Aguardando aprovação",
  approved: "Aprovado",
  rejected: "Não aprovado",
  bought: "Comprado",
  canceled: "Cancelado",
};

export const OPEN_STATUSES: readonly RequestStatus[] = [
  "waiting",
  "quoting",
  "awaiting_approval",
  "approved",
  "rejected",
];

export const APPROVAL_STATUSES: readonly RequestStatus[] = ["awaiting_approval", "approved", "rejected"];

export function isRequestStatus(value: string): value is RequestStatus {
  return Object.hasOwn(STATUS_LABELS, value);
}

export function unitLabel(unit: string): string {
  return PURCHASE_UNITS.find((option) => option.value === unit)?.label ?? unit;
}

export function perUnit(unit: string): string {
  return `por ${unitLabel(unit).toLocaleLowerCase("pt-BR")}`;
}

export function quantityText({ quantity, unit }: Pick<PurchaseRequest, "quantity" | "unit">): string {
  const known = PURCHASE_UNITS.find((option) => option.value === unit);
  const name = Number(quantity) < 2 ? known?.label.toLocaleLowerCase("pt-BR") : known?.plural;
  return formatDecimalQuantity(quantity, name ?? unit);
}

export function requestSummary(request: Pick<PurchaseRequest, "number" | "quantity" | "unit" | "item">): string {
  return `Pedido ${request.number}: ${quantityText(request)} de ${request.item}.`;
}

export function joinNames(names: readonly string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} e ${names.at(-1) ?? ""}`;
}

export function cheapestQuotes(quotes: readonly Quote[]): Quote[] {
  return quotes.filter((quote) => quote.lowest);
}

export function choiceSource(choice: Pick<Choice, "store_name" | "quote_id">): string {
  return choice.quote_id === null ? `${choice.store_name}, sem cotação` : `${choice.store_name}, cotação`;
}

export function lowestLine(quotes: readonly Quote[]): string {
  const cheapest = cheapestQuotes(quotes);
  const total = cheapest[0]?.total ?? null;
  return `Menor preço: ${joinNames(cheapest.map((quote) => quote.store_name))}, ${formatMoney(total)}.`;
}

export function lowestAnnouncement(quotes: readonly Quote[]): string | null {
  if (quotes.length < 2) return null;
  return `Menor preço: ${joinNames(cheapestQuotes(quotes).map((quote) => quote.store_name))}.`;
}

export function cheaperText(quotes: readonly Quote[]): string | null {
  const cheapest = cheapestQuotes(quotes)[0];
  if (!cheapest) return null;
  return `Há uma mais barata: ${[cheapest.store_name, cheapest.model, formatMoney(cheapest.total)].filter(Boolean).join(", ")}.`;
}

export function chosenText(request: Pick<PurchaseRequest, "mark" | "quotes" | "lowest_total">): string | null {
  const quote = request.quotes?.find((item) => item.id === request.mark?.quote_id);
  if (!quote) return null;
  const more = quote.total - (request.lowest_total ?? quote.total);
  return [
    `Escolhida: ${quote.store_name}, ${formatMoney(quote.total)}`,
    request.mark?.reason ? `Motivo: ${request.mark.reason}` : null,
    (request.quotes?.length ?? 0) < 2 ? null : more > 0 ? `${formatMoney(more)} a mais que o menor preço.` : "É o menor preço.",
  ]
    .filter(Boolean)
    .join(" · ");
}

export function storeCountText(count: number): string {
  return count === 1 ? "1 loja" : `${count} lojas`;
}

export function requestCountText(count: number): string {
  return count === 1 ? "1 pedido" : `${count} pedidos`;
}

export function hasQuotes(request: Pick<PurchaseRequest, "quotes">): boolean {
  return (request.quotes?.length ?? 0) > 0;
}

export function backToText(request: Pick<PurchaseRequest, "quotes">): string {
  return hasQuotes(request) ? "Em cotação" : "Aguardando";
}
