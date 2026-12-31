import { SHAREHOLDER_LIST_PATH, SHAREHOLDER_LIST_TITLE } from "@/lib/records/shareholders";

export function shareholderPositionPath(partnerId: string): string {
  return `/parceiros/${partnerId}/posicao`;
}

export const SHAREHOLDER_TEXTS = {
  listTitle: SHAREHOLDER_LIST_TITLE,
  listPath: SHAREHOLDER_LIST_PATH,
  listDescription: "Quanto a Cerealista deve a cada sócio, quanto ele deve, e o saldo. Nada é lançado aqui.",
  detailTitle: "Posição do sócio",
  notice: "Posição para conferência: nada foi lançado.",
  noName: "Sem nome",
  partner: "Sócio",
  companyOwes: "A Cerealista deve",
  shareholderOwes: "O sócio deve",
  net: "Saldo após o encontro",
  netMissing: "Saldo sem o valor do grão",
  favorCompany: "A favor da Cerealista",
  zero: "Zerado",
  withoutGrainValue: "sem o valor do grão",
  noPrice: "Sem preço de referência",
  emptyTitle: "Nenhum sócio cadastrado",
  emptyText:
    "Os sócios são escolhidos nas configurações do Financeiro. Quando houver sócios, a posição de cada um aparece aqui.",
  openSettings: "Abrir configurações",
  settingsPath: "/financeiro/configuracoes",
  notFoundTitle: "Sócio não encontrado",
  notFoundText: "O cadastro pode ter sido retirado da lista de sócios nas configurações.",
  backToPartner: "Voltar para o cadastro",
  backToList: "Voltar para a posição dos sócios",
  refresh: "Atualizar",
  refreshName: "Atualizar a posição",
  refreshing: "Atualizando…",
  refreshed: "Posição atualizada.",
  csv: "Baixar CSV",
  csvPending: "Gerando…",
  csvDone: "Arquivo baixado.",
  csvError: "Não foi possível gerar o arquivo. Tente de novo.",
  print: "Imprimir ou salvar PDF",
  printHelp: "Na janela de impressão, escolha papel A4 e desmarque “Cabeçalhos e rodapés”.",
  companyOwesHeading: "A Cerealista deve ao sócio",
  shareholderOwesHeading: "O sócio deve à Cerealista",
  paidBillsHeading: "Contas pagas pela Cerealista em nome do sócio",
  receivablesHeading: "Contas a receber do sócio em aberto",
  grainHeading: "Grão devido",
  advancesHeading: "Adiantamentos a abater",
  returnsToHimHeading: "Dinheiro a devolver ao sócio",
  returnsFromHimHeading: "Dinheiro que o sócio tem a devolver",
  returnsFootnote: "Já pago em contas de operações desfeitas. Sai daqui quando as baixas são estornadas.",
  notChargedHeading: "Não cobrado (fora das somas)",
  payablesCaption: "Contas a pagar em aberto ao sócio",
  paidBillsCaption: "Contas pagas em nome do sócio",
  receivablesCaption: "Contas a receber em aberto do sócio",
  account: "Conta",
  dueOn: "Vencimento",
  amount: "Valor da conta",
  settled: "Já pago",
  open: "Em aberto",
  lastSettled: "Último pagamento",
  paidAmount: "Valor pago",
  markedBy: "Marcada por",
  actions: "Ações",
  total: "Total",
  totalAll: "Total (todas as linhas)",
  noCategory: "Sem categoria",
  noPayee: "Sem favorecido",
  gross: "Bruto",
  withheld: "Retido",
  netValue: "Líquido",
  purchaseNote: "A conta é pelo líquido. Os impostos retidos são os registrados na compra.",
  companyOwesFootnote: "Não entram: salários e o que já foi pago ao sócio.",
  noPayables: "Nenhuma conta a pagar em aberto ao sócio.",
  noPaidBills: "Nenhuma conta marcada como paga em nome do sócio.",
  noReceivables: "Nenhuma conta a receber em aberto.",
  receivablesFootnote: "Armazenagem, limpeza e secagem não são cobradas de sócios e não aparecem aqui.",
  noGrain: "O sócio não deve grão.",
  grainFootnote: "O valor de referência é só para conferir. O grão continua devido em sacas e nada foi cobrado.",
  advancesFootnote: "Pago antes do grão. Sai daqui quando é abatido em uma carga ou devolvido.",
  setPrice: "Definir preço",
  changePrice: "Alterar preço",
  askOwner: "Peça a um dono para definir o preço.",
  missingTitle: "Falta o preço de referência",
  noHarvest: "(sem safra)",
  truncatedTitle: "Lista cortada",
  truncatedText: "Mostrando só as primeiras 500 linhas. Os totais contam todas.",
  truncatedCsv: "Lista cortada em 500 linhas; os totais contam todas.",
  seeAllPayables: "Ver todas em Contas a pagar",
  seeAllReceivables: "Ver todas em Contas a receber",
  farmsHeading: "Fazendas do sócio (fora do total)",
  farmDebtNote: "Fora do total",
  farmsFootnote:
    "A fazenda é ligada ao sócio quando o CPF dela é o mesmo do cadastro dele, a não ser que as Configurações dela digam outro sócio ou mais de um. Só contas entram aqui: nada muda no saldo.",
  kindTitle: "Conta",
  kindGrain: "Grão",
  unmark: "Desmarcar",
  payablesPath: "/financeiro/contas-a-pagar",
  receivablesPath: "/financeiro/contas-a-receber",
};

export function partnerNameOf(name: string | null | undefined): string {
  return name ?? SHAREHOLDER_TEXTS.noName;
}

export function farmNotLinkedText(farm: { farm_name: string; reason: string }): string {
  if (farm.reason === "several_partners") {
    return `Não ligada: ${farm.farm_name} tem o CPF de um sócio, mas tem mais de um sócio nas Configurações dela.`;
  }
  if (farm.reason === "other_partner") {
    return `Não ligada: ${farm.farm_name} tem o CPF de um sócio, mas o sócio nas Configurações dela não tem esse CPF no cadastro.`;
  }
  return `Não ligada a nenhum sócio pelo CPF: ${farm.farm_name}.`;
}

export function farmDebtText(farmName: string, amount: string): string {
  return `${farmName} deve à Cerealista: ${amount}. ${SHAREHOLDER_TEXTS.farmDebtNote}.`;
}

export function favorOf(amount: number, partnerName: string | null | undefined): string {
  if (amount < 0) return SHAREHOLDER_TEXTS.favorCompany;
  if (amount > 0) return `A favor de ${partnerNameOf(partnerName)}`;
  return SHAREHOLDER_TEXTS.zero;
}

export function grainLineName(line: { product_name: string | null; harvest_name: string | null }): string {
  const product = line.product_name ?? "";
  if (line.harvest_name === null) return `${product} ${SHAREHOLDER_TEXTS.noHarvest}`.trim();
  if (product !== "" && line.harvest_name.toLocaleLowerCase("pt-BR").startsWith(product.toLocaleLowerCase("pt-BR"))) {
    return line.harvest_name;
  }
  return `${product} ${line.harvest_name}`.trim();
}

export function advanceLineName(line: { contract_number: string | null; status: string }): string {
  const contract = line.contract_number === null ? "Contrato de compra" : `Compra ${line.contract_number}`;
  return `${contract} (${line.status === "closed" ? "encerrado" : "aberto"})`;
}
