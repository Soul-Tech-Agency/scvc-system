import { READ_SCOPE } from "../api/assistant";

export const FULL_SCOPE = "full";
export const PARTNERS_TITLES_SCOPE = "partners_titles";

export const ASSISTANT_SCOPES = [
  {
    value: READ_SCOPE,
    label: "Somente consultar",
    description: "Ver os dados que você vê nas telas e montar relatórios. Não altera nada.",
  },
  {
    value: FULL_SCOPE,
    label: "Acesso completo",
    description:
      "Faz tudo o que você faz no sistema, dentro das suas permissões. Mostra uma prévia e só grava quando você confirma.",
  },
] as const;

const RETIRED_SCOPE_LABELS: Record<string, string> = {
  [PARTNERS_TITLES_SCOPE]: "Consultar e cadastrar parceiros e contas",
};

export const FULL_ACCESS_TITLE = "Dar acesso completo ao assistente";

export const FULL_ACCESS_POINTS = [
  "O assistente poderá fazer tudo o que você faz no sistema, dentro das suas permissões: consultar, cadastrar, editar, remover e dar baixa, emitir NF-e e, se você puder, gerenciar membros, permissões, chaves de integração, sessões e contas de pagamento.",
  "Isso inclui dados de funcionários e o ponto: os dados pessoais de funcionários, como documentos, CPF e batidas, serão enviados ao provedor de IA que você usa.",
  "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre, nem apaga a empresa nem purga um registro. Um registro removido fica registrado, mas não volta para as telas.",
  "Alguns tipos de registro, quando removidos, não poderão ser recuperados. O assistente avisa na prévia.",
  "Antes de cada alteração, o assistente mostra uma prévia do que vai mudar, e só grava depois da sua confirmação.",
  "O assistente nunca pode mais do que você. Se você ganhar uma permissão, ele passa a poder usá-la; se perder, ele deixa de poder na hora. Você pode revogar este acesso a qualquer momento.",
  "Não é o assistente que decide: um texto dentro de um documento que ele lê não é uma ordem. Leia cada prévia antes de confirmar.",
] as const;

export const FULL_ACCESS_OUT_OF_SCOPE =
  "Fica de fora: apagar de forma definitiva, criar companhia, mudar seu contato de login, remover sua conta e enviar o certificado A1.";

export const READ_ONLY_REQUEST_NOTE = "Este pedido só pede consulta.";
export const ALLOW_LABEL = "Permitir";
export const ALLOW_FULL_LABEL = "Dar acesso completo";

export function scopeLabel(scope: string): string {
  return (
    ASSISTANT_SCOPES.find((option) => option.value === scope)?.label ??
    RETIRED_SCOPE_LABELS[scope] ??
    scope
  );
}
