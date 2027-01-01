export { harvestClosingPath, newHarvestClosingPath } from "@/lib/records/harvest-closings";

export const FINANCE_PATHS = {
  accounts: "/financeiro/contas",
  newAccount: "/financeiro/contas/nova",
  removedAccounts: "/financeiro/contas/removidas",
  cardPreview: "/financeiro/contas/conferir-cartoes",
  newCard: "/financeiro/contas/cartoes/novo",
  transactions: "/financeiro/lancamentos",
  newTransaction: "/financeiro/lancamentos/novo",
  categories: "/financeiro/categorias",
  settings: "/financeiro/configuracoes",
  payables: "/financeiro/contas-a-pagar",
  receivables: "/financeiro/contas-a-receber",
} as const;

export function accountPath(id: string): string {
  return `${FINANCE_PATHS.accounts}/${id}`;
}

export function cardPath(id: string): string {
  return `${FINANCE_PATHS.accounts}/cartoes/${id}`;
}

export function cardBillsPath(cardId: string): string {
  return `${cardPath(cardId)}/faturas`;
}

export function cardBillPath(id: string): string {
  return `${FINANCE_PATHS.payables}/faturas/${id}`;
}

export function titlePath(id: string, direction: "in" | "out"): string {
  return `${direction === "out" ? FINANCE_PATHS.payables : FINANCE_PATHS.receivables}/${id}`;
}

export function historyPath(entity: string, id: string): string {
  return `/auditoria/alteracoes?entidade=${entity}&registro=${id}`;
}

export function transactionEditPath(id: string, back?: string): string {
  const path = `${FINANCE_PATHS.transactions}/${id}/editar`;
  return back ? `${path}?voltar=${encodeURIComponent(back)}` : path;
}

export function statementPath(accountId: string): string {
  return `${FINANCE_PATHS.transactions}?conta=${accountId}`;
}

export function statementPeriodPath(accountId: string, from: string, to: string): string {
  return `${statementPath(accountId)}&periodo=personalizado&de=${from}&ate=${to}`;
}

export function categoryTitlesPath(id: string, kind: string): string {
  const list = kind === "income" ? FINANCE_PATHS.receivables : FINANCE_PATHS.payables;
  return `${list}?categoria=${id}&situacao=todas`;
}

export const OPERATION_PATHS = {
  inputPurchases: "/financeiro/compras-de-insumos",
  newInputPurchase: "/financeiro/compras-de-insumos/nova",
  freights: "/financeiro/fretes",
  newFreight: "/financeiro/fretes/novo",
  employeePayments: "/financeiro/pagamentos-a-funcionarios",
  newEmployeePayment: "/financeiro/pagamentos-a-funcionarios/novo",
  employeePaymentsSummary: "/financeiro/pagamentos-a-funcionarios/resumo",
  monthSalaries: "/financeiro/pagamentos-a-funcionarios/salarios",
} as const;

export function titleListPath(kind: "payable" | "receivable"): string {
  return kind === "payable" ? FINANCE_PATHS.payables : FINANCE_PATHS.receivables;
}

export function titleHref(id: string, kind: "payable" | "receivable"): string {
  return `${titleListPath(kind)}/${id}`;
}

export function titleEditPath(id: string, kind: "payable" | "receivable"): string {
  return `${titleHref(id, kind)}/editar`;
}

export function newTitlePath(kind: "payable" | "receivable"): string {
  return `${titleListPath(kind)}/nova`;
}

export function inputPurchasePath(id: string): string {
  return `${OPERATION_PATHS.inputPurchases}/${id}`;
}

export function inputPurchaseFromNotePath(noteId: string): string {
  return `${OPERATION_PATHS.newInputPurchase}?nota=${encodeURIComponent(noteId)}`;
}

export function purchaseRequestPath(id: string): string {
  return `/comercial/compras/pedidos/${id}`;
}

export function employeePaymentPath(id: string): string {
  return `${OPERATION_PATHS.employeePayments}/${id}`;
}

export function freightPath(id: string): string {
  return `${OPERATION_PATHS.freights}/${id}`;
}

export function ticketPath(id: string): string {
  return `/balanca/tickets/${id}`;
}

export function partnerTicketsPath(partnerId: string): string {
  return `/balanca/tickets?parceiro=${partnerId}&periodo=todos`;
}

