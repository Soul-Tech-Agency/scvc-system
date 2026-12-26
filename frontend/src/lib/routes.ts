export const HOME_PATH = "/";
export const SIGN_UP_PATH = "/cadastro";
export const CONFIRM_PATH = "/confirmar";
export const PICKER_PATH = "/companhias";
export const CREATE_COMPANY_PATH = "/companhias/nova";
export const COMPANY_SETTINGS_PATH = "/companhia";
export const PROFILE_PATH = "/perfil";
export const SESSIONS_PATH = "/perfil/sessoes";
export const LICENSES_PATH = "/licencas";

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

const TEMPLATE_IMAGE_PATH = /^\/formularios\/modelos\/[^/]+\/imagens\/enviar$/;

export function isTemplateImagePath(pathname: string): boolean {
  return TEMPLATE_IMAGE_PATH.test(pathname);
}

export function removedCompanyPurgePath(companyId: string): string {
  return `${REMOVED_COMPANIES_PATH}/${companyId}/apagar`;
}
