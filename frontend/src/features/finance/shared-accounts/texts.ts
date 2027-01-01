import { formatMoney } from "@/lib/formatters";

import { shortText } from "../lib/text-limits";

export const SHARED_ACCOUNTS_PATH = "/financeiro/contas/entre-companhias";

export const SHARED_ACCOUNTS_TEXTS = {
  title: "Contas entre companhias",
  entry: "Contas entre companhias",
  intro:
    "Companhias do mesmo dono podem pagar contas a pagar uma da outra com as contas que cada uma oferece. A outra companhia só vê o nome da conta.",
  link: "Vincular companhia",
  emptyTitle: "Nenhuma companhia vinculada",
  emptyDescription:
    "Se você é dono de outra companhia, vincule as duas para que uma possa pagar contas a pagar da outra com uma conta oferecida, como o cartão da fazenda pagando uma despesa da cerealista.",
  noAccounts: "Esta companhia não tem contas cadastradas.",
  registerAccount: "Cadastrar conta",
  undo: "Desfazer vínculo",
  undoPending: "Desfazendo…",
  undone: "Vínculo desfeito.",
  retry: "Tentar de novo",
  sharedOwnerTitle: "As companhias não têm mais um dono em comum",
  sharedOwnerText:
    "As contas oferecidas não podem ser usadas, nos dois sentidos, até alguém ser dono das duas de novo. Os pagamentos já feitos continuam.",
  dialogDescription: "Escolha outra companhia de que você também é dono.",
  company: "Companhia",
  dialogHelp:
    "Depois de vincular, cada companhia escolhe quais contas oferece à outra. Nenhuma conta é oferecida agora.",
  submit: "Vincular",
  submitPending: "Vinculando…",
  noOtherCompany: "Você não é dono de outra companhia. Para vincular, é preciso ser dono das duas.",
  goneOffer: "Esta conta ou este vínculo não existe mais.",
} as const;

export function linkedAt(date: string): string {
  return `Vinculada em ${date}`;
}

export function offerHeading(other: string): string {
  return `Contas desta companhia que a ${other} pode usar`;
}

export function offerHelp(other: string): string {
  return `A ${other} vê só o nome. Cada pagamento sai do saldo da conta e cria aqui uma conta a receber da ${other}.`;
}

export function receivedHeading(other: string): string {
  return `Contas da ${other} que esta companhia pode usar`;
}

export function receivedEmpty(other: string): string {
  return `A ${other} ainda não ofereceu contas. Para oferecer, entre na ${other} e abra esta página.`;
}

export const RECEIVED_NOTE = "Quem dá baixa precisa da permissão Usar conta de outra companhia.";

export function switchName(account: string, other: string): string {
  return `Oferecer ${account} à ${other}`;
}

export function offeredToast(other: string, account: string): string {
  return `A ${other} pode usar a conta ${account}.`;
}

export function withdrawnToast(other: string, account: string): string {
  return `A ${other} não pode mais usar a conta ${account}. Os pagamentos já feitos continuam.`;
}

export function linkedToast(other: string): string {
  return `Companhias vinculadas. Agora escolha as contas que a ${other} pode usar.`;
}

export function undoTitle(other: string): string {
  return `Desfazer o vínculo com a ${other}?`;
}

export const UNDO_DESCRIPTION =
  "As contas oferecidas deixam de poder ser usadas, nos dois sentidos. Os pagamentos já feitos continuam nas duas companhias, com os nomes de quando foram feitos. Para vincular de novo, as contas precisam ser oferecidas outra vez.";

export const OFFERED_GROUP_TEXTS = {
  own: "Desta companhia",
  other: "De outras companhias",
  error: "Não foi possível carregar as contas de outras companhias.",
} as const;

export function offeredAccountName(account: string, company: string): string {
  return `${account} · ${company}`;
}

export const INTERCOMPANY_TEXTS = {
  noticeTitle: "Conta de outra companhia",
  cardNoticeTitle: "Cartão de outra companhia",
  cardPurchase: "Compra no",
  notAvailable: "Esta conta não está disponível para esta companhia.",
} as const;

export function intercompanyNotice(account: string, company: string, net: string): string {
  return `O valor sai da conta ${account} da ${company}, não desta companhia. Com a baixa, esta companhia fica devendo ${net} à ${company}: uma conta a pagar é criada aqui e uma conta a receber lá.`;
}

export function intercompanyCardNotice(card: string, company: string, net: string): string {
  return `A compra entra no cartão ${card} da ${company}. Esta companhia fica devendo ${net} à ${company}, com vencimento na data da baixa.`;
}

export function intercompanyDescriptionLine(company: string, description: string): string {
  return `A ${company} vê a descrição desta conta: “${shortText(description)}”.`;
}

export function intercompanyNet(account: string, company: string): string {
  return `${account} da ${company}`;
}

export function intercompanyDone(company: string): string {
  return `Baixa registrada. A conta a pagar à ${company} foi criada.`;
}

