import type { PaymentAccountSummaryAccount } from "@/components/shared/payment-account-summary";
import { formatDateTimeText } from "@/lib/formatters";
import type { PaymentMethod, PixKeyType } from "@/lib/payment-accounts";

export const OWNERS_NOTICE =
  "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp. O aviso não leva a chave nem os dados da conta.";

export const OWNERS_NOTICE_FORM =
  "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp, sem a chave nem os dados da conta.";

export const NEW_PAYMENT_ACCOUNT_LABEL = "Nova conta para pagamento";
export const REGISTER_PAYMENT_ACCOUNT_LABEL = "Cadastrar conta para pagamento";
export const REGISTER_ANOTHER_LABEL = "Cadastrar e adicionar outra";
export const REGISTERED_TOAST = "Conta para pagamento cadastrada.";
export const REGISTERED_ANNOUNCEMENT = "Conta para pagamento cadastrada. Formulário limpo.";
export const PRIMARY_CHANGED_TOAST = "Conta principal alterada.";
export const REMOVED_TOAST = "Conta para pagamento removida.";
export const PRIMARY_REMOVE_REASON = "É a conta principal. Escolha outra antes de removê-la.";
export const BACK_TO_ACCOUNTS = "as contas do parceiro";
export const BACK_TO_PARTNER = "o parceiro";
export const PAYMENT_ACCOUNTS_CRUMB = "Contas para pagamento";
export const EDIT_PAYMENT_ACCOUNT_CRUMB = "Editar conta para pagamento";
export const VIEW_PAYMENT_ACCOUNT_CRUMB = "Conta para pagamento";

export function unknownFirstLine(partnerName: string): string {
  return `Se esta for a primeira conta de ${partnerName}, ela vira a principal sozinha.`;
}

export const STEP_TITLES = {
  method: "Forma de pagamento",
  holder: "Titular e observações",
};

export const FIELD_LABELS = {
  method: "Forma de pagamento",
  keyType: "Tipo da chave",
  key: "Chave PIX",
  bankCode: "Banco (código)",
  branch: "Agência",
  number: "Número da conta",
  accountKind: "Tipo de conta",
  holderKind: "Quem recebe",
  holderName: "Nome do titular",
  holderDocument: "CPF ou CNPJ do titular",
  notes: "Observações",
  primary: "Conta principal",
  makePrimary: "Tornar esta a conta principal",
};

export const NOTES_PLACEHOLDER = "Ex.: o boleto chega por e-mail";
export const FIRST_ACCOUNT_LINE = "A primeira conta é a principal.";
export const BECOMES_PRIMARY_LINE = "Passa a ser a conta usada nos próximos pagamentos.";
export const IS_PRIMARY_LINE = "Esta é a conta principal. Para trocar, torne outra conta a principal.";
export const METHOD_FIXED_LINE =
  "A forma de pagamento não muda. Para pagar de outro jeito, cadastre outra conta.";
export const KEY_CLEARED_STATUS = "Chave PIX limpa: o tipo mudou.";
export const OTHER_HOLDER_LABEL = "Outra pessoa";

export function partnerHolderLabel(partnerName: string): string {
  return `O próprio ${partnerName}`;
}

export const KEY_HELP: Readonly<Record<PixKeyType, string>> = {
  document: "Digite o CPF ou CNPJ da chave.",
  phone: "Digite o celular da chave.",
  email: "Digite o e-mail da chave.",
  random: "Digite a chave aleatória.",
};

export const METHOD_EXPLANATIONS: Partial<Record<PaymentMethod, string>> = {
  boleto: "Cada boleto vem junto com a cobrança. Use as observações para dizer como ele chega.",
  check: "O titular, se houver, é para quem o cheque é feito.",
  cash: "O titular, se houver, é quem recebe o dinheiro.",
};

const SHOWN_FIELDS: Partial<Record<PaymentMethod, string>> = {
  pix: "Campos do PIX mostrados",
  bank_account: "Campos da conta bancária mostrados",
};

const HIDDEN_FIELDS: Partial<Record<PaymentMethod, string>> = {
  pix: "Campos do PIX ocultos",
  bank_account: "Campos da conta bancária ocultos",
};