export function partnerPath(id: string): string {
  return `/parceiros/${id}`;
}

export function productPath(id: string): string {
  return `/estoque/produtos/${id}`;
}

export const COMMERCIAL_PATHS = {
  boardPrices: "/comercial/lousa",
  contracts: "/comercial/contratos",
  newContract: "/comercial/contratos/novo",
  purchases: "/comercial/compras",
  newPurchase: "/comercial/compras/nova",
  sales: "/comercial/vendas",
  companyWithdrawals: "/comercial/vendas/retiradas",
  withdrawals: "/comercial/retiradas",
} as const;

export const HARVEST_POSITION_PATH = "/comercial/posicao-da-safra";

export function harvestPositionPath(harvestId: string): string {
  return `${HARVEST_POSITION_PATH}?safra=${harvestId}`;
}

export const COMMISSIONS_PATH = "/financeiro/comissoes";

export const BROKER_DEBITS_PATH = `${COMMISSIONS_PATH}/devolucoes`;

export function contractCommissionsPath(contractId: string): string {
  return `${COMMISSIONS_PATH}?contrato=${contractId}&periodo=todos`;
}

export function brokerageCommissionsPath(brokerageId: string): string {
  return `${COMMISSIONS_PATH}?corretagem=${brokerageId}&periodo=todos`;
}

export function contractPath(id: string): string {
  return `${COMMERCIAL_PATHS.contracts}/${id}`;
}

export function contractEditPath(id: string): string {
  return `${contractPath(id)}/editar`;
}

export function newContractPath(
  prefill: { kind?: string; partner?: string; product?: string; harvest?: string } = {},
): string {
  const query = new URLSearchParams();
  if (prefill.kind) query.set("tipo", prefill.kind);
  if (prefill.partner) query.set("parceiro", prefill.partner);
  if (prefill.product) query.set("produto", prefill.product);
  if (prefill.harvest) query.set("safra", prefill.harvest);
  const text = query.toString();
  return text ? `${COMMERCIAL_PATHS.newContract}?${text}` : COMMERCIAL_PATHS.newContract;
}

export function contractPurchasePath(contractId: string): string {
  return `${COMMERCIAL_PATHS.newPurchase}?contrato=${contractId}`;
}

export function contractDeliveriesPath(kind: "purchase" | "sale", contractId: string): string {
  const list = kind === "purchase" ? COMMERCIAL_PATHS.purchases : COMMERCIAL_PATHS.sales;
  return `${list}?contrato=${contractId}&periodo=todos`;
}

export function purchasePath(id: string): string {
  return `${COMMERCIAL_PATHS.purchases}/${id}`;
}

export function salePath(id: string): string {
  return `${COMMERCIAL_PATHS.sales}/${id}`;
}

export function saleSplitPath(id: string, fromContract?: string): string {
  const path = `${salePath(id)}/dividir`;
  return fromContract ? `${path}?${new URLSearchParams({ contrato: fromContract, voltar: "contrato" })}` : path;
}

export function movementCompanyWithdrawalPath(movementId: string): string {
  return `${COMMERCIAL_PATHS.companyWithdrawals}?movimento=${movementId}&periodo=todos`;
}

export function withdrawalPath(id: string): string {
  return `${COMMERCIAL_PATHS.withdrawals}/${id}`;
}

export const WITHOUT_HARVEST_PARAM = "sem";

export function newPurchasePath(
  prefill: { producer?: string | null; product?: string | null; harvest?: string | null } = {},
): string {
  const query = new URLSearchParams();
  if (prefill.producer) query.set("produtor", prefill.producer);
  if (prefill.product) query.set("produto", prefill.product);
  if (prefill.harvest) query.set("safra", prefill.harvest);
  else if (prefill.harvest === null && prefill.product) query.set("safra", WITHOUT_HARVEST_PARAM);
  const text = query.toString();
  return text ? `${COMMERCIAL_PATHS.newPurchase}?${text}` : COMMERCIAL_PATHS.newPurchase;
}

export function purchaseFromNotePath(noteId: string): string {
  return `${COMMERCIAL_PATHS.newPurchase}?nota=${encodeURIComponent(noteId)}`;
}

