export const HOME_PATH = "/";
export const SIGN_UP_PATH = "/cadastro";
export const CONFIRM_PATH = "/confirmar";
export const PICKER_PATH = "/companhias";
export const CREATE_COMPANY_PATH = "/companhias/nova";
export const COMPANY_SETTINGS_PATH = "/companhia";
export const PROFILE_PATH = "/perfil";
export const SESSIONS_PATH = "/perfil/sessoes";

export const ACCOUNT_SECTION_LABEL = "Minha conta";
export const ACCOUNT_SECTION_LINKS = [
  { href: PROFILE_PATH, label: "Perfil" },
  { href: SESSIONS_PATH, label: "Sessões" },
] as const;
