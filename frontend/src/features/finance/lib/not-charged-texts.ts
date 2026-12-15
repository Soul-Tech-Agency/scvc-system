import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { TitleKind } from "./labels";

export const NOT_CHARGED_KIND_TEXTS: Readonly<
  Record<TitleKind, { action: string; state: string; fillTitle: string; amountLabel: string }>
> = {
  receivable: {
    action: "Não cobrar",
    state: "Não cobrado",
    fillTitle: "Não cobrar esta conta",
    amountLabel: "Valor que não será cobrado",
  },
  payable: {
    action: "Dívida perdoada pelo credor",
    state: "Perdoado pelo credor",
    fillTitle: "Dívida perdoada pelo credor",
    amountLabel: "Valor perdoado",
  },
};

export const NOT_CHARGED_TEXTS = {
  section: "Não cobrado",
  reviewTitle: "Confira antes de confirmar",
  stepTwo: "Passo 2 de 2",
  openHelper: (open: number) => `Em aberto: ${formatMoney(open)}.`,
  all: "Tudo",
  date: "Data",
  today: "Hoje",
  reason: "Motivo",
  reasonHelper: "Obrigatório. Escreva com as suas palavras, pelo menos 10 caracteres. Fica registrado com o seu nome.",
  payableNotice:
    "A conta fica fechada neste valor, sem pagamento. A despesa, a categoria e o custo do plantio não mudam.",
  check: "Conferir",
  checking: "Conferindo…",
  back: "Voltar",
  confirm: "Confirmar",
  confirming: "Confirmando…",
  close: "Fechar",
  refresh: "Atualizar",
  recheck: "Conferir de novo",
  rowTitle: "Conta",
  rowTitleAmount: "Valor da conta",
  rowOpenNow: "Em aberto agora",
  rowOpenAfter: "Fica em aberto",
  rowInstallments: "Parcelas que fecham",
  rowDate: "Data",
  rowReason: "Motivo",
  closedAfter: (value: string) => `${value} (a conta fica fechada)`,
  installmentLine: (number: number, dueOn: string, closes: number) =>
    `Parcela ${number} · vence ${formatCalendarDate(dueOn)} · fecha ${formatMoney(closes)}`,
  noBank: "Nenhuma conta do banco é mexida. Só um dono pode estornar, com um motivo.",
  registered: "Não cobrado registrado.",
  gone: "Esta conta não existe mais.",
  conflict: "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
  stale: "A conta mudou depois da prévia. Confira de novo antes de confirmar.",
  forbidden: "Só o dono da companhia pode Não cobrar.",
  intercompany: "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  reverseTitle: "Estornar o Não cobrado?",
  reverseSummary: (description: string, settledOn: string, amount: number) =>
    `${description} · Não cobrado em ${formatCalendarDate(settledOn)} · ${formatMoney(amount)}`,
  reverseEffect: (amount: number) =>
    `A conta volta a ficar em aberto em ${formatMoney(amount)}. O Não cobrado continua no histórico, com o estorno.`,
  reverseReason: "Motivo do estorno",
  reverseHelper: "Obrigatório, pelo menos 10 caracteres.",
  reverse: "Estornar",
  reversing: "Estornando…",
  reversed: "Não cobrado estornado. A conta voltou a ficar em aberto.",
  alreadyReversed: "Este Não cobrado já foi estornado.",
  reverseForbidden: "Só o dono da companhia pode estornar o Não cobrado.",
  reverseIntercompany: "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias.",
  reverseName: (settledOn: string, amount: number) =>
    `Estornar o Não cobrado de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
  reversedBadge: "Estornado",
  reversedLine: (by: string, at: string, reason: string) => `Estornado por ${by} em ${at}: ${reason}`,
  intercompanyPrefix: "Não cobrado entre companhias",
  hasNotCharged: "Estorne o Não cobrado antes.",
  menuName: (description: string) => `Não cobrar a conta ${description}`,
};

export function notChargedLineText(
  prefix: string,
  amount: number,
  reason: string,
  by: string,
  settledOn: string,
): string {
  return `${prefix}: ${formatMoney(amount)} · ${reason} · ${by}, ${formatCalendarDate(settledOn)}`;
}

export function notChargedSeal(kind: TitleKind, amount: number): string {
  return `${NOT_CHARGED_KIND_TEXTS[kind].state}: ${formatMoney(amount)}`;
}
