import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { TitleKind } from "./labels";

type KindTexts = {
  action: string;
  state: string;
  fillTitle: string;
  amountLabel: string;
  menuName: (description: string) => string;
  registered: string;
  forbidden: string;
};

export const NOT_CHARGED_KIND_TEXTS: Readonly<Record<TitleKind, KindTexts>> = {
  receivable: {
    action: "Não cobrar",
    state: "Não cobrado",
    fillTitle: "Não cobrar esta conta",
    amountLabel: "Valor que não será cobrado",
    menuName: (description) => `Não cobrar a conta ${description}`,
    registered: "Não cobrado registrado.",
    forbidden: "Só o dono da companhia pode Não cobrar.",
  },
  payable: {
    action: "Dívida perdoada pelo credor",
    state: "Perdoado pelo credor",
    fillTitle: "Dívida perdoada pelo credor",
    amountLabel: "Valor perdoado",
    menuName: (description) => `Dívida perdoada pelo credor na conta ${description}`,
    registered: "Dívida perdoada pelo credor registrada.",
    forbidden: "Só o dono da companhia pode registrar dívida perdoada pelo credor.",
  },
};

type ReverseTexts = {
  title: string;
  summary: (description: string, settledOn: string, amount: number) => string;
  effect: (amount: number) => string;
  done: string;
  buttonName: (settledOn: string, amount: number) => string;
  alreadyReversed: string;
  forbidden: string;
};

export const NOT_CHARGED_REVERSE_TEXTS: Readonly<Record<TitleKind, ReverseTexts>> = {
  receivable: {
    title: "Estornar o Não cobrado?",
    summary: (description, settledOn, amount) =>
      `${description} · Não cobrado em ${formatCalendarDate(settledOn)} · ${formatMoney(amount)}`,
    effect: (amount) =>
      `A conta volta a ficar em aberto em ${formatMoney(amount)}. O Não cobrado continua no histórico, com o estorno.`,
    done: "Não cobrado estornado. A conta voltou a ficar em aberto.",
    buttonName: (settledOn, amount) =>
      `Estornar o Não cobrado de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
    alreadyReversed: "Este Não cobrado já foi estornado.",
    forbidden: "Só o dono da companhia pode estornar o Não cobrado.",
  },
  payable: {
    title: "Estornar a dívida perdoada?",
    summary: (description, settledOn, amount) =>
      `${description} · Perdoada em ${formatCalendarDate(settledOn)} · ${formatMoney(amount)}`,
    effect: (amount) =>
      `A conta volta a ficar em aberto em ${formatMoney(amount)}. A dívida perdoada continua no histórico, com o estorno.`,
    done: "Dívida perdoada estornada. A conta voltou a ficar em aberto.",
    buttonName: (settledOn, amount) =>
      `Estornar a dívida perdoada de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
    alreadyReversed: "Esta dívida perdoada já foi estornada.",
    forbidden: "Só o dono da companhia pode estornar a dívida perdoada.",
  },
};

export function reverseKindOf(purpose: string): TitleKind {
  return purpose === "creditor_forgave" ? "payable" : "receivable";
}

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
  resend: "Enviar de novo",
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
  gone: "Esta conta não existe mais.",
  conflict: "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
  stale: "A conta mudou depois da prévia. Confira de novo antes de confirmar.",
  confirmOnScreen: "Para Não cobrar, confirme na tela da conta.",
  intercompany: "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  reverseReason: "Motivo do estorno",
  reverseHelper: "Obrigatório, pelo menos 10 caracteres.",
  reverse: "Estornar",
  reversing: "Estornando…",
  reverseIntercompany: "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias.",
  reversedBadge: "Estornado",
  reversedLine: (by: string | null, at: string, reason: string | null) =>
    reason ? `Estornado por ${memberName(by)} em ${at}: ${reason}` : `Estornado por ${memberName(by)} em ${at}.`,
  intercompanyPrefix: "Não cobrado entre companhias",
  hasNotCharged: "Estorne o Não cobrado antes.",
  cannotNotCharge: "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.",
};

export const NOT_A_MEMBER = "(não é mais membro)";

export function memberName(name: string | null): string {
  return name ?? NOT_A_MEMBER;
}

export function notChargedLineText(
  prefix: string,
  amount: number,
  reason: string | null,
  by: string | null,
  settledOn: string,
): string {
  const parts = [`${prefix}: ${formatMoney(amount)}`, ...(reason ? [reason] : []), `${memberName(by)}, ${formatCalendarDate(settledOn)}`];
  return parts.join(" · ");
}

type ListTexts = {
  filter: string;
  all: string;
  only: string;
  column: string;
  line: (amount: number) => string;
  emptyTitle: string;
  emptyText: string;
};

export const NOT_CHARGED_LIST_TEXTS: Readonly<Record<TitleKind, ListTexts>> = {
  receivable: {
    filter: "Não cobrado",
    all: "Todas",
    only: "Só com Não cobrado",
    column: "Não cobrado",
    line: (amount) => `Não cobrado ${formatMoney(amount)}`,
    emptyTitle: "Nenhuma conta com Não cobrado",
    emptyText: "Quando você deixar de cobrar uma conta, ela aparece aqui, com o valor.",
  },
  payable: {
    filter: "Perdoado pelo credor",
    all: "Todas",
    only: "Só com Perdoado pelo credor",
    column: "Perdoado",
    line: (amount) => `Perdoado ${formatMoney(amount)}`,
    emptyTitle: "Nenhuma conta com Perdoado pelo credor",
    emptyText: "Quando o credor perdoar uma conta, ela aparece aqui, com o valor.",
  },
};

export const INSTALLMENTS_NOT_CHARGED_TEXTS = {
  money: "Recebido/Pago",
  column: { receivable: "Não cobrado", payable: "Perdoado" } as Readonly<Record<TitleKind, string>>,
  footnote: "Recebido/Pago é só dinheiro. Não cobrado e Perdoado pelo credor não são pagamento.",
};

export function notChargedSeal(kind: TitleKind, amount: number): string {
  return `${NOT_CHARGED_KIND_TEXTS[kind].state}: ${formatMoney(amount)}`;
}
