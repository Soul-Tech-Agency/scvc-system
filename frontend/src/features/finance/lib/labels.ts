import { formatCount } from "@/lib/formatters";

export const ACCOUNT_KINDS = ["bank", "cash", "card"] as const;
export type AccountKind = (typeof ACCOUNT_KINDS)[number];

export const CATEGORY_KINDS = ["expense", "income"] as const;
export type CategoryKind = (typeof CATEGORY_KINDS)[number];

export const DIRECTIONS = ["in", "out"] as const;
export type Direction = (typeof DIRECTIONS)[number];

export const ACCOUNT_KIND_LABELS: Readonly<Record<AccountKind, string>> = {
  bank: "Banco",
  cash: "Caixa",
  card: "Cartão",
};

export const CATEGORY_KIND_LABELS: Readonly<Record<CategoryKind, string>> = {
  expense: "Despesa",
  income: "Receita",
};

export const CATEGORY_KIND_PLURALS: Readonly<Record<CategoryKind, string>> = {
  expense: "Despesas",
  income: "Receitas",
};

export const SYSTEM_CATEGORY_LABEL = "Do sistema";
export const REMOVED_ACCOUNT_LABEL = "Conta removida";
export const REMOVED_CATEGORY_LABEL = "Categoria removida";
export const NOT_APPLICABLE_TEXT = "não se aplica";

export const ACCOUNTS_NO_PERMISSION =
  "Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”.";
export const CATEGORIES_NO_PERMISSION = "Você não tem permissão para ver as categorias.";

export function isAccountKind(value: unknown): value is AccountKind {
  return value === "bank" || value === "cash" || value === "card";
}

export function isCategoryKind(value: unknown): value is CategoryKind {
  return value === "expense" || value === "income";
}

export function isDirection(value: unknown): value is Direction {
  return value === "in" || value === "out";
}

export function accountKindLabel(kind: string): string {
  return isAccountKind(kind) ? ACCOUNT_KIND_LABELS[kind] : kind;
}

export function categoryKindLabel(kind: string): string {
  return isCategoryKind(kind) ? CATEGORY_KIND_LABELS[kind] : kind;
}

type BankFields = { bank_code: string; branch: string; number: string };

export function bankText(bank: BankFields | null): string | null {
  if (!bank) return null;
  return `${bank.bank_code} · Ag. ${bank.branch} · ${bank.number}`;
}