export function methodChangeText(previous: string, next: PaymentMethod): string {
  if (previous === next) return "";
  const shown = SHOWN_FIELDS[next];
  if (shown) return shown;
  return previous === "pix" || previous === "bank_account" ? (HIDDEN_FIELDS[previous] ?? "") : "";
}

const PIX_SUMMARY: Readonly<Record<string, string>> = {
  document: "CPF ou CNPJ",
  phone: "celular",
  email: "e-mail",
  random: "chave aleatória",
};

const PLAIN_SUMMARY: Readonly<Record<string, string>> = {
  boleto: "Boleto",
  check: "Cheque",
  cash: "Dinheiro",
};

export type SummaryAccount = PaymentAccountSummaryAccount & {
  id: string;
  created_at: string;
};

function wayText(account: SummaryAccount): string {
  if (account.method === "pix") {
    const type = account.pix ? PIX_SUMMARY[account.pix.key_type] : undefined;
    return type ? `PIX (${type})` : "PIX";
  }
  if (account.method === "bank_account") {
    const bank = account.bank_account;
    return bank ? `Conta bancária ${bank.bank_code}, agência ${bank.branch}` : "Conta bancária";
  }
  return PLAIN_SUMMARY[account.method] ?? account.method;
}

function holderSummary(account: SummaryAccount): string {
  const way = wayText(account);
  return account.holder ? `${way} de ${account.holder.name}` : way;
}

function datedSummary(account: SummaryAccount): string {
  return `${holderSummary(account)}, cadastrada em ${formatDateTimeText(account.created_at)}`;
}

function listOrder(left: SummaryAccount, right: SummaryAccount): number {
  if (Boolean(left.primary) !== Boolean(right.primary)) return left.primary ? -1 : 1;
  if (left.created_at !== right.created_at) return left.created_at < right.created_at ? -1 : 1;
  if (left.id === right.id) return 0;
  return left.id < right.id ? -1 : 1;
}

export function accountSummaryText(
  account: SummaryAccount,
  accounts: readonly SummaryAccount[],
): string {
  const all = accounts.some((each) => each.id === account.id) ? accounts : [...accounts, account];
  const short = holderSummary(account);
  const sameShort = all.filter((each) => holderSummary(each) === short);
  if (sameShort.length <= 1) return short;
  const dated = datedSummary(account);
  const sameDated = sameShort.filter((each) => datedSummary(each) === dated).sort(listOrder);
  if (sameDated.length <= 1) return dated;
  const position = sameDated.findIndex((each) => each.id === account.id) + 1;
  return `${dated} (${position} de ${sameDated.length})`;
}

export function paymentAccountsTitle(partnerName: string): string {
  return `Contas para pagamento de ${partnerName}`;
}

export function paymentAccountsDescription(partnerName: string): string {
  return `Como a companhia paga ${partnerName}. A principal é a que vale para os próximos pagamentos.`;
}

export function newPaymentAccountTitle(partnerName: string): string {
  return `Nova conta para pagamento de ${partnerName}`;
}

export function paymentAccountTitle(partnerName: string, summary: string): string {
  return `Conta para pagamento de ${partnerName} · ${summary}`;
}

export function accountActionsLabel(summary: string): string {
  return `Ações da conta para pagamento ${summary}`;
}

export function emptyAccountsText(partnerName: string): string {
  return `Cadastre como ${partnerName} recebe: PIX, conta bancária, boleto, cheque ou dinheiro. A primeira conta cadastrada vira a principal.`;
}

export function makePrimaryTitle(partnerName: string): string {
  return `Tornar esta a conta principal de ${partnerName}?`;
}

export const MAKE_PRIMARY_TEXT =
  "Os próximos pagamentos usam esta conta. A mudança gera um aviso aos donos da companhia.";

export function removeTitle(summary: string): string {
  return `Remover a conta para pagamento ${summary}?`;
}

export function removeText(partnerName: string, only: boolean): string {
  return only
    ? `Ela sai da lista, e ${partnerName} fica sem conta para pagamento. Esta ação não pode ser desfeita.`
    : `Ela sai da lista de contas de ${partnerName}. Esta ação não pode ser desfeita.`;
}