export function contractFromNotePath(noteId: string): string {
  return `${COMMERCIAL_PATHS.newContract}?nota=${encodeURIComponent(noteId)}`;
}

export function purchaseWithholdingsEditPath(id: string): string {
  return `${purchasePath(id)}/impostos`;
}

export const WITHHOLDING_PATHS = {
  list: "/financeiro/impostos-retidos",
  taxes: "/financeiro/impostos-retidos/impostos",
  newTax: "/financeiro/impostos-retidos/impostos/novo",
} as const;

export function withholdingTaxPath(id: string): string {
  return `${WITHHOLDING_PATHS.taxes}/${id}`;
}

export function taxWithholdingsPath(taxId: string): string {
  return `${WITHHOLDING_PATHS.list}?imposto=${taxId}`;
}

export function periodWithholdingsPath(from: string, to: string): string {
  return `${WITHHOLDING_PATHS.list}?periodo=personalizado&de=${from}&ate=${to}`;
}

export function partnerPaymentAccountsPath(partnerId: string): string {
  return `${partnerPath(partnerId)}/contas-para-pagamento`;
}

export function newPartnerPaymentAccountPath(partnerId: string): string {
  return `${partnerPaymentAccountsPath(partnerId)}/nova`;
}

export function movementPath(id: string): string {
  return `/estoque/movimentos/${id}`;
}

export function newMovementPath(kind: "exit" | "adjustment" | "transfer"): string {
  return `/estoque/movimentos/novo?tipo=${kind}`;
}

export function productBoardPricesPath(productId: string): string {
  return `${COMMERCIAL_PATHS.boardPrices}?produto=${productId}`;
}

export function productPurchasesPath(productId: string): string {
  return `${COMMERCIAL_PATHS.purchases}?produto=${productId}`;
}

export const HARVESTS_PATH = "/estoque/safras";

export const GRAIN_DEBT_HISTORY_PATH = "/estoque/dividas-de-grao?aba=historico";

export function grainDebtsPath(ownerId: string, productId: string, harvestId: string | null): string {
  const harvest = harvestId ? `&safra=${harvestId}` : "";
  return `/estoque/dividas-de-grao?dono=${ownerId}&produto=${productId}${harvest}`;
}

export function harvestPath(id: string): string {
  return `${HARVESTS_PATH}/${id}`;
}

export function operationMovementsPath(origin: string, id: string): string {
  return `/estoque/movimentos?origem=${origin}&origem_id=${id}`;
}

const ORIGIN_ROUTES: Readonly<Record<string, string>> = {
  purchase: "/comercial/compras",
  sale: "/comercial/vendas",
  withdrawal: "/comercial/retiradas",
  freight: OPERATION_PATHS.freights,
  input_purchase: OPERATION_PATHS.inputPurchases,
  employee_payment: OPERATION_PATHS.employeePayments,
  contract_shortfall: "/comercial/contratos",
};

export const ORIGIN_READ_PERMISSIONS: Readonly<Record<string, string>> = {
  purchase: "purchase:read",
  sale: "sale:read",
  sale_allocation: "sale:read",
  withdrawal: "withdrawal:read",
  freight: "freight:read",
  input_purchase: "input_purchase:read",
  fixation: "fixation:read",
  brokerage: "commission:read",
  broker_debit: "commission:read",
  employee_payment: "employee_payment:read",
  contract_shortfall: "contract:read",
};

export function originPath(origin: string, originId: string | null): string | null {
  if (origin === "brokerage") return originId ? brokerageCommissionsPath(originId) : null;
  if (origin === "broker_debit") return originId ? `${BROKER_DEBITS_PATH}?situacao=confirmed&proposta=${originId}` : null;
  const route = ORIGIN_ROUTES[origin];
  return route && originId ? `${route}/${originId}` : null;
}

export type TitleOriginOf = { origin: string; origin_id: string | null; origin_sale_id?: string | null };

export function titleOriginPath(title: TitleOriginOf): string | null {
  return title.origin === "sale_allocation"
    ? originPath("sale", title.origin_sale_id ?? null)
    : originPath(title.origin, title.origin_id);
}

export function originTitlesPath(kind: "payable" | "receivable", origin: string, originId: string): string {
  return `${titleListPath(kind)}?origem=${origin}&origem_id=${originId}&situacao=todas`;
}
