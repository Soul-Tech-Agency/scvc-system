import { formatCount, formatMoney } from "@/lib/formatters";

import { purchaseCountText } from "./commercial";
import { WITHHOLDING_PATHS } from "./paths";

export const WAITING_FOR_NOTE_ID = "compras-a-espera-de-nota";

export const WAITING_FOR_NOTE_TEXTS = {
  title: "Compras à espera de nota",
  lead: "Confira se a nota do produtor já existe e não foi lançada. Uma compra respondida «Tem nota» fica aqui até a nota ser lançada no sistema.",
  paidLead: "Estas guias já foram pagas. Lançar a nota não muda o valor pago.",
  guides: "Guias",
  toPay: "A pagar",
  paid: "Já pagas",
  month: "Mês",
  allMonths: "Todos os meses",
  openGuide: "Abrir a guia",
  guidePaid: "Guia paga",
  attach: "Lançar nota",
  seePaid: "Ver essas compras",
  seeToPay: "Ver guias a pagar",
  seeAllMonths: "Ver todos os meses",
  noneToPay: "Nenhuma compra à espera de nota nas guias a pagar.",
  nonePaid: "Nenhuma compra à espera de nota nas guias já pagas.",
  noneInGuide: "Nenhuma compra à espera de nota nesta guia.",
  seePurchases: "Ver as compras",
};

type Waiting = { purchases_count: number; amount: number };

const DAY_MS = 86_400_000;

export function waitingSummary({ purchases_count, amount }: Waiting, guides: number): string {
  const guidesText = guides === 1 ? "1 guia" : `${formatCount(guides)} guias`;
  return `${purchaseCountText(purchases_count)} · ${formatMoney(amount)} de imposto · ${guidesText}`;
}

export function timeLeftText(dueOn: string, today: string): string | null {
  const days = (Date.parse(dueOn) - Date.parse(today)) / DAY_MS;
  if (days < 0) return null;
  const when = days === 0 ? "vence hoje" : days === 1 ? "vence amanhã" : `vence em ${formatCount(days)} dias`;
  return `Ainda dá tempo de conferir: ${when}.`;
}

export function waitingInPaidText(count: number): string {
  return `Há também ${purchaseCountText(count)} sem nota em guias já pagas.`;
}

export function guideWaitingText({ purchases_count, amount }: Waiting, paid: boolean): string {
  const waiting =
    purchases_count === 1 ? "1 compra desta guia está" : `${formatCount(purchases_count)} compras desta guia estão`;
  return `${waiting} à espera de nota (${formatMoney(amount)}).${paid ? "" : " Confira antes de pagar."}`;
}

export function waitingForNotePath(titleId: string, paid: boolean): string {
  const query = new URLSearchParams({ ...(paid ? { nota_guias: "pagas" } : {}), nota_guia: titleId });
  return `${WITHHOLDING_PATHS.list}?${query.toString()}#${WAITING_FOR_NOTE_ID}`;
}
