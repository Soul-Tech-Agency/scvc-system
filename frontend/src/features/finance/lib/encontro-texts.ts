import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { TitleKind } from "./labels";

export const ENCONTRO_LABEL = "Encontro de contas";

export const ENCONTRO_SETTLED: Readonly<Record<TitleKind, string>> = {
  payable: "Pago por encontro de contas",
  receivable: "Recebido por encontro de contas",
};

export const ENCONTRO_PART_LABEL = "Por encontro de contas";

export const byEncontro = (amount: number) => `${formatMoney(amount)} por encontro de contas`;

export const ENCONTRO_DIALOG_TEXTS = {
  title: (partner: string) => `Encontro de contas com ${partner}`,
  thisTitle: (description: string, installment: number, open: number) =>
    `Esta conta: ${description} · parcela ${installment} · em aberto ${formatMoney(open)}`,
  installment: "Parcela desta conta",
  installmentOption: (number: number, dueOn: string, open: number) =>
    `${number} · vence ${formatCalendarDate(dueOn)} · em aberto ${formatMoney(open)}`,
  candidates: {
    payable: "Compensar com qual conta a receber?",
    receivable: "Compensar com qual conta a pagar?",
  } as Readonly<Record<TitleKind, string>>,
  candidate: (installment: number, dueOn: string, open: number) =>
    `Parcela ${installment} · vence ${formatCalendarDate(dueOn)} · em aberto ${formatMoney(open)}`,
  amount: "Valor",
  amountHelper: (max: number) => `Até ${formatMoney(max)}, o menor valor em aberto das duas contas.`,
  date: "Data do acordo",
  dateFloor: (floor: string) => `A data pode ser a partir de ${formatCalendarDate(floor)}.`,
  reason: "Motivo",
  reasonHelper: "Obrigatório. Diga o que foi combinado. Não escreva dados pessoais.",
  check: "Conferir",
  loadMore: "Carregar mais contas",
  loading: "Carregando…",
  reviewTitle: "Confira antes de registrar",
  sideLabel: { payable: "Conta a pagar", receivable: "Conta a receber" } as Readonly<Record<TitleKind, string>>,
  sideLine: (description: string, installment: number) => `${description} · parcela ${installment}`,
  openNow: "Em aberto agora",
  openAfter: "Fica em aberto",
  confirmation: (amount: number) =>
    `As duas contas serão baixadas em ${formatMoney(amount)}, sem movimentar conta bancária ou caixa. Só um dono pode estornar, com um motivo.`,
  back: "Voltar",
  register: "Registrar encontro",
  registering: "Registrando…",
  registered: "Encontro de contas registrado.",
  close: "Fechar",
  refresh: "Atualizar",
  conflict: "Uma das contas mudou desde que você abriu. Atualize e tente de novo.",
  gone: "Uma das contas não existe mais.",
  emptyTitle: "Nenhuma conta para o encontro",
  emptyText: {
    payable: (partner: string) =>
      `${partner} precisa ter uma conta a receber em aberto para um encontro com esta conta a pagar.`,
    receivable: (partner: string) =>
      `${partner} precisa ter uma conta a pagar em aberto para um encontro com esta conta a receber.`,
  } as Readonly<Record<TitleKind, (partner: string) => string>>,
  periodClosedHint: "Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês.",
} as const;

export const ENCONTRO_OWNER_REASONS: Readonly<Record<string, string>> = {
  own: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
  unknown:
    "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da companhia.",
  integration:
    "Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
  paid_by_other:
    "Outra pessoa pagou esta conta e tem o valor a receber da companhia. Este encontro de contas precisa ser feito por um dono da companhia.",
};

export const ENCONTRO_MESSAGES = {
  candidate: "Escolha a conta.",
  amount: "Informe o valor.",
  positive: "Informe um valor maior que zero.",
  exceeds: "O valor passa do que está em aberto em uma das contas.",
  date: "Informe a data do acordo.",
  dateInvalid: "Informe uma data válida.",
  future: "A data do acordo não pode ser depois de hoje.",
  beforeIssue: "A data do acordo não pode ser antes da emissão das contas.",
  reason: "Informe o motivo do encontro de contas.",
  tooLong: "Use no máximo 200 caracteres.",
} as const;

