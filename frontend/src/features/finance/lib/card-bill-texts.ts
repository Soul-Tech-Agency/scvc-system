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
  interest: "Juros e multa",
  reversedPayment: "Estornado",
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