export function accountDetailText(account: { kind: string; bank: BankFields | null }): string {
  const bank = bankText(account.bank);
  if (account.kind === "bank" && bank) return `Banco ${bank}`;
  return accountKindLabel(account.kind);
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function accountCountText(count: number): string {
  return plural(count, "conta", "contas");
}

export function transactionCountText(count: number): string {
  return plural(count, "lançamento", "lançamentos");
}

export function categoryCountText(count: number): string {
  return plural(count, "categoria", "categorias");
}

export function withdrawalCountText(count: number): string {
  return plural(count, "retirada", "retiradas");
}

export const TITLE_KINDS = ["payable", "receivable"] as const;
export type TitleKind = (typeof TITLE_KINDS)[number];

export function isTitleKind(value: unknown): value is TitleKind {
  return value === "payable" || value === "receivable";
}

export const TITLE_ORIGINS = [
  "manual",
  "purchase",
  "sale",
  "sale_allocation",
  "fixation",
  "withdrawal",
  "freight",
  "input_purchase",
  "brokerage",
  "monthly_withholding",
  "employee_payment",
  "intercompany_payable",
  "intercompany_receivable",
  "intercompany_refund_payable",
  "intercompany_refund_receivable",
  "broker_debit",
  "service_statement",
  "waiver_shortfall_charge",
  "contract_shortfall",
] as const;
export type TitleOrigin = (typeof TITLE_ORIGINS)[number];

export function isTitleOrigin(value: unknown): value is TitleOrigin {
  return TITLE_ORIGINS.some((origin) => origin === value);
}

export const TITLE_ORIGIN_LABELS: Readonly<Record<TitleOrigin, string>> = {
  manual: "Manual",
  purchase: "Compra de grão",
  sale: "Venda",
  sale_allocation: "Venda",
  fixation: "Fixação",
  withdrawal: "Retirada",
  freight: "Frete",
  input_purchase: "Compra de insumos",
  brokerage: "Comissão de corretagem",
  monthly_withholding: "Imposto retido",
  employee_payment: "Pagamento a funcionário",
  intercompany_payable: "Acerto entre companhias",
  intercompany_receivable: "Acerto entre companhias",
  intercompany_refund_payable: "Reembolso entre companhias",
  intercompany_refund_receivable: "Reembolso entre companhias",
  broker_debit: "Débito do corretor",
  service_statement: "Medição de serviço",
  waiver_shortfall_charge: "Isenção excedida",
  contract_shortfall: "Diferença de contrato",
};

export function titleOriginLabel(origin: string): string {
  return isTitleOrigin(origin) ? TITLE_ORIGIN_LABELS[origin] : origin;
}

type OriginWords = { indefinite: string; definite: string };

type RefundOrigin = "intercompany_refund_payable" | "intercompany_refund_receivable";
type IntercompanyOrigin = "intercompany_payable" | "intercompany_receivable" | RefundOrigin;

type OperationOrigin = Exclude<TitleOrigin, "manual" | "monthly_withholding" | "brokerage" | IntercompanyOrigin>;

export const WITHHELD_TAX_ORIGIN = "monthly_withholding";

export function isRefundOrigin(origin: string): origin is RefundOrigin {
  return origin === "intercompany_refund_payable" || origin === "intercompany_refund_receivable";
}

export function isIntercompanyOrigin(origin: string): origin is IntercompanyOrigin {
  return origin === "intercompany_payable" || origin === "intercompany_receivable" || isRefundOrigin(origin);
}

export const WITHHELD_TAX_TOTAL_NOTICE =
  "Esta é a guia do mês: ela soma os impostos retidos nas compras do mês. O valor muda quando uma compra do mês muda.";

export const BROKERAGE_ORIGIN = "brokerage";

export const BROKERAGE_DATE_NOTICE =
  "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato.";

export const BROKERAGE_HINT = "Vem das comissões do corretor.";

export const WITHHELD_TAX_HINT = "Vem dos impostos retidos.";

const ORIGIN_WORDS: Readonly<Record<OperationOrigin, OriginWords>> = {
  purchase: { indefinite: "uma compra", definite: "a compra" },
  sale: { indefinite: "uma venda", definite: "a venda" },
  sale_allocation: { indefinite: "uma venda", definite: "a venda" },
  fixation: { indefinite: "uma fixação", definite: "a fixação" },
  withdrawal: { indefinite: "uma retirada", definite: "a retirada" },
  freight: { indefinite: "um frete", definite: "o frete" },
  input_purchase: { indefinite: "uma compra de insumos", definite: "a compra de insumos" },
  employee_payment: { indefinite: "um pagamento a funcionário", definite: "o pagamento a funcionário" },
  broker_debit: { indefinite: "uma devolução de comissão", definite: "a devolução de comissão" },
  service_statement: { indefinite: "uma medição de serviço", definite: "a medição" },
  waiver_shortfall_charge: { indefinite: "uma cobrança de isenção excedida", definite: "o contrato de serviço" },
  contract_shortfall: { indefinite: "um encerramento de contrato", definite: "o contrato" },
};

export function originWords(origin: string): OriginWords {
  if (
    isTitleOrigin(origin) &&
    origin !== "manual" &&
    origin !== WITHHELD_TAX_ORIGIN &&
    origin !== BROKERAGE_ORIGIN &&
    !isIntercompanyOrigin(origin)
  ) {
    return ORIGIN_WORDS[origin];
  }
  return { indefinite: "uma operação", definite: "a operação" };
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const ORIGIN_UNDO: Readonly<Record<string, { notice: string; hint: string }>> = {
  broker_debit: {
    notice:
      "Esta conta é de uma devolução de comissão confirmada. Se não for cobrar, o dono pode usar “Não cobrar”.",
    hint: "Vem de uma devolução de comissão: não dá para desfazer.",
  },
  service_statement: {
    notice: "Esta conta foi criada por uma medição de serviço. Para tirar, estorne a medição.",
    hint: "Vem de uma medição de serviço: estorne a medição.",
  },
  waiver_shortfall_charge: {
    notice:
      "Esta conta é de uma cobrança de isenção excedida aprovada. A aprovação não pode ser desfeita. Se não for cobrar, o dono pode usar “Não cobrar”.",
    hint: "Vem de uma isenção excedida aprovada: não dá para desfazer.",
  },
  contract_shortfall: {
    notice:
      "Esta conta é a diferença cobrada no encerramento de um contrato. Se o valor não for devido, o dono pode reabrir o contrato, enquanto a conta não tem pagamento, usar “Não cobrar” ou, numa conta a pagar, “Dívida perdoada pelo credor”.",
    hint: "Vem do encerramento de um contrato: o dono pode reabrir o contrato.",
  },
};

export function generatedTitleHint(origin: string): string {
  if (ORIGIN_UNDO[origin]) return ORIGIN_UNDO[origin].hint;
  if (origin === WITHHELD_TAX_ORIGIN) return WITHHELD_TAX_HINT;
  if (origin === BROKERAGE_ORIGIN) return BROKERAGE_HINT;
  const words = originWords(origin);
  return `Vem de ${words.indefinite}: desfaça ${words.definite}.`;
}

export function createdByNotice(origin: string, canRedo = true): string {
  if (ORIGIN_UNDO[origin]) return ORIGIN_UNDO[origin].notice;
  if (origin === "employee_payment") {
    return `Esta conta é de um pagamento a funcionário. O valor não muda: para corrigir, ${canRedo ? "cancele o pagamento e registre de novo" : "peça a quem pode cancelar o pagamento e registrar de novo"}. O vencimento pode ser mudado enquanto não houver baixa.`;
  }
  const operation = isRefundOrigin(origin)
    ? "um reembolso entre companhias"
    : isIntercompanyOrigin(origin)
      ? "um acerto entre companhias"
      : originWords(origin).indefinite;
  return `Esta conta foi criada por ${operation}. Para tirar, desfaça a operação.`;
}

export function capitalizedOrigin(origin: string): string {
  return capitalize(originWords(origin).definite);
}

export const TITLE_KIND_TEXTS: Readonly<
  Record<
    TitleKind,
    {
      list: string;
      listLower: string;
      single: string;
      badge: string;
      settled: string;
      settledPlural: string;
      partnerLabel: string;
      settledAmount: string;
      moved: string;
      categoryKind: CategoryKind;
      categoryWord: string;
    }
  >
> = {
  payable: {
    list: "Contas a pagar",
    listLower: "contas a pagar",
    single: "conta a pagar",
    badge: "A pagar",
    settled: "Paga",
    settledPlural: "Pagas",
    partnerLabel: "Pagar a",
    settledAmount: "Pago",
    moved: "Saiu da conta",
    categoryKind: "expense",
    categoryWord: "despesa",
  },
  receivable: {
    list: "Contas a receber",
    listLower: "contas a receber",
    single: "conta a receber",
    badge: "A receber",
    settled: "Recebida",
    settledPlural: "Recebidas",
    partnerLabel: "Receber de",
    settledAmount: "Recebido",
    moved: "Entrou na conta",
    categoryKind: "income",
    categoryWord: "receita",
  },
};

export const INSTALLMENT_STATUSES = ["open", "partial", "settled"] as const;
export type InstallmentStatus = (typeof INSTALLMENT_STATUSES)[number];

export function isInstallmentStatus(value: unknown): value is InstallmentStatus {
  return INSTALLMENT_STATUSES.some((status) => status === value);
}

export const INPUT_PURCHASE_STATUSES = ["registered", "canceled", "reverted"] as const;
export type InputPurchaseStatus = (typeof INPUT_PURCHASE_STATUSES)[number];

export function isInputPurchaseStatus(value: unknown): value is InputPurchaseStatus {
  return INPUT_PURCHASE_STATUSES.some((status) => status === value);
}

export const FREIGHT_TERMS = ["cif", "fob"] as const;
export type FreightTerms = (typeof FREIGHT_TERMS)[number];

export function isFreightTerms(value: unknown): value is FreightTerms {
  return value === "cif" || value === "fob";
}

export const FREIGHT_TERMS_TEXTS: Readonly<Record<FreightTerms, { label: string; meaning: string }>> = {
  cif: { label: "CIF", meaning: "O vendedor paga o frete." },
  fob: { label: "FOB", meaning: "O comprador paga o frete." },
};

export function freightTermsTitle(terms: FreightTerms): string {
  return terms === "cif" ? "CIF: o vendedor paga o frete" : "FOB: o comprador paga o frete";
}

export const FREIGHT_METHODS = ["per_km", "per_ton", "per_hour", "fixed"] as const;
export type FreightMethod = (typeof FREIGHT_METHODS)[number];

export function isFreightMethod(value: unknown): value is FreightMethod {
  return FREIGHT_METHODS.some((method) => method === value);
}

export const FREIGHT_METHOD_TEXTS: Readonly<
  Record<FreightMethod, { label: string; rate: string; per: string | null; measure: string | null; unit: string | null }>
> = {
  per_km: { label: "Por km", rate: "Valor por km", per: "por km", measure: "Quilômetros", unit: "km" },
  per_ton: { label: "Por tonelada", rate: "Valor por tonelada", per: "por tonelada", measure: "Toneladas", unit: "t" },
  per_hour: { label: "Por hora", rate: "Valor por hora", per: "por hora", measure: "Horas", unit: "h" },
  fixed: { label: "Valor fixo", rate: "Valor do frete", per: null, measure: null, unit: null },
};

export const REMOVED_PARTNER_LABEL = "Parceiro removido";
export const NO_PAYEE_LABEL = "Sem favorecido";

export function payeeLabel(title: { partner_id: string | null; partner_name: string | null }): string {
  if (title.partner_id === null) return NO_PAYEE_LABEL;
  return title.partner_name ?? REMOVED_PARTNER_LABEL;
}
export const REMOVED_SUPPLIER_LABEL = "Fornecedor removido";
export const REMOVED_CARRIER_LABEL = "Transportadora removida";
export const REMOVED_PRODUCT_LABEL = "Produto removido";

export const INPUT_DELIVERY_LABELS = {
  awaiting: "Falta receber",
  partial: "Recebida em parte",
  received: "Recebida",
  received_with_difference: "Recebida com diferença",
  not_received: "Não recebida",
} as const;

export function titleCountText(count: number): string {
  return plural(count, "conta", "contas");
}

export function inputPurchaseCountText(count: number): string {
  return plural(count, "compra", "compras");
}

export function freightCountText(count: number): string {
  return plural(count, "frete", "fretes");
}
