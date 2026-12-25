import { formatCalendarDate, formatMoney } from "@/lib/formatters";

export const CARD_BILL_TEXTS = {
  list: "Faturas",
  see: "Ver faturas",
  caption: "Lista de faturas do cartão",
  single: "Fatura",
  due: "Vencimento",
  closing: "Fechamento",
  state: "Situação",
  total: "Total",
  purchases: "Compras e encargos",
  creditIn: "Crédito da fatura anterior",
  paid: "Pago",
  open: "Em aberto",
  about: "A fatura",
  current: "Fatura atual",
  emptyTitle: "Nenhuma fatura ainda",
  emptyDescription: "As faturas aparecem quando uma compra é feita no cartão.",
  listName: "contas a pagar",
  lines: "O que está na fatura",
  linesCaption: "Lançamentos da fatura",
  noLines: "Nada foi lançado nesta fatura.",
  linesHidden: "Os lançamentos desta fatura não podem ser mostrados aqui.",
  date: "Data",
  description: "Descrição",
  amount: "Valor",
  reversedLine: "Estornada",
  reversedNote: "O que foi estornado continua na lista e não entra no total.",
  payments: "Pagamentos",
  paymentsCaption: "Pagamentos da fatura",
  noPayments: "Nenhum pagamento nesta fatura.",
  account: "Conta",
  receipts: "Comprovantes",
  interest: "Juros e multa",
  reversedPayment: "Estornado",
  payrollLine: "Pagamento de pessoal",
  payment: "Pagamento de fatura",
  refund: "Reembolso no cartão",
  changedInBill: "É de uma fatura de cartão. Estorne pela fatura.",
  pay: "Pagar fatura",
  paying: "Pagando…",
  payingAccount: "Pagar com",
  payingAmount: "Valor do pagamento",
  payingDate: "Data do pagamento",
  interestCategory: "Categoria dos juros",
  interestHelp: "Os juros são uma despesa e não mudam o total da fatura.",
  leaves: "Sai de",
  leavesAccount: "Sai da conta",
  paidDone: "Pagamento da fatura registrado.",
  alreadyPaid: "Esta fatura já foi paga.",
  seeBill: "Ver a fatura",
  undo: "Estornar",
  undoing: "Estornando…",
  undone: "Pagamento estornado.",
  undoGone: "Este pagamento já foi estornado.",
} as const;

const STATES: Readonly<Record<string, string>> = {
  open: "Aberta",
  closed: "Fechada",
  paid: "Paga",
  partially_paid: "Parcialmente paga",
  overdue: "Vencida",
};

export function billStateText(state: string): string {
  return STATES[state] ?? state;
}

export function billTitle(card: string, dueOn: string): string {
  return `Fatura ${card}, vence ${formatCalendarDate(dueOn)}`;
}

export function billsTitle(card: string | null): string {
  return card ? `Faturas ${card}` : CARD_BILL_TEXTS.list;
}

export function paidOfText(paid: number, total: number): string {
  return `Pago ${formatMoney(paid)} de ${formatMoney(total)}`;
}

export function installmentText(number: number, total: number): string {
  return `${number} de ${total}`;
}

export function billCountText(total: number): string {
  return total === 1 ? "1 fatura" : `${total} faturas`;
}

export function openOfBillText(open: number): string {
  return `Falta pagar ${formatMoney(open)}.`;
}

export function leftOpenText(left: number): string {
  return `Continua em aberto: ${formatMoney(left)}.`;
}

export function paymentText(payment: { paid_on: string; amount: number; interest: number }): string {
  return `Pagamento de ${formatCalendarDate(payment.paid_on)}, ${formatMoney(payment.amount + payment.interest)}`;
}

export function undoPaymentLabel(paidOn: string): string {
  return `Estornar o pagamento de ${formatCalendarDate(paidOn)}`;
}

export function undoPaymentText(payment: { account_name: string; amount: number; interest: number }): string {
  const back = `${formatMoney(payment.amount + payment.interest)} voltam para ${payment.account_name}`;
  const interest = payment.interest > 0 ? " e a despesa dos juros é desfeita" : "";
  return `${back}${interest}. A fatura volta a dever ${formatMoney(payment.amount)}. O pagamento continua na lista, como estornado.`;
}