export const ENCONTRO_LIST_TEXTS = {
  heading: "Encontros de contas",
  line: (settledOn: string, amount: number, installment: number) =>
    `${formatCalendarDate(settledOn)} · ${formatMoney(amount)} · parcela ${installment}`,
  counterpart: {
    payable: "Compensado com a conta a pagar",
    receivable: "Compensado com a conta a receber",
  } as Readonly<Record<TitleKind, string>>,
  hiddenTitle: "Compensado com outra conta",
  reason: (reason: string) => `Motivo: ${reason}`,
  reversedBadge: "Estornado",
  reversedLine: (by: string, at: string, reason: string) => `Estornado por ${by} em ${at}: ${reason}`,
  explained: "Encontro de contas não movimenta conta bancária nem caixa.",
  removeHint: "Estorne o encontro de contas antes.",
  removeHintAsk: "Peça a um dono para estornar o encontro de contas antes.",
} as const;

export const ENCONTRO_REVERSE_TEXTS = {
  title: "Estornar o encontro de contas?",
  summary: (settledOn: string, amount: number) => `${formatCalendarDate(settledOn)} · ${formatMoney(amount)}`,
  body: (amount: number) =>
    `As baixas das duas contas serão estornadas. As duas contas voltam a ficar em aberto em ${formatMoney(amount)}. O encontro continua no histórico, com o estorno.`,
  reason: "Motivo do estorno",
  helper: "Obrigatório, pelo menos 10 caracteres.",
  reverse: "Estornar",
  reversing: "Estornando…",
  buttonName: (settledOn: string, amount: number) =>
    `Estornar o encontro de contas de ${formatCalendarDate(settledOn)}, ${formatMoney(amount)}`,
  done: "Encontro de contas estornado. As duas contas voltaram a ficar em aberto.",
  alreadyReversed: "Este encontro de contas já foi estornado.",
  conflict: "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
  network: "Não recebemos a resposta do servidor. Envie de novo: o encontro não é estornado duas vezes.",
  periodClosed: "Um dono precisa reabrir o mês antes de estornar.",
  purged:
    "O parceiro pediu a exclusão dos dados. O motivo que você escrever não será guardado: o estorno fica registrado com “Removido a pedido do titular”.",
} as const;

export const ENCONTRO_PAGE_TEXTS = {
  title: "Encontros de contas",
  description: "Acordos que baixaram uma conta a pagar contra uma conta a receber, sem movimentar conta bancária nem caixa.",
  caption: "Lista de encontros de contas",
  count: (total: number) => (total === 1 ? "1 encontro" : `${total} encontros`),
  partner: "Parceiro",
  allPartners: "Todos os parceiros",
  recorder: "Quem registrou",
  payableCreator: "Quem lançou a conta a pagar",
  authorKind: "Autor da conta a pagar",
  authorKinds: {
    same: "A mesma pessoa que registrou",
    different: "Outra pessoa",
    unknown: "Autor desconhecido",
    system: "Sistema",
    integration: "Integração",
  },
  status: "Situação",
  statuses: { live: "Em vigor", reversed: "Estornados" },
  unknownAuthor: "Autor desconhecido",
  system: "Sistema",
  integration: "Integração",
  hiddenPartner: "Parceiro não exibido",
  account: (kind: TitleKind, description: string, installment: number) =>
    `${kind === "payable" ? "A pagar" : "A receber"}: ${description} · parcela ${installment}`,
  reason: (reason: string) => `Motivo: ${reason}`,
  recordedBy: (name: string) => `Registrado por ${name}`,
  enteredBy: (name: string) => `Conta a pagar lançada por ${name}`,
  reversedBadge: "Estornado",
  reversedLine: (by: string, at: string, reason: string | null) =>
    reason ? `Por ${by} em ${at}: ${reason}` : `Por ${by} em ${at}`,
  csv: "Baixar CSV",
  csvPending: "Baixando…",
  csvError: "Não foi possível baixar o CSV. Tente de novo.",
  csvCut: "O CSV traz só as 10.000 primeiras linhas. Filtre por período para baixar o restante.",
  noneTitle: "Nenhum encontro de contas",
  noneText: "O encontro de contas é registrado na própria conta a pagar ou a receber do parceiro.",
  filteredText: "Nenhum encontro corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
} as const;
