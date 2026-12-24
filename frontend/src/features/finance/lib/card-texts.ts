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
  accountsGroup: "Contas",
  chooseAccountOrCard: "Escolha a conta ou o cartão",
  noBankAccount: "Nenhuma conta do tipo Banco encontrada.",
  loadError: "Não foi possível carregar os cartões.",
  created: "Cartão cadastrado.",
  saved: "Alterações salvas.",
  removed: "Cartão removido.",
  removeAction: "Remover cartão",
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

export function cardNumberText(card: { brand: string; last_digits: string }): string {
  return `${card.brand} · final ${card.last_digits}`;
}

export function removeCardTitle(name: string): string {
  return `Remover ${name}?`;
}
