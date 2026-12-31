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

export const INTERCOMPANY_NOT_CHARGED = "intercompany_not_charged";

const PAIR_ORIGINS = ["intercompany_receivable", "intercompany_payable"];

export function isPairOrigin(origin: string): boolean {
  return PAIR_ORIGINS.includes(origin);
}

export function notChargedWordsOf(kind: TitleKind, origin?: string): TitleKind {
  return origin !== undefined && isPairOrigin(origin) ? "receivable" : kind;
}

export const NOT_CHARGED_PAIR_TEXTS: KindTexts = {
  ...NOT_CHARGED_KIND_TEXTS.receivable,
  fillTitle: "Não cobrar entre companhias",
  registered: "Não cobrado registrado nas duas companhias.",
  forbidden: "Só quem é dono das duas companhias pode não cobrar este valor.",
};

export const OTHER_COMPANY = "outra companhia";

export const PAIR_TEXTS = {
  notice:
    "Vale para as duas companhias ao mesmo tempo. O valor deixa de ser cobrado nas duas contas. Nenhuma conta do banco é mexida.",
  openHelper: (open: number) => `Em aberto nesta companhia: ${formatMoney(open)}.`,
  both: "Vale para as duas companhias ao mesmo tempo.",
  here: "Nesta companhia",
  there: "Na outra companhia",
  thereEffect: (amount: number) =>
    `Deixam de ser cobrados ${formatMoney(amount)}. O valor cabe no que está em aberto na outra companhia.`,
  thereExceeds: "O valor passa do que está em aberto na outra companhia.",
  consequence:
    "A despesa continua na companhia que a usou: os relatórios dela e o custo do plantio não mudam. Para estornar depois, é preciso ser dono das duas companhias.",
  together: (company: string) => `Feito junto com a ${company}.`,
};

type ReverseKind = TitleKind | "pair";

type ReverseTexts = {
  title: string;
  summary: (description: string, settledOn: string, amount: number) => string;
  effect: (amount: number, company: string) => string;
  confirm: string;
  done: string;
  buttonName: (settledOn: string, amount: number) => string;
  alreadyReversed: string;
  forbidden: string;
};

export const NOT_CHARGED_REVERSE_TEXTS: Readonly<Record<ReverseKind, ReverseTexts>> = {
  receivable: {
    title: "Estornar o Não cobrado?",
    summary: (description, settledOn, amount) =>
      `${description} · Não cobrado em ${formatCalendarDate(settledOn)} · ${formatMoney(amount)}`,
    effect: (amount) =>
      `A conta volta a ficar em aberto em ${formatMoney(amount)}. O Não cobrado continua no histórico, com o estorno.`,
    confirm: "Estornar",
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
    confirm: "Estornar",
    done: "Dívida perdoada estornada. A conta voltou a ficar em aberto.",
    buttonName: (settledOn, amount) =>
      `Estornar a dívida perdoada de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
    alreadyReversed: "Esta dívida perdoada já foi estornada.",
    forbidden: "Só o dono da companhia pode estornar a dívida perdoada.",
  },
  pair: {
    title: "Estornar o Não cobrado nas duas companhias?",
    summary: (description, settledOn, amount) =>
      `${description} · ${formatMoney(amount)} · ${formatCalendarDate(settledOn)}`,
    effect: (amount, company) =>
      `As duas contas voltam a ficar em aberto em ${formatMoney(amount)}: a daqui e a da ${company}. O Não cobrado continua no histórico das duas, com o estorno.`,
    confirm: "Estornar nas duas",
    done: "Não cobrado estornado nas duas companhias.",
    buttonName: (settledOn, amount) =>
      `Estornar o Não cobrado entre companhias de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
    alreadyReversed: "Este Não cobrado já foi estornado.",
    forbidden: "Só quem é dono das duas companhias pode estornar.",
  },
};

export function reverseKindOf(purpose: string): ReverseKind {
  if (purpose === INTERCOMPANY_NOT_CHARGED) return "pair";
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
  rowCommission: "Comissão do corretor",
  commissionQuestion: "Estornar a comissão também?",
  commissionNo: "Não",
  commissionYes: "Sim",
  commissionHelper:
    "Com Não, o corretor recebe a comissão normalmente. Com Sim, a comissão inteira desta venda é estornada, mesmo que só parte da conta deixe de ser cobrada.",
  commissionReversed: (value: number | null, broker: string | null) =>
    [value === null ? "Comissão estornada" : `Comissão estornada: ${formatMoney(value)}`, broker]
      .filter((part): part is string => Boolean(part))
      .join(" · "),
  brokerBill: (before: number, after: number) =>
    `A conta a pagar do corretor passa de ${formatMoney(before)} para ${formatMoney(after)}.`,
  brokerDebit: (amount: number, confirms: boolean) =>
    `O corretor já recebeu ${formatMoney(amount)} desta comissão. ${
      confirms
        ? "Ao confirmar, ele passa a dever esse valor: sai uma conta a receber que vence hoje."
        : "O sistema só registra a proposta de débito: nada é cobrado dele sozinho."
    }`,
  commissionStays: "A comissão estornada junto com o Não cobrado continua estornada.",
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
  hasNotChargedAsk: "Peça a um dono para estornar o Não cobrado antes.",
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
