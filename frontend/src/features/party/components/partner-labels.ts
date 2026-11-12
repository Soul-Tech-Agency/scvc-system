import { formatCount } from "@/lib/formatters";

export const PARTNERS_PATH = "/parceiros";
export const NEW_PARTNER_PATH = "/parceiros/novo";

export function partnerPath(id: string): string {
  return `${PARTNERS_PATH}/${id}`;
}

export function partnerPaymentAccountsPath(id: string): string {
  return `${partnerPath(id)}/contas-para-pagamento`;
}

export function newPaymentAccountPath(id: string): string {
  return `${partnerPaymentAccountsPath(id)}/nova`;
}

export function paymentAccountPath(id: string, accountId: string): string {
  return `${partnerPaymentAccountsPath(id)}/${accountId}`;
}

export function partnerWithholdingsPath(id: string): string {
  return `${partnerPath(id)}/impostos-retidos`;
}

export function partnerCountText(total: number): string {
  return `${formatCount(total)} ${total === 1 ? "parceiro" : "parceiros"}`;
}

export function partnersFoundText(total: number): string {
  return total === 1
    ? "1 parceiro encontrado"
    : `${formatCount(total)} parceiros encontrados`;
}

export const PARTNER_INCOMPLETE_TEXTS = {
  badge: "Cadastro incompleto",
  documentLabel: "CPF ou CNPJ",
  documentHelp: "Sem ele, o cadastro fica incompleto e não dá para emitir NF-e para este parceiro.",
  personKindLegend: "Tipo de pessoa",
  individual: "Pessoa física",
  company: "Pessoa jurídica",
  toastTitleDescription: "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.",
  clearedStatus: "Parceiro cadastrado com cadastro incompleto. Formulário limpo.",
  onlyIncomplete: "Só incompletos",
  onlyIncompleteHelper: "Mostrando só os parceiros sem CPF/CNPJ ou sem telefone.",
  emptyTitle: "Nenhum cadastro incompleto",
  emptyText: "Todos os parceiros têm CPF/CNPJ e telefone.",
  noDocument: "sem CPF/CNPJ",
  noDocumentHidden: "Sem CPF/CNPJ",
  complete: "Completar cadastro",
  duplicateTitle: "Já existe um parceiro com este nome. Continuar?",
  duplicateBack: "Voltar",
  duplicateContinue: "Continuar",
  cardTitle: "Cadastros incompletos",
  cardLink: "Ver parceiros",
} as const;

export const INCOMPLETE_FILTER_PARAM = "incompletos";
export const INCOMPLETE_FILTER_VALUE = "sim";

export function incompleteCardText(total: number): string {
  return total === 1
    ? "1 parceiro com cadastro incompleto"
    : `${formatCount(total)} parceiros com cadastro incompleto`;
}

const MISSING_LABELS = { document: "CPF/CNPJ", phone: "telefone" } as const;

export function missingFieldsTitle(fields: readonly ("document" | "phone")[]): string {
  return `Faltam: ${fields.map((field) => MISSING_LABELS[field]).join(", ")}`;
}

export function incompletePartnersPath(): string {
  return `${PARTNERS_PATH}?${INCOMPLETE_FILTER_PARAM}=${INCOMPLETE_FILTER_VALUE}`;
}
