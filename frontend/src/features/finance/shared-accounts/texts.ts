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
  exists: "Estas companhias já estão vinculadas.",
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
  loading: "Carregando contas de outras companhias…",
  error: "Não foi possível carregar as contas de outras companhias.",
} as const;

export function offeredAccountName(account: string, company: string): string {
  return `${account} · ${company}`;
}

export const INTERCOMPANY_TEXTS = {
  noticeTitle: "Conta de outra companhia",
  notAvailable: "Esta conta não está disponível para esta companhia.",
  offline: "Sem conexão com o servidor. Confira a internet e tente de novo.",
} as const;

export function intercompanyNotice(account: string, company: string, net: string): string {
  return `O valor sai da conta ${account} da ${company}, não desta companhia. Com a baixa, esta companhia fica devendo ${net} à ${company}: uma conta a pagar é criada aqui e uma conta a receber lá.`;
}

export function intercompanyDescriptionLine(company: string, description: string): string {
  return `A ${company} vê a descrição desta conta: «${description}».`;
}

export function intercompanyNet(account: string, company: string): string {
  return `${account} da ${company}`;
}

export function intercompanyDone(company: string): string {
  return `Baixa registrada. A conta a pagar à ${company} foi criada.`;
}
