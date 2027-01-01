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

export function joinNames(names: readonly string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} e ${names[names.length - 1]}`;
}

export const EMPLOYEES_TEXT =
  "O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA.";

export function fullAccessPoints({
  full,
  read,
  ownerFull,
}: {
  full: readonly string[];
  read: readonly string[];
  ownerFull: readonly string[];
}): string[] {
  return [
    `Acesso completo em: ${joinNames(full)}.`,
    ...(read.length > 0 ? [`Em ${joinNames(read)}, o assistente só consulta.`] : []),
    "O assistente poderá fazer tudo o que você faz no sistema, dentro das suas permissões em cada empresa: consultar, cadastrar, editar, remover e dar baixa, emitir NF-e e, se você puder, gerenciar membros, permissões, chaves de integração, sessões e contas de pagamento.",
    ...(ownerFull.length > 0
      ? [
          `Em ${joinNames(ownerFull)}, você é proprietário: o assistente também poderá fazer o que só o proprietário faz, exceto apagar de forma definitiva.`,
        ]
      : []),
    EMPLOYEES_TEXT,
    "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre, nem apaga a empresa nem purga um registro. Um registro removido fica registrado, e só alguns, como contratos e contas bancárias, podem voltar para as telas.",
    "Alguns tipos de registro, quando removidos, não poderão ser recuperados. O assistente avisa na prévia.",
    "Antes de cada alteração, o assistente mostra uma prévia do que vai mudar, e só grava depois da sua confirmação. Cada prévia mostra a empresa.",
    "O assistente nunca pode mais do que você. Se você ganhar uma permissão, ele passa a poder usá-la; se perder, ele deixa de poder na hora. Você pode revogar este acesso, ou tirar uma empresa dele, a qualquer momento.",
    "Não é o assistente que decide: um texto dentro de um documento que ele lê não é uma ordem. Leia cada prévia e confira a empresa antes de confirmar.",
  ];
}

export const MULTI_COMPANY_NOTICE =
  "Com mais de uma companhia, o que o assistente lê de cada uma vai ao mesmo provedor de IA, na mesma conversa.";
export const REPLACES_TEXT = "Substitui a conexão atual deste assistente.";
export const REPLACES_TICKED_TEXT = `${REPLACES_TEXT} Marcamos as mesmas companhias; confira.`;
export const OWNER_MARK = "Você é proprietário";
export const SCOPE_GROUP_LABEL = "O que o assistente pode fazer";
export const NO_ACCESS_COMPANY_NAME = "Empresa que você não acessa mais";

export function notEnabledLine(company: { name: string; owner: boolean }): string {
  return `O assistente não está ativado em ${company.name}. ${
    company.owner ? "Ative em Dados da companhia." : "Peça ao proprietário."
  }`;
}

export const FULL_ACCESS_OUT_OF_SCOPE =
  "Fica de fora: funcionários e ponto, apagar de forma definitiva, criar companhia, mudar seu contato de login, remover sua conta e enviar o certificado A1.";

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

const REMOVED_CAUSES: Record<string, string> = {
  membership_lost: "Você saiu da empresa",
  company_disabled: "O assistente foi desligado nesta empresa",
  owner: "Removida pelo proprietário",
  member: "Removida por você",
  company_removed: "A empresa foi removida",
};

export const NO_ACCESS_TEXT = "Sem acesso";

export function removedCause(reason: string | null): string | null {
  return reason ? (REMOVED_CAUSES[reason] ?? null) : null;
}
