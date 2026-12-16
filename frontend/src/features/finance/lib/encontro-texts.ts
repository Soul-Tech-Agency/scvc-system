import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { EncontroSideKind, OwnerReason, PayableAuthorKind, ReviewOperationKind } from "../api/encontro-paths";

export const ENCONTRO_LABEL = "Encontro de contas";

export const ENCONTRO_DIALOG_TEXTS = {
  action: ENCONTRO_LABEL,
  menuName: (description: string) => `Encontro de contas da conta ${description}`,
  title: (partner: string) => `Encontro de contas com ${partner}`,
  thisTitle: (description: string, installment: number, open: number) =>
    `Esta conta: ${description} · parcela ${installment} · em aberto ${formatMoney(open)}`,
  installment: "Parcela desta conta",
  installmentOption: (number: number, dueOn: string, open: number) =>
    `${number} · vence ${formatCalendarDate(dueOn)} · em aberto ${formatMoney(open)}`,
  candidates: {
    payable: "Compensar com qual conta a pagar?",
    receivable: "Compensar com qual conta a receber?",
  } as Readonly<Record<EncontroSideKind, string>>,
  candidatesArea: "Contas do parceiro",
  candidateDates: (installment: number, issuedOn: string, dueOn: string) =>
    `Parcela ${installment} · emitida em ${formatCalendarDate(issuedOn)} · vence ${formatCalendarDate(dueOn)}`,
  openAmount: "Em aberto",
  amount: "Valor",
  all: "Tudo",
  amountHelper: (max: number) => `Até ${formatMoney(max)}, o menor valor em aberto das duas contas.`,
  date: "Data do acordo",
  today: "Hoje",
  dateFloor: (floor: string) => `A data pode ser a partir de ${formatCalendarDate(floor)}, a emissão da conta mais nova.`,
  reason: "Motivo",
  reasonHelper:
    "Obrigatório. Diga o que foi combinado. Se o acordo foi antes da data acima, escreva aqui quando foi. Não escreva dados pessoais.",
  agreement: "Acordo (opcional)",
  agreementHelper: "PDF ou foto do acordo, até 20 MB (foto: 10 MB)",
  photoTooLarge: "A foto passa de 10 MB. Escolha uma menor.",
  check: "Conferir",
  loading: "Carregando…",
  reviewTitle: "Confira antes de registrar",
  stepTwo: "Passo 2 de 2",
  sideLabel: { payable: "Conta a pagar", receivable: "Conta a receber" } as Readonly<Record<EncontroSideKind, string>>,
  sideLine: (description: string, installment: number) => `${description} · parcela ${installment}`,
  openNow: "Em aberto agora",
  openAfter: "Fica em aberto",
  closedAfter: {
    payable: (value: string) => `${value} (a conta fica paga)`,
    receivable: (value: string) => `${value} (a conta fica recebida)`,
  } as Readonly<Record<EncontroSideKind, (value: string) => string>>,
  rowDate: "Data do acordo",
  rowReason: "Motivo",
  rowAgreement: "Acordo",
  noFile: "Sem arquivo",
  confirmation: (amount: number) =>
    `As duas contas serão baixadas em ${formatMoney(amount)}, sem movimentar conta bancária ou caixa. Só um dono pode estornar, com um motivo.`,
  back: "Voltar",
  register: "Registrar encontro",
  registering: "Registrando…",
  sending: "Enviando o acordo…",
  registered: "Encontro de contas registrado.",
  registeredWithFile: "Encontro de contas registrado e acordo anexado.",
  uploadFailedTitle: "Encontro de contas registrado",
  uploadFailed: "O encontro de contas foi registrado, mas o acordo não foi enviado. Tente de novo ou conclua.",
  finish: "Concluir",
  retry: "Tentar de novo",
  close: "Fechar",
  emptyTitle: "Nenhuma conta para o encontro",
  emptyText: {
    payable: (partner: string) =>
      `${partner} precisa ter uma conta a receber em aberto para um encontro com esta conta a pagar.`,
    receivable: (partner: string) =>
      `${partner} precisa ter uma conta a pagar em aberto para um encontro com esta conta a receber.`,
  } as Readonly<Record<EncontroSideKind, (partner: string) => string>>,
  periodClosedHint: "Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês.",
  forbidden: "Você não tem permissão para fazer um encontro de contas.",
  conflict: "Uma das contas mudou desde que você abriu. Atualize e tente de novo.",
  refresh: "Atualizar",
  gone: "Uma das contas não existe mais.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  partnerPurged:
    "Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele.",
  seeShareholder: "Ver a posição do sócio",
  exceedsSide: {
    payable: "da conta a pagar",
    receivable: "da conta a receber",
  } as Readonly<Record<EncontroSideKind, string>>,
  cannotEncontro: "Esta conta não pode entrar em um encontro de contas.",
} as const;

