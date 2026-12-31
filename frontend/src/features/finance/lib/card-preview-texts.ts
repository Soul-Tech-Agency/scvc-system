import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";

export const CARD_PREVIEW_TEXTS = {
  title: "Conferir cartões",
  crumb: "Contas e caixa",
  entryNotice: "Você tem contas de cartão no formato antigo. Veja como ficariam com faturas.",
  onlyReads: "Isto é só uma simulação. Nada é convertido nem salvo.",
  lostOnLeave: "Se você sair desta tela, o que digitou se perde.",
  sameCard: "Duas contas do mesmo cartão físico viram dois cartões, cada um com as suas faturas.",
  slow: "Ainda lendo. Cartões com muitos anos demoram um pouco.",
  loadError: "Não foi possível carregar os cartões.",
  forbidden: "Só o dono da companhia pode ver esta tela.",
  emptyTitle: "Nenhum cartão para conferir",
  emptyDescription: "Não há contas de cartão no formato antigo.",
  emptyAction: "Voltar para Contas e caixa",
  balanceToday: "Saldo hoje",
  lastClosed: "Último mês fechado",
  neverClosed: "Nenhum",
  startsOn: "As faturas começariam em",
  closeFirst: "Fechar meses antigos antes leva essa data para a frente.",
  periodClose: "Fechamento",
  undecided: "Movimentos a decidir",
  seeUndecided: "Ver movimentos a decidir",
  seeStatement: "Ver no extrato",
  notGuessed: "O sistema não adivinha o que são. Enquanto houver um deles, este cartão não pode ser convertido.",
  question: "O que é esta conta?",
  credit: "Cartão de crédito da companhia",
  otherPerson: "Cartão de outra pessoa",
  keep: "Deixar como está",
  keepResult: "Nada muda nesta conta.",
  otherPersonResult: "Nada é convertido para este cartão. O que fazer com ele ainda vai ser decidido.",
  closingDay: "Dia do fechamento",
  dueDay: "Dia do vencimento",
  openingMonth: "Fatura que fecha em",
  openingAmount: "Valor",
  allInformed: "Tudo informado.",
  calculate: "Calcular",
  calculating: "Calculando…",
  stale: "Os dados mudaram. Calcule de novo.",
  calculateError: "Não foi possível calcular. Nada foi mudado.",
  accountGone: "Esta conta mudou ou foi removida. Atualize a lista.",
  refresh: "Atualizar",
  cardNumberInName: "O nome desta conta parece ter o número do cartão. Mude o nome antes.",
  editAccount: "Editar conta",
  convertible: "Este cartão pode ser convertido. Nada foi mudado.",
  blocked: "Este cartão ainda não pode ser convertido. Nada foi mudado.",
  compareCaption: "Hoje e com faturas",
  figure: "Valor",
  today: "Hoje",
  withBills: "Com faturas",
  accountsBalance: "Saldo das contas",
  openPayables: "A pagar em aberto",
  compareNote:
    "O cartão deixa de diminuir o saldo das contas e passa a aparecer em A pagar, nas faturas. Esta conta mostra só o efeito deste cartão.",
  incomplete: "Prévia incompleta",
  bills: "Faturas que seriam criadas",
  closes: "Fecha em",
  due: "Vence em",
  total: "Total",
  paid: "Pago",
  open: "Em aberto",
  oneInstallment: "Compras entram em 1 parcela, porque o sistema nunca registrou parcelas.",
  payments: "Pagamentos",
  date: "Data",
  amount: "Valor",
  bill: "Fatura",
  description: "Descrição",
  reason: "Motivo",
  moneyIn: "Entrada",
  moneyOut: "Saída",
  seeMovements: "Ver movimentos",
  startingCredit: "A conta começou com dinheiro a favor.",
  check: "Conferir",
  unknownBlocker: "Há um impedimento que esta tela não reconhece. Fale com o suporte.",
} as const;

