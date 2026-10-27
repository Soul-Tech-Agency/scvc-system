import { READ_SCOPE } from "../api/assistant";

export const PARTNERS_TITLES_SCOPE = "partners_titles";

export const ASSISTANT_SCOPES = [
  {
    value: READ_SCOPE,
    label: "Somente consultar",
    description: "Ver os dados que você vê nas telas e montar relatórios. Não altera nada.",
  },
  {
    value: PARTNERS_TITLES_SCOPE,
    label: "Consultar e cadastrar parceiros e contas",
    description:
      "Além de consultar, cadastra e edita parceiros e contas a pagar e a receber. Mostra uma prévia e só grava quando você confirma.",
  },
] as const;

export function scopeLabel(scope: string): string {
  return ASSISTANT_SCOPES.find((option) => option.value === scope)?.label ?? scope;
}
