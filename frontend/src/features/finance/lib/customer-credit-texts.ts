import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";

import type { CustomerCredit, CustomerCreditMove } from "../api/customer-credits";
import { EXPLAINED_REVERSAL_REASON } from "./reversal-reason";

export const CREDIT_USE = "credit_use";
export const ADVANCE_USE = "contract_advance";

export const isBalanceUse = (purpose: string | null) => purpose === CREDIT_USE || purpose === ADVANCE_USE;
export const CREDIT_RETURN = "credit_return";

export const CUSTOMER_CREDIT_TEXTS = {
  settledBy: "Crédito do cliente",
  returned: "Devolução a cliente",
  changedInCredit: "É a devolução do crédito de um cliente. Desfaça a devolução na conta a receber.",
  changedInCreditAsk:
    "É a devolução do crédito de um cliente. Peça a quem pode desfazer a devolução na conta a receber.",
  nothingLeft: "O crédito deste cliente já foi todo usado ou devolvido.",
  use: "Usar nesta conta",
  useTitle: "Usar o crédito do cliente nesta conta",
  useSubmit: "Usar crédito",
  using: "Usando…",
  used: "Crédito usado. Nenhum dinheiro mudou de conta.",
  amount: "Valor",
  giveBack: "Devolver",
  returnTitle: "Devolver o crédito ao cliente",
  returnSubmit: "Devolver dinheiro",
  returning: "Devolvendo…",
  returnedDone: "Devolução registrada. O valor saiu da conta.",
  account: "Conta de onde o dinheiro saiu",
  date: "Data da devolução",
  proofs: "Comprovante da devolução",
  otherProof: "Anexar outro arquivo",
  undoneProof: "Já usado em uma devolução desfeita.",
  notReturned: "A devolução não foi registrada.",
  duplicate:
    "Este arquivo já está anexado em outro lugar. Se é mesmo o comprovante da devolução, confirme de novo.",
  undoReason: { ...EXPLAINED_REVERSAL_REASON, label: "Motivo" },
} as const;

const REVERSE_USE_TEXTS = {
  title: "Estornar o uso do crédito?",
  submit: "Estornar",
  pending: "Estornando…",
  done: "Uso estornado. O valor voltou para o crédito do cliente.",
  mark: "Estornado",
};

const UNDO_RETURN_TEXTS = {
  title: "Desfazer a devolução do crédito?",
  submit: "Desfazer",
  pending: "Desfazendo…",
  done: "Desfeito. O valor voltou para o crédito do cliente.",
  mark: "Desfeito",
};

export function creditTotalText(total: number): string {
  return `Este cliente tem crédito de ${formatMoney(total)}. O valor não é descontado sozinho de nenhuma conta.`;
}

export function creditName(credit: Pick<CustomerCredit, "balance" | "settled_on">): string {
  return `crédito de ${formatMoney(credit.balance)} recebido em ${formatCalendarDate(credit.settled_on)}`;
}

export function spendDescription(balance: number, open: number): string {
  return `O crédito tem ${formatMoney(balance)} e esta conta tem ${formatMoney(open)} em aberto. A baixa é feita com a data de hoje, e nenhum dinheiro entra na conta.`;
}

export function returnDescription(balance: number): string {
  return `O crédito tem ${formatMoney(balance)}. O valor devolvido sai da conta escolhida, e o comprovante é obrigatório.`;
}

export function proofSentText(uploadedAt: string): string {
  return `Anexado em ${formatCalendarDate(todayInBrasilia(new Date(uploadedAt)))}.`;
}

export function moveText(move: CustomerCreditMove): string {
  return `${formatMoney(move.amount)} ${move.kind === "use" ? "usado" : "devolvido"} em ${formatCalendarDate(move.moved_on)}`;
}

export function undoMoveTexts(move: CustomerCreditMove | undefined) {
  return move?.kind === "use" ? REVERSE_USE_TEXTS : UNDO_RETURN_TEXTS;
}

export function undoMoveDescription(move: CustomerCreditMove): string {
  const amount = formatMoney(move.amount);
  return move.kind === "use"
    ? `A conta volta a ter ${amount} em aberto, e o valor volta para o crédito do cliente.`
    : `O lançamento de ${amount} é removido, o dinheiro volta ao saldo da conta e o valor volta para o crédito do cliente.`;
}
