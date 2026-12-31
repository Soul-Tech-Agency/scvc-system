import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";

export const CARD_TEXTS = {
  section: "Cartões",
  caption: "Lista de cartões",
  new: "Novo cartão",
  single: "Cartão",
  debit: "Cartão de débito",
  brand: "Bandeira",
  lastDigits: "4 últimos dígitos",
  debitAccount: "Conta do débito",
  numberHelp: "Nunca digite o número inteiro, o código de segurança nem a validade.",
  accountHelp: "Trocar a conta vale só para os próximos pagamentos.",
  payWith: "Pagar com",
  paidWith: "Pago com",
  received: "Crédito em",
  installments: "Parcelas no cartão",
  purchase: "Compra com",
  overLimit: "Esta compra passa do limite do cartão.",
  purchaseBills: "Faturas da compra",
  purchaseRefused: "Uma fatura desta compra, ou o mês dela, já foi fechado. O dono precisa reabrir o mês antes.",
  chargeRefused: "A fatura deste encargo, ou o mês dele, já foi fechado. O dono precisa reabrir o mês antes.",
  accountsGroup: "Contas",
  chooseAccountOrCard: "Escolha a conta ou o cartão",
  noBankAccount: "Nenhuma conta do tipo Banco encontrada.",
  loadError: "Não foi possível carregar os cartões.",
  seeCards: "Ver os cartões",
  created: "Cartão cadastrado.",
  saved: "Alterações salvas.",
  removed: "Cartão removido.",
  removeAction: "Remover cartão",
  confirmClosedMonths: "Se você é o dono, clique em Remover de novo para confirmar.",
  credit: "Cartão de crédito",
  debitSection: "Cartões de débito",
  creditSection: "Cartões de crédito",
  creditCaption: "Lista de cartões de crédito",
  debitDescription: "O valor sai da conta no dia do pagamento.",
  creditDescription: "As compras entram na fatura, que é paga depois.",
  billAccount: "Conta que paga a fatura",
  closingDay: "Dia de fechamento",
  dueDay: "Dia de vencimento",
  daysHelp: "Os dias novos valem a partir da fatura seguinte à atual.",
  limit: "Limite",
  controlledFrom: "Controlar a partir de",
  controlledFromHelp: "Nenhuma compra entra antes desta data. Depois de salvar, ela não pode ser corrigida.",
  billSection: "A fatura",
  startSection: "O começo do controle",
  opening: "O que já era devido",
  openingHelp: "Se o cartão já devia alguma fatura nesta data, informe cada uma. Não conta como despesa.",
  openingFinal: "Confira antes de salvar: depois, este valor não pode ser corrigido.",
  openingMonth: "Mês em que a fatura fecha",
  openingAmount: "Já devido nesta fatura",
  addOpening: "Adicionar fatura",
  removeOpening: "Remover",
  register: "Cadastrar cartão",
  registering: "Cadastrando…",
  noOpening: "Sem valor já devido.",
  confirmFinal: "Depois de salvar, a data e o valor já devido não podem ser corrigidos.",
  currentBill: "Fatura atual",
  owed: "Total devido",
  available: "Limite disponível",
  creditLeft: "Crédito no cartão",
  removeDescription:
    "Ele sai da lista de cartões. Os pagamentos feitos com ele continuam com o nome dele. Esta ação não pode ser desfeita.",
  conflict: "Este cartão foi alterado por outra pessoa. Atualize e tente de novo.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
} as const;

export function debitedFrom(account: string): string {
  return `Débito em ${account}`;
}

export function withCard(name: string): string {
  return `Com ${name}`;
}

export function withCardInstallments(name: string, installments: number): string {
  return installments > 1 ? `${withCard(name)}, em ${installments} parcelas` : withCard(name);
}

export function paidOnCardText(card: string, settlement: { amount: number; installments: number }, total: number): string {
  const text = withCardInstallments(card, settlement.installments);
  return settlement.amount < total ? `${formatMoney(settlement.amount)} ${text.replace("Com", "com")}` : text;
}

export function owedOnCard(owed: number): string {
  return `Crédito · total devido ${formatMoney(owed)}`;
}

export function entersBillText(dueOn: string): string {
  return `Entra na fatura que vence em ${formatCalendarDate(dueOn)}.`;
}

export function purchaseBillText(installment: number, count: number, dueOn: string, amount: number): string {
  return `${installment} de ${count} · fatura que vence em ${formatCalendarDate(dueOn)} · ${formatMoney(amount)}`;
}

export function reopensBillText(open: number | null): string {
  if (open === null) return "Esta fatura já foi paga, e a compra entra nela.";
  return `Esta fatura já foi paga. A compra vai deixar ${formatMoney(open)} em aberto nela.`;
}

export function chargeReopensBillText(open: number | null): string {
  if (open === null) return "Esta fatura já foi paga, e o encargo entra nela.";
  return `Esta fatura já foi paga. O encargo vai deixar ${formatMoney(open)} em aberto nela.`;
}

export function laterBillReopensText(bill: { due_on: string; open_amount: number }): string {
  return `A fatura que vence em ${formatCalendarDate(bill.due_on)} volta a ter ${formatMoney(bill.open_amount)} em aberto.`;
}

export function reversePurchaseText(name: string, installment: number): string {
  return `A compra sai das faturas de ${name} e continua nelas como estornada, fora do total. A parcela ${installment} volta a ficar em aberto. A baixa continua no registro de alterações.`;
}

export function reverseCreditText(name: string, installment: number): string {
  return `O crédito sai da fatura de ${name} e continua nela como estornado, fora do total. A parcela ${installment} volta a ficar em aberto. A baixa continua no registro de alterações.`;
}

export function receivedOnCardText(name: string): string {
  return `Este valor vira crédito na fatura de ${name} e diminui o que há para pagar nela. Nenhum dinheiro entra em conta bancária.`;
}

export function paidOnCreditText(name: string, amount: number): string {
  return `A conta a pagar nasce já paga com o cartão ${name}: ${formatMoney(amount)} entram na fatura, e nenhuma conta bancária muda agora.`;
}

export function cardNumberText(card: { brand: string; last_digits: string }): string {
  return `${card.brand} · final ${card.last_digits}`;
}

export function removeCardTitle(name: string): string {
  return `Remover ${name}?`;
}

export function registerCardTitle(name: string): string {
  return `Cadastrar ${name}?`;
}

export function controlledFromText(date: string): string {
  return `Controlado a partir de ${formatCalendarDate(date)}.`;
}

export function openingBillText(month: string, amount: number): string {
  return `Fatura que fecha em ${formatYearMonth(month)}: ${formatMoney(amount)}`;
}

export function openingTotalText(total: number): string {
  return `Total já devido: ${formatMoney(total)}`;
}

export function dueOnText(date: string): string {
  return `Vence em ${formatCalendarDate(date)}`;
}