export const OWNER_REASON_TEXTS: Readonly<Record<OwnerReason, string>> = {
  own: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
  unknown:
    "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da companhia.",
  integration:
    "Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
};

export const OWNER_REASON_GENERIC = "Só um dono da companhia pode fazer este encontro de contas.";

export const ENCONTRO_MESSAGES = {
  installment: "Escolha a parcela.",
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

export const ENCONTRO_REVERSE_TEXTS = {
  title: "Estornar o encontro de contas?",
  pair: (payable: string, receivable: string) => `${payable} × ${receivable}`,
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
  forbidden: "Só o dono da companhia pode estornar o encontro de contas.",
  conflict: "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
  periodClosed: (month: string) => `O encontro é de ${month}. Um dono precisa reabrir o mês antes de estornar.`,
  purged:
    "O parceiro pediu a exclusão dos dados. O motivo que você escrever não será guardado: o estorno fica registrado com “Removido a pedido do titular”.",
} as const;

export const ENCONTRO_MARK_TEXTS = {
  seal: (amount: number) => `Encontro de contas: ${formatMoney(amount)}`,
  ofWhich: "dos quais por encontro de contas",
  includes: (amount: number) => `inclui ${formatMoney(amount)} por encontro`,
  phoneLine: "Pago por encontro de contas",
  line: {
    payable: (description: string, installment: number) =>
      `Compensado com a conta a pagar “${description}”, parcela ${installment}`,
    receivable: (description: string, installment: number) =>
      `Compensado com a conta a receber “${description}”, parcela ${installment}`,
  } as Readonly<Record<EncontroSideKind, (description: string, installment: number) => string>>,
  linePrefix: {
    payable: "Compensado com a conta a pagar",
    receivable: "Compensado com a conta a receber",
  } as Readonly<Record<EncontroSideKind, string>>,
  otherTitle: "Compensado com outra conta",
  reason: (reason: string) => `Motivo: ${reason}`,
  reversedBadge: "Estornado",
  reversedLine: (by: string, at: string, reason: string) => `Estornado por ${by} em ${at}: ${reason}`,
  noMove: "não movimentou conta",
  none: "não tem",
  explained: "Encontro de contas não movimenta conta bancária nem caixa.",
  removeHint: "Estorne o encontro de contas antes.",
  notice: "Operação desfeita no estoque com encontro de contas ativo: confira o encontro.",
  seeEncontro: "Ver o encontro",
  compensation: "Compensação",
} as const;

export const ENCONTROS_TEXTS = {
  title: "Encontros de contas",
  nav: "Encontros de contas",
  tabEncontros: "Encontros",
  tabReviews: "Para conferir",
  tabReviewsCount: (count: number) => `Para conferir (${count})`,
  caption: "Encontros de contas",
  exportCsv: "Exportar CSV",
  exportName: "Exportar os encontros de contas em CSV",
  exporting: "Exportando…",
  exported: "Arquivo exportado.",
  exportFailed: "Não foi possível exportar. Tente de novo.",
  fileName: (today: string) => `encontros-de-contas-${today}.csv`,
  dateFilter: "Data do acordo",
  from: "de",
  to: "até",
  partner: "Parceiro",
  author: "Encontros por autor",
  authorHelper:
    "Mesma pessoa: só um dono pode fazer este encontro. Autor desconhecido: a conta é anterior ao registro de quem a lançou.",
  createdBy: "Quem fez o encontro",
  payableCreatedBy: "Quem lançou a conta a pagar",
  status: "Situação",
  all: "Todos",
  columns: {
    date: "Data do acordo",
    partner: "Parceiro",
    payable: "Conta a pagar",
    receivable: "Conta a receber",
    amount: "Valor",
    status: "Situação",
  },
  installment: (description: string, installment: number) => `${description} · parcela ${installment}`,
  madeBy: (name: string, at: string) => `Feito por ${name} em ${at}`,
  payableBy: (name: string, at: string) => `Conta a pagar lançada por ${name} em ${at}`,
  unknownAuthor: "Autor desconhecido",
  system: "Sistema",
  integration: "Integração",
  samePerson: "Mesma pessoa",
  samePersonName: "A mesma pessoa lançou a conta a pagar e fez o encontro",
  live: "Em vigor",
  reversed: "Estornado",
  seeAll: "Ver tudo",
  emptyTitle: "Nenhum encontro de contas ainda",
  emptyText:
    "Quando um parceiro deve e tem a receber da companhia, você pode acertar uma conta contra a outra, sem mexer em conta bancária. Abra a conta do parceiro e escolha Mais ações, Encontro de contas.",
  emptyAction: "Ir para contas a pagar",
  filteredTitle: "Nenhum encontro de contas com estes filtros",
  forbidden: "Você não tem permissão para ver os encontros de contas.",
  count: (total: number) => (total === 1 ? "1 encontro" : `${total} encontros`),
  loadingCount: "Carregando…",
  reviewsAlert: (count: number) =>
    count === 1
      ? "1 operação desfeita no estoque tem encontro de contas ativo. Veja em Para conferir."
      : `${count} operações desfeitas no estoque têm encontro de contas ativo. Veja em Para conferir.`,
} as const;

export const PAYABLE_AUTHOR_OPTIONS = [
  { value: "different", label: "Conta a pagar lançada por outra pessoa" },
  { value: "same", label: "Conta a pagar lançada pela mesma pessoa que fez o encontro" },
  { value: "unknown", label: "Autor desconhecido" },
  { value: "system", label: "Sistema" },
  { value: "integration", label: "Integração" },
] as const;

export const ENCONTRO_STATUS_OPTIONS = [
  { value: "live", label: "Em vigor" },
  { value: "reversed", label: "Estornados" },
] as const;

export function payableAuthorName(kind: PayableAuthorKind | null, name: string | null): string {
  if (kind === "system") return ENCONTROS_TEXTS.system;
  if (kind === "integration") return ENCONTROS_TEXTS.integration;
  if (kind === "user" && name) return name;
  return ENCONTROS_TEXTS.unknownAuthor;
}

export const REVIEW_TEXTS = {
  description:
    "Operações desfeitas no estoque cuja conta tem encontro de contas ativo. Nada foi estornado sozinho: confira o encontro e, se for o caso, peça a um dono para estornar.",
  caption: "Operações desfeitas no estoque para conferir",
  status: "Situação",
  statusOptions: [
    { value: "pending", label: "Para conferir" },
    { value: "checked", label: "Conferidos" },
    { value: "all", label: "Todos" },
  ] as const,
  columns: { operation: "Operação", title: "Conta", encontro: "Encontro" },
  undone: "Desfeita",
  sentence: "Operação desfeita no estoque com encontro de contas ativo: confira o encontro.",
  see: "Ver o encontro",
  seeName: (settledOn: string, description: string) =>
    `Ver o encontro de ${formatCalendarDate(settledOn)} na conta ${description}`,
  check: "Conferido",
  checkName: (operation: string) => `Marcar como conferido: ${operation}`,
  confirmTitle: "Marcar como conferido?",
  confirmBody: "Fica registrado com o seu nome e a data. A operação sai desta lista. O encontro e as contas não mudam.",
  confirm: "Marcar como conferido",
  confirming: "Marcando…",
  checked: "Operação marcada como conferida.",
  checkedBadge: "Conferido",
  checkedLine: (name: string, at: string) => `Conferido por ${name} em ${at}.`,
  side: { payable: "a pagar", receivable: "a receber" } as Readonly<Record<EncontroSideKind, string>>,
  emptyTitle: "Nada para conferir",
  emptyText: "Quando o estoque desfizer uma operação cuja conta tem encontro de contas ativo, ela aparece aqui.",
  emptyChecked: "Nenhuma operação conferida ainda.",
  count: (total: number) => (total === 1 ? "1 operação" : `${total} operações`),
  operation: {
    purchase: (date: string) => `Compra de grão de ${formatCalendarDate(date)}`,
    sale: (date: string) => `Venda de ${formatCalendarDate(date)}`,
    withdrawal: (date: string) => `Retirada de ${formatCalendarDate(date)}`,
    input_purchase: (date: string) => `Compra de insumos de ${formatCalendarDate(date)}`,
  } as Readonly<Record<ReviewOperationKind, (date: string) => string>>,
} as const;

export function monthOfDate(date: string): string {
  const [year, month] = date.split("-");
  return `${month}/${year}`;
}