const REASONS: Partial<Record<string, string>> = {
  income: "Receita lançada à mão",
  receipt: "Recebimento de uma conta",
  transfer_out: "Transferência saindo do cartão",
  transfer_from_card: "Transferência vinda de outro cartão",
};

function counted(count: number, one: string, many: string): string {
  return `${formatCount(count)} ${count === 1 ? one : many}`;
}

export function undecidedReasonText(reason: string): string {
  return REASONS[reason] ?? "Outro movimento";
}

export function cardBalanceText(balance: number): string {
  if (balance === 0) return formatMoney(0);
  return balance < 0 ? `Deve ${formatMoney(-balance)}` : `Tem ${formatMoney(balance)}`;
}

export function todayText(accountsBalance: number, openPayables: number): string {
  return `Hoje: ${CARD_PREVIEW_TEXTS.accountsBalance} ${formatMoney(accountsBalance)} · ${CARD_PREVIEW_TEXTS.openPayables} ${formatMoney(openPayables)}`;
}

export function purchasesText({ count, amount }: { count: number; amount: number }): string {
  return `${counted(count, "compra", "compras")} · ${formatMoney(amount)}`;
}

export function paymentsText({ count, amount }: { count: number; amount: number }): string {
  return `${counted(count, "pagamento de fatura", "pagamentos de fatura")} · ${formatMoney(amount)}`;
}

function undecidedCount(count: number): string {
  return counted(count, "movimento a decidir", "movimentos a decidir");
}

export function undecidedText({ count, amount }: { count: number; amount: number }): string {
  return `${undecidedCount(count)} · ${formatMoney(amount)} (entradas menos saídas)`;
}

export function undecidedBlockerText(count: number): string {
  return `Há ${undecidedCount(count)}.`;
}

export function dashboardCardsText(count: number): string {
  return count === 1
    ? "1 cartão de painel usa o saldo deste cartão e vai pedir ajuste."
    : `${formatCount(count)} cartões de painel usam o saldo deste cartão e vão pedir ajuste.`;
}

export function entriesText(count: number, startsOn: string): string {
  return `${counted(count, "lançamento", "lançamentos")} desde ${formatCalendarDate(startsOn)}`;
}

export function firstMovementsText(shown: number, count: number): string {
  return `Mostrando os ${formatCount(shown)} primeiros de ${formatCount(count)}.`;
}

export function startingDebtText(startsOn: string, debt: number): string {
  return `O que já era devido antes de ${formatCalendarDate(startsOn)}: ${formatMoney(debt)}`;
}

export function startingCreditText(credit: number): string {
  return `Esta conta começou com ${formatMoney(credit)} a favor.`;
}

export function informedText(debt: number, informed: number): string {
  if (informed === debt) return CARD_PREVIEW_TEXTS.allInformed;
  return informed < debt ? `Falta informar ${formatMoney(debt - informed)}` : `Passou ${formatMoney(informed - debt)}`;
}

export function billsCountText(bills: number, entries: number): string {
  return `${counted(bills, "fatura", "faturas")} · ${counted(entries, "lançamento", "lançamentos")}`;
}

export function creditReceivedText(amount: number): string {
  return `Crédito recebido ${formatMoney(amount)}`;
}

export function creditForNextText(amount: number): string {
  return `Sobra para a próxima ${formatMoney(amount)}`;
}

export function paysBillText(month: string): string {
  return `Pagaria a fatura de ${formatYearMonth(month)}`;
}

export function creditLeftText(amount: number): string {
  return `Este cartão está com crédito de ${formatMoney(amount)}. Ele pode ser convertido depois que o crédito for usado.`;
}

export function differenceText(amount: number, hasStartingDebt: boolean): string {
  const text = `As faturas não fecham com o saldo: diferença de ${formatMoney(amount)}.`;
  return hasStartingDebt ? `${text} Confira o que já era devido.` : text;
}
