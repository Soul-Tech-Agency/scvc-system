import { formatCount, formatMoney } from "@/lib/formatters";

import { WITHHELD_TAX_ORIGIN } from "./labels";

export const GUIDES_TEXTS = {
  title: "Guias do período",
  guide: "Guia",
  original: "Valor original",
  reversed: "Estornado",
  paid: "Pago",
  open: "A pagar",
  difference: "A mais",
  status: "Situação",
  whole: "As guias somam todas as compras do mês, mesmo com a lista filtrada.",
  emptied: "Todas as compras desta guia saíram dela. Uma compra nova do mês abre outra guia.",
};

const GUIDE_LIST = new Intl.ListFormat("pt-BR", { type: "conjunction" });

type GuideName = { tax_name: string; title_number?: number | null };

export const SPLIT_GUIDE_TEXTS = {
  title: "Imposto em mais de uma guia",
  why: "Uma guia que já tem pagamento, ou que foi estornada, não muda. Por isso, quando o imposto desta compra aumentou, só a diferença foi para outra guia do mês.",
  waits: (month: string, noteMonth: string, holding: readonly GuideName[]) =>
    `O imposto desta compra continua em ${month}, porque ${GUIDE_LIST.format(holding.map((row) => `a guia ${row.title_number ?? 1} de ${row.tax_name}`))} já ${holding.length > 1 ? "tinham" : "tinha"} pagamento. O imposto muda de mês inteiro, nunca só uma parte. Pela nota, o mês seria ${noteMonth}.`,
};

type GuideAmount = { purchase_id: string; tax_id: string; title_id?: string | null };

export function isOnSeveralGuides(row: GuideAmount, rows: readonly GuideAmount[]): boolean {
  return rows.some(
    (other) =>
      other.purchase_id === row.purchase_id && other.tax_id === row.tax_id && other.title_id !== row.title_id,
  );
}

const LEAD = "Esta é a guia do mês: ela soma o imposto retido nas compras do mês.";
const GROWN_AFTER_PAID = "Se ela já foi paga e cresceu, o que falta é o que ainda se deve.";
const DUE_WHILE_UNPAID = "O vencimento pode ser mudado à mão enquanto nada foi pago.";

type GuideTitle = {
  origin: string;
  status: string;
  guide_reversal_active?: boolean | null;
  second_guide_active?: boolean | null;
};

export function isEmptiedGuide({ origin, status }: Pick<GuideTitle, "origin" | "status">): boolean {
  return origin === WITHHELD_TAX_ORIGIN && status === "reversed";
}

export function guideNotice(title: GuideTitle): { text: string; due: string | null } {
  if (isEmptiedGuide(title)) return { text: GUIDES_TEXTS.emptied, due: null };
  if (!title.guide_reversal_active) {
    return {
      text: `${LEAD} Cresce a cada compra e diminui se uma compra for desfeita antes de o mês ser pago. ${GROWN_AFTER_PAID}`,
      due: "O vencimento pode ser mudado à mão enquanto não houver baixa.",
    };
  }
  if (!title.second_guide_active) {
    return {
      text: `${LEAD} Cresce a cada compra. Se uma compra sai do mês antes de qualquer pagamento, o valor sai por estorno. ${GROWN_AFTER_PAID}`,
      due: DUE_WHILE_UNPAID,
    };
  }
  return {
    text: `${LEAD} Enquanto nada foi pago, cresce a cada compra e, se uma compra sai do mês, o valor sai por estorno. Depois de qualquer pagamento ela não muda mais: uma compra nova do mês abre outra guia.`,
    due: DUE_WHILE_UNPAID,
  };
}

export function guideDifferenceText(amount: number, keepsItsAmount: boolean): string {
  const kept = keepsItsAmount ? "Esta guia já tem pagamento e não muda mais. " : "";
  return `${kept}${formatMoney(amount)} desta guia são de compras desfeitas ou que deixaram de reter o imposto depois do pagamento. O sistema não cria crédito nem desconta de outra guia: confira com o contador.`;
}

export function guidesCountText(count: number, reversed: number): string {
  const guides = count === 1 ? "1 guia" : `${formatCount(count)} guias`;
  if (reversed === 0) return guides;
  return `${guides}, ${formatCount(reversed)} ${reversed === 1 ? "estornada" : "estornadas"}`;
}

export function inForceLabel(from: string, to: string): string {
  return from.slice(0, 7) === to.slice(0, 7) ? "Em vigor no mês" : "Em vigor no período";
}