export const REVERSE_TEXTS = {
  expenseConfirm: "Estornar baixa",
  accountConfirm: "Estornar pagamento",
  pending: "Estornando…",
  loading: "Carregando o pagamento…",
  loadError: "Não foi possível carregar o pagamento.",
  expenseDone: "Baixa estornada.",
  accountDone: "Pagamento estornado.",
  expenseGone: "Essa baixa não existe mais.",
  accountGone: "Este pagamento já foi estornado.",
  seeSettlement: "Ver o acerto",
  seeReceivable: "Ver a conta a receber",
  removeHintOwner: (company: string) => `Vem de um pagamento da ${company}: use Estornar pagamento.`,
  removeHintOthers: (company: string) =>
    `Vem de um pagamento da ${company}: só um dono desta companhia ou a ${company} pode estornar.`,
  reverseItem: "Estornar pagamento",
} as const;

export function expenseReverseTitle(date: string): string {
  return `Estornar a baixa de ${date}?`;
}

export function expenseReverseDescription(account: string, company: string, installment: number): string {
  return `A baixa é desfeita e o lançamento sai da conta ${account} da ${company}. O acerto entre as companhias (a conta a pagar aqui e a conta a receber lá) é removido. A parcela ${installment} volta a ficar em aberto. As duas companhias registram o estorno.`;
}

export function expenseCardReverseDescription(card: string, company: string, installment: number): string {
  return `A compra sai do cartão ${card} da ${company} e a baixa é desfeita. O acerto entre as companhias é removido. A parcela ${installment} volta a ficar em aberto.`;
}

export function accountCardReverseDescription(card: string, company: string): string {
  return `A compra sai das faturas de ${card} e continua nelas como estornada, fora do total. A conta a receber é removida. Na ${company}, a baixa é desfeita e a conta volta a ficar em aberto.`;
}

export function accountReverseTitle(company: string): string {
  return `Estornar o pagamento da ${company}?`;
}

export function accountReverseDescription(amount: string, company: string): string {
  return `O lançamento de ${amount} sai desta conta e a conta a receber da ${company} é removida. Na ${company}, a baixa é desfeita e a conta a pagar volta a ficar em aberto. As duas companhias registram o estorno.`;
}

export function otherOwnerHint(company: string): string {
  return `Um dono da ${company} ainda pode estornar este pagamento, pela ${company}.`;
}

export function paidTo(company: string): string {
  return `Pago para a ${company} · cria uma conta a receber`;
}

export const REFUND_TEXTS = {
  register: "Registrar reembolso",
  registering: "Registrando…",
  amount: "Valor do reembolso",
  date: "Data do reembolso",
  amountRequired: "Informe o valor.",
  dateRequired: "Informe a data do reembolso.",
  overLimit: "O reembolso passa do que ainda pode ser reembolsado.",
  beforePayment: "A data não pode ser anterior ao pagamento.",
  nothingLeft: "Esta compra já foi toda reembolsada.",
  loading: "Carregando o pagamento",
  paymentError: "Não foi possível carregar o pagamento.",
  done: "Reembolso registrado.",
  gone: "Isso já foi estornado.",
  list: "Reembolsos",
  listError: "Não foi possível carregar os reembolsos.",
  reverse: "Estornar reembolso",
  reversing: "Estornando…",
  reversed: "Reembolso estornado.",
  seeReceivable: "Ver a conta a receber",
  seePayable: "Ver a conta a pagar",
  offsetBy: "Abatida por um reembolso",
  offsetHelp: "Para desfazer, estorne o reembolso.",
  removeHintOwner: (company: string) => `Vem de um reembolso da ${company}: use Estornar reembolso.`,
} as const;

export function refundOfPaymentText(expense: boolean, description: string, account: string, company: string): string {
  return expense ? `Compra “${shortText(description)}”, paga com ${account}` : `Compra “${shortText(description)}”, para a ${company}`;
}

export function refundLimitText(left: number): string {
  return `Pode reembolsar até ${formatMoney(left)}.`;
}

export function refundEffectText(expense: boolean, company: string): string {
  const rest = expense ? `a ${company} fica devendo a esta companhia` : `esta companhia fica devendo à ${company}`;
  return `O reembolso diminui o que se deve entre as duas companhias. O que passar disso, ${rest}.`;
}

export function owedByRefundText(expense: boolean, company: string, owed: number): string {
  return expense
    ? `A ${company} passa a dever ${formatMoney(owed)} a esta companhia.`
    : `Esta companhia passa a dever ${formatMoney(owed)} à ${company}.`;
}

export function refundReducedText(amount: number): string {
  return `${formatMoney(amount)} abatidos da dívida`;
}

export function refundOwedText(amount: number, company: string): string {
  return `${formatMoney(amount)} a receber da ${company}`;
}

export function refundReverseName(date: string): string {
  return `Estornar o reembolso de ${date}`;
}

