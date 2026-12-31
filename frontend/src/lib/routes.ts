export const HOME_PATH = "/";
export const SIGN_UP_PATH = "/cadastro";
export const CONFIRM_PATH = "/confirmar";
export const PICKER_PATH = "/companhias";
export const CREATE_COMPANY_PATH = "/companhias/nova";
export const COMPANY_SETTINGS_PATH = "/companhia";
export const PROFILE_PATH = "/perfil";
export const SESSIONS_PATH = "/perfil/sessoes";
export const TICKETS_PATH = "/balanca/tickets";
export const REFUSED_LOADS_PATH = "/balanca/tickets/recusados";
export const STOCK_BALANCES_PATH = "/estoque/saldos";
export const PARTICIPANT_CODES_PATH = "/balanca/codigos/participantes";
export const PRODUCT_CODES_PATH = "/balanca/codigos/produtos";
export const LICENSES_PATH = "/licencas";
export const PAYABLES_PATH = "/financeiro/contas-a-pagar";
export const WITHHOLDING_TAXES_PATH = "/financeiro/impostos-retidos/impostos";
export const PENDING_EXPENSES_HREF = purchaseRequestsHref("falta-lancar");

export const ACCOUNT_SECTION_LABEL = "Minha conta";
export const ACCOUNT_SECTION_LINKS = [
  { href: PROFILE_PATH, label: "Perfil" },
  { href: SESSIONS_PATH, label: "Sessões" },
] as const;

export const REMOVED_COMPANIES_PATH = "/companhias/removidas";
export const COMPANY_EXPORTS_PATH = "/companhias/exportacoes";
export const COMPANY_PURGE_PATH = "/companhia/apagar";
export const FISCAL_PROFILE_PATH = "/fiscal/perfil";
export const CERTIFICATE_UPLOAD_HREF = `${FISCAL_PROFILE_PATH}?certificado=enviar`;
export const ASSISTANT_CONSENT_PATH = "/conectar-assistente";
export const ASSISTANT_ATTACH_PATH = "/anexar";
export const ALWAYS_BARE_PATHS = [REMOVED_COMPANIES_PATH, COMPANY_EXPORTS_PATH, ASSISTANT_CONSENT_PATH, ASSISTANT_ATTACH_PATH] as const;

export function producerWithholdingsHref(partnerId: string): string {
  return `/parceiros/${partnerId}/impostos-retidos`;
}

export function purchaseRequestsHref(situation: string): string {
  return `/comercial/compras/pedidos?situacao=${situation}&periodo=todos`;
}

export function purchaseHref(purchaseId: string): string {
  return `/comercial/compras/${purchaseId}`;
}

export function removedCompanyPurgePath(companyId: string): string {
  return `${REMOVED_COMPANIES_PATH}/${companyId}/apagar`;
}
