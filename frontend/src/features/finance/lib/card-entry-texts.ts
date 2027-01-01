import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import { shortText } from "./text-limits";

export const CARD_ENTRY_TEXTS = {
  addCharge: "Adicionar encargo",
  addingCharge: "Adicionando…",
  chargeKind: "O que é",
  chargeOther: "Outro",
  description: "Descrição",
  amount: "Valor",
  chargeDate: "Data do encargo",
  chargeDateHelp: "A data diz em qual fatura ele entra.",
  category: "Categoria da despesa",
  refund: "Lançar reembolso",
  refunding: "Lançando…",
  refundAmount: "Valor do reembolso",
  refundDate: "Data do reembolso",
  refundDateHelp: "A data diz em qual fatura o crédito entra.",
  refundLimit: "Até o valor da compra, menos o que já foi reembolsado.",
  refundEffect: "O valor vira um crédito na fatura e diminui a despesa nesta data. A conta continua paga.",
  refundCategoryEffect: "O valor vira um crédito na fatura e diminui a despesa da categoria nesta data.",
  refundWithoutPurchase:
    "Use quando a compra não está no sistema. Se ela está, abra as ações dela na fatura em que entrou.",
  moveNext: "Mover para a próxima fatura",
  movePrevious: "Mover para a fatura anterior",
  move: "Mover",
  moving: "Movendo…",
  reverse: "Estornar",
  reversing: "Estornando…",
  reversed: "Lançamento estornado.",
  gone: "Este lançamento já foi estornado.",
  carry: "Levar para a próxima fatura",
  carrying: "Levando…",
  carryAction: "Levar",
  parts: "Em quantas partes",
  partsHelp:
    "Se o banco parcelou a fatura, use o mesmo número de parcelas. Os juros entram como encargo em cada fatura.",
  carryEffect: "Não é uma despesa e nenhum dinheiro sai das contas.",
  nothingToCarry: "Esta fatura não tem mais valor em aberto.",
  seeBills: "Ver as faturas",
  seeBill: "Ver a fatura",
} as const;

export const CHARGE_KINDS = ["Juros", "Anuidade", "IOF"] as const;

type Dated = { due_on: string };

export function chargeDoneText(bill: Dated | undefined): string {
  return bill ? `Encargo adicionado na fatura que vence em ${formatCalendarDate(bill.due_on)}.` : "Encargo adicionado.";
}

export function refundDoneText(bill: Dated | undefined): string {
  return bill ? `Reembolso lançado na fatura que vence em ${formatCalendarDate(bill.due_on)}.` : "Reembolso lançado.";
}

export function movedText(bill: Dated | undefined): string {
  return bill ? `Movido para a fatura que vence em ${formatCalendarDate(bill.due_on)}.` : "Lançamento movido.";
}

export function carriedDoneText(amount: number, parts: number): string {
  return parts > 1
    ? `${formatMoney(amount)} levados para as próximas ${parts} faturas.`
    : `${formatMoney(amount)} levados para a próxima fatura.`;
}

export function carriedText(carry: { amount: number; parts: number; first_due_on: string }): string {
  const due = formatCalendarDate(carry.first_due_on);
  return carry.parts > 1
    ? `${formatMoney(carry.amount)} levados em ${carry.parts} partes, a partir da fatura de ${due}`
    : `${formatMoney(carry.amount)} levados para a fatura de ${due}`;
}

export function toCarryText(open: number): string {
  return `Falta pagar ${formatMoney(open)}. Tudo isso vai para a próxima fatura ou, em partes iguais, para as próximas.`;
}

export function shiftText(shift: number): string | null {
  if (shift === 0) return null;
  return shift > 0 ? "Movido uma fatura para a frente" : "Movido uma fatura para trás";
}

export function refundOfText(description: string): string {
  return `Reembolso de ${shortText(description)}`;
}

export function moveTitle(step: number): string {
  return step > 0 ? `${CARD_ENTRY_TEXTS.moveNext}?` : `${CARD_ENTRY_TEXTS.movePrevious}?`;
}

export function moveDescription(line: { description: string; installments: number }, step: number): string {
  const target = step > 0 ? "na seguinte" : "na anterior";
  const parts = line.installments > 1 ? ` As ${line.installments} parcelas mudam juntas, uma fatura cada.` : "";
  return `${shortText(line.description)} sai desta fatura e entra ${target}.${parts} A data, o valor e a despesa não mudam.`;
}

export function reverseTitle(description: string): string {
  return `Estornar ${shortText(description)}?`;
}

const REVERSE_EFFECTS: Readonly<Record<string, string>> = {
  charge: "O valor sai da fatura e a despesa é desfeita.",
  purchase: "A compra sai das faturas, com todas as parcelas, e a despesa é desfeita.",
  credit: "O crédito sai da fatura e a despesa volta ao valor de antes do reembolso.",
  carry: "O valor volta para a fatura de onde saiu, com todas as partes.",
};

export function reverseDescription(kind: string): string {
  return `${REVERSE_EFFECTS[kind] ?? ""} O lançamento continua na lista, como estornado.`.trim();
}

export function lineActionsLabel(description: string): string {
  return `Ações de ${shortText(description)}`;
}