export function refundReverseTitle(date: string): string {
  return `${refundReverseName(date)}?`;
}

export function refundReverseDescription(expense: boolean, amount: string, company: string, owes: boolean): string {
  if (expense) {
    const created = owes ? ` O que ele criou a receber da ${company} é removido.` : "";
    return `${amount} voltam a contar como despesa e o que ele abateu volta a ser devido.${created}`;
  }
  const created = owes ? ` A conta a pagar à ${company} que ele criou é removida.` : "";
  return `O crédito sai da fatura e continua nela como estornado. O que ele abateu volta a ser devido.${created}`;
}

export function otherOwnerRefundHint(company: string): string {
  return `Um dono da ${company} ainda pode fazer isto pela ${company}.`;
}

export function refundOf(company: string): string {
  return `Reembolso de uma compra da ${company}`;
}

export function refundOriginLine(date: string): string {
  return `Reembolso de ${date}`;
}

export const TITLE_TEXTS = {
  origin: "Acerto entre companhias",
  otherCompany: "Outra companhia",
  seePaid: "Ver a conta paga",
  seeStatement: "Ver no extrato",
  categoryFixed: "A categoria do acerto entre companhias não muda.",
  generatedNotice:
    "Esta conta vem de um acerto entre companhias. O valor total não muda. Você pode mudar a descrição e a data de vencimento enquanto não houver baixa.",
} as const;

export function expensePaymentLine(description: string, account: string, company: string, date: string): string {
  return `Pagamento de “${shortText(description)}” com a conta ${account} da ${company} em ${date}`;
}

export function accountPaymentLine(description: string, company: string, account: string, date: string): string {
  return `Pagamento de “${shortText(description)}” da ${company} com a conta ${account} em ${date}`;
}

export const BOTH_SIDES_TEXTS = {
  action: "Baixar nas duas companhias",
  useBoth:
    "Esta conta também existe na outra companhia. Use “Baixar nas duas companhias” para as duas ficarem iguais. “Dar baixa” serve só com juros, multa, desconto ou cartão de crédito, ou quando a data é anterior à abertura das contas de uma das duas.",
  alone: "Esta baixa vale só nesta companhia. O lado da outra não muda.",
  submit: "Baixar nas duas",
  pending: "Registrando…",
  loading: "Carregando o acerto…",
  loadError: "Não foi possível carregar os dados do acerto.",
  amount: "Valor",
  amountRequired: "Informe o valor.",
  overOpen: "O valor passa do que está em aberto.",
  date: "Data",
  dateRequired: "Informe a data.",
  accountRequired: "Escolha a conta.",
  differs:
    "O valor em aberto deste acerto é diferente nas duas companhias, então ele não pode ser baixado nas duas de uma vez. Nada foi lançado.",
  nothingOpen: "Este acerto não tem mais nada em aberto.",
  done: "Baixa registrada nas duas companhias.",
  reverseConfirm: "Estornar nas duas",
  reversePending: "Estornando…",
  reversed: "Baixa estornada nas duas companhias.",
  gone: "Essa baixa já foi estornada.",
  differingTitle: "Acertos com valores diferentes",
  differingHelp:
    "O valor em aberto destes acertos não é o mesmo nas duas companhias. Esta lista só mostra: nada é ajustado sozinho.",
  here: "Em aberto aqui",
  see: "Ver a conta",
} as const;

export function bothSidesNotice(payable: boolean, company: string): string {
  return payable
    ? `O valor sai da conta desta companhia e entra na conta da ${company}. O acerto baixa nas duas pelo mesmo valor, sem juros nem desconto.`
    : `O valor sai da conta da ${company} e entra na conta desta companhia. O acerto baixa nas duas pelo mesmo valor, sem juros nem desconto.`;
}

export function openHereText(open: number): string {
  return `Em aberto: ${formatMoney(open)}.`;
}

export function ownAccountLabel(payable: boolean): string {
  return payable ? "Sai da conta (desta companhia)" : "Entra na conta (desta companhia)";
}

export function otherAccountLabel(payable: boolean, company: string): string {
  return payable ? `Entra na conta (${company})` : `Sai da conta (${company})`;
}

export function alsoSettledIn(company: string): string {
  return `Baixada também na ${company}`;
}

export function bothSidesReverseTitle(date: string): string {
  return `Estornar a baixa de ${date} nas duas companhias?`;
}

export function bothSidesReverseDescription(amount: number, company: string): string {
  return `O lançamento de ${formatMoney(amount)} sai da conta desta companhia e da conta da ${company}, e o acerto volta a ficar em aberto nas duas. Os comprovantes anexados continuam guardados.`;
}

export function openThere(company: string): string {
  return `Em aberto na ${company}`;
}

export function seeDifferingName(company: string, open: number): string {
  return `${BOTH_SIDES_TEXTS.see} com a ${company}, ${formatMoney(open)} em aberto aqui`;
}
