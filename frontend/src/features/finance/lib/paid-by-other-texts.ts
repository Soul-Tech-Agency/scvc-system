import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import { REMOVED_PARTNER_LABEL } from "./labels";

export const PAID_BY_OTHER_TEXTS = {
  action: "Pago por outra pessoa",
  description: "Para uma conta que alguém pagou com o próprio dinheiro ou cartão.",
  installment: "Parcela",
  paidOn: "Data em que a pessoa pagou",
  question: "A companhia vai devolver este dinheiro?",
  no: "Não",
  noEffect: "A conta fica paga e a companhia não deve a ninguém.",
  yes: "Sim, reembolsar",
  yesEffect: "A conta continua em aberto, agora para essa pessoa.",
  yesExcluded: "Folha de pagamento e guia de impostos não podem ser marcadas para reembolso.",
  label: "Cartão de outra pessoa",
  labelHelp: "Só um rótulo, para gastos que a companhia não vai devolver: não gera fatura nem dívida.",
  chooseLabel: "Escolha o cartão",
  noLabels: "Nenhum cartão de outra pessoa cadastrado.",
  newLabel: "Novo cartão de outra pessoa",
  newLabelName: "Nome do novo cartão",
  labelNameHelp: "Use só um apelido, como Cartão do João. Nunca digite o número.",
  chooseSaved: "Escolher um cartão já cadastrado",
  who: "Quem pagou",
  toReimburseLabel: "A reembolsar",
  submit: "Salvar",
  pending: "Salvando…",
  paid: "Conta paga com cartão de outra pessoa.",
  toReimburse: "Conta marcada para reembolso.",
  conflict: "Esta conta foi alterada por outra pessoa. Atualize e tente de novo.",
  nothingOwed: "Esta conta não tem mais parcela em aberto para marcar.",
  seeTitle: "Ver a conta a pagar",
  undoReimbursement: "Desfazer reembolso a pagar",
  undoReimbursementEffect: "A parcela volta a ser devida a quem estava na conta. O valor e o vencimento não mudam.",
  attachProof: "Anexar comprovante (opcional)",
  proofDescription: "Comprovante do pagamento",
  proofHelp: "Mostra que a outra pessoa pagou esta conta.",
  undoPayment: "Desfazer pagamento",
  undoing: "Desfazendo…",
  paymentUndone: "Pagamento desfeito.",
  reimbursementUndone: "Reembolso a pagar desfeito.",
  gone: "Isso já foi desfeito.",
  labelsSection: "Cartões de outras pessoas",
  rename: "Mudar o nome",
  name: "Nome",
  renamed: "Nome alterado.",
  labelConflict: "Este cartão foi alterado por outra pessoa. Atualize e tente de novo.",
  removeEffect: "Ele sai da lista de cartões. O que já foi pago com ele continua com o nome dele.",
  labelRemoved: "Cartão removido.",
} as const;

export function paidWithLabelText(label: string): string {
  return `Pago com cartão de outra pessoa: ${label}`;
}

export function toReimburseText(person: string | null): string {
  return `${PAID_BY_OTHER_TEXTS.toReimburseLabel}: ${person ?? REMOVED_PARTNER_LABEL}`;
}

export function paidToStoreText(store: string | null, paidOn: string): string {
  return `Pago${store ? ` à ${store}` : ""} em ${formatCalendarDate(paidOn)}`;
}

export function undoPaymentTitle(label: string): string {
  return `Desfazer pagamento feito por ${label}?`;
}

export function undoPaymentEffect(amount: number, number: number): string {
  return `${formatMoney(amount)} da parcela ${number} voltam a ficar em aberto. Nenhuma conta muda de saldo.`;
}

export function undoReimbursementName(number: number): string {
  return `${PAID_BY_OTHER_TEXTS.undoReimbursement} da parcela ${number}`;
}

export function attachProofName(number: number): string {
  return `${PAID_BY_OTHER_TEXTS.attachProof} da parcela ${number}`;
}

export function labelActionsName(name: string): string {
  return `Ações de ${name}`;
}

export function removeLabelTitle(name: string): string {
  return `Remover ${name}?`;
}
